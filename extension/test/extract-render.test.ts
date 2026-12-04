// renderRegion の描き方（設計書 7 章「描き方」、6 章「viewer と抽出 Worker」の Worker の中の制限時間、ADR-0005）。
// pdf.js のページと OffscreenCanvas は、呼ばれ方を記録する偽物にする（実物での描画は 15 章 U11 で確かめた）。

import { describe, expect, it } from 'vitest';
import { renderGeometry, renderRegion, WEBP_QUALITY, type RenderPage, type Timers } from '../src/extract/render.ts';

describe('renderGeometry', () => {
  it('倍率を描く幅と高さから求め、範囲の左上を原点に移す行列を作る', () => {
    // 範囲は x 100 pt、y 50 pt から 200 × 100 pt。
    expect(renderGeometry({ x: 6400, y: 3200, w: 12800, h: 6400 }, 400, 200)).toEqual({
      scale: 2,
      canvasWidth: 400,
      canvasHeight: 200,
      transform: [1, 0, 0, 1, -200, -100],
    });
  });

  it('幅と高さから求めた倍率の小さいほうを使う', () => {
    expect(renderGeometry({ x: 0, y: 0, w: 12800, h: 6400 }, 400, 400)).toMatchObject({
      scale: 2,
      canvasWidth: 400,
      canvasHeight: 200,
    });
  });

  it('viewer が上限を超えた大きさを送っても、キャンバスを 1 以上 4096 以下に収める', () => {
    // 1 × 10000 pt の範囲を、幅 1、高さ 5000 px で頼まれたとき。倍率は 0.5。
    expect(renderGeometry({ x: 0, y: 0, w: 64, h: 640000 }, 1, 5000)).toMatchObject({
      scale: 0.5,
      canvasWidth: 1,
      canvasHeight: 4096,
    });
  });

  it('幅か高さが 0 の範囲と、位置が有限でない範囲では null を返す', () => {
    expect(renderGeometry({ x: 0, y: 0, w: 0, h: 64 }, 10, 10)).toBeNull();
    expect(renderGeometry({ x: 0, y: 0, w: 64, h: 64 }, 0, 10)).toBeNull();
    expect(renderGeometry({ x: Number.NaN, y: 0, w: 64, h: 64 }, 10, 10)).toBeNull();
    expect(renderGeometry({ x: 0, y: 0, w: 64, h: 64 }, Number.POSITIVE_INFINITY, 10)).toBeNull();
  });
});

interface FakeCanvas {
  width: number;
  height: number;
  convertToBlob: (options: { type: string; quality: number }) => Promise<Blob>;
  requested: { type: string; quality: number }[];
}

function fakeCanvas(blobType: string): FakeCanvas {
  const c: FakeCanvas = {
    width: 0,
    height: 0,
    requested: [],
    convertToBlob: (options) => {
      c.requested.push(options);
      return Promise.resolve(new Blob(['x'], { type: blobType }));
    },
  };
  return c;
}

interface FakePage extends RenderPage<{ scale: number }> {
  calls: unknown[];
  cleaned: number;
  cancelled: number;
}

function fakePage(result: 'ok' | 'reject' | 'hang'): FakePage {
  const page: FakePage = {
    calls: [],
    cleaned: 0,
    cancelled: 0,
    getViewport: ({ scale }) => ({ scale }),
    render: (params) => {
      page.calls.push(params);
      let rejectRender: (e: Error) => void = () => {};
      const promise = new Promise<void>((resolve, reject) => {
        rejectRender = reject;
        if (result === 'ok') resolve();
        if (result === 'reject') reject(new Error('描けない'));
      });
      return {
        promise,
        cancel: () => {
          page.cancelled += 1;
          rejectRender(new Error('cancelled'));
        },
      };
    },
    cleanup: () => {
      page.cleaned += 1;
    },
  };
  return page;
}

/** setTimeout を呼ばれたら、待たずに記録だけする時計。fire() で呼ぶ。 */
function fakeTimers(): Timers & { fire: () => void; delays: number[]; cleared: number } {
  let fn: (() => void) | null = null;
  const t = {
    delays: [] as number[],
    cleared: 0,
    setTimeout: (f: () => void, ms: number) => {
      fn = f;
      t.delays.push(ms);
      return 1;
    },
    clearTimeout: () => {
      t.cleared += 1;
    },
    fire: () => {
      fn?.();
    },
  };
  return t;
}

const RECT = { x: 6400, y: 3200, w: 12800, h: 6400 };

describe('renderRegion', () => {
  it('範囲を倍率つきの viewport と平行移動の行列で描き、品質 0.85 の WebP にする', async () => {
    const page = fakePage('ok');
    const canvas = fakeCanvas('image/webp');
    const sizes: number[][] = [];
    const blob = await renderRegion(
      page,
      RECT,
      400,
      200,
      (w, h) => {
        sizes.push([w, h]);
        return canvas as unknown as OffscreenCanvas;
      },
      fakeTimers(),
    );
    expect(blob.type).toBe('image/webp');
    expect(sizes).toEqual([[400, 200]]);
    expect(page.calls).toEqual([
      { canvas, viewport: { scale: 2 }, transform: [1, 0, 0, 1, -200, -100], annotationMode: 0 },
    ]);
    expect(canvas.requested).toEqual([{ type: 'image/webp', quality: 0.85 }]);
    expect(WEBP_QUALITY).toBe(0.85);
    expect(page.cleaned).toBe(1);
  });

  it('convertToBlob が PNG を返したら、その PNG を使う', async () => {
    const blob = await renderRegion(
      fakePage('ok'),
      RECT,
      400,
      200,
      () => fakeCanvas('image/png') as unknown as OffscreenCanvas,
      fakeTimers(),
    );
    expect(blob.type).toBe('image/png');
  });

  it('convertToBlob が WebP でも PNG でもない Blob を返したら、失敗にする', async () => {
    const page = fakePage('ok');
    await expect(
      renderRegion(page, RECT, 400, 200, () => fakeCanvas('image/svg+xml') as unknown as OffscreenCanvas, fakeTimers()),
    ).rejects.toThrow('画像の形式が想定外');
    expect(page.cleaned).toBe(1);
  });

  it('8 秒で描き終わらなければ renderTask.cancel() を呼び、失敗にする', async () => {
    const page = fakePage('hang');
    const timers = fakeTimers();
    const pending = renderRegion(page, RECT, 400, 200, () => fakeCanvas('image/webp') as unknown as OffscreenCanvas, timers);
    expect(timers.delays).toEqual([8000]);
    timers.fire();
    await expect(pending).rejects.toThrow('cancelled');
    expect(page.cancelled).toBe(1);
    expect(page.cleaned).toBe(1);
  });

  it('描画が失敗したら、制限時間の時計を止めて失敗にする', async () => {
    const page = fakePage('reject');
    const timers = fakeTimers();
    await expect(
      renderRegion(page, RECT, 400, 200, () => fakeCanvas('image/webp') as unknown as OffscreenCanvas, timers),
    ).rejects.toThrow('描けない');
    expect(timers.cleared).toBe(1);
    expect(page.cleaned).toBe(1);
  });

  it('範囲が空なら、描かずに失敗にし、ページの資源を解放する', async () => {
    const page = fakePage('ok');
    await expect(renderRegion(page, { x: 0, y: 0, w: 0, h: 0 }, 10, 10)).rejects.toThrow('描く範囲が空');
    expect(page.calls).toEqual([]);
    expect(page.cleaned).toBe(1);
  });
});
