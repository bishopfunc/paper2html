// renderRegions の描き方（設計書 7 章「描き方」、6 章「viewer と抽出 Worker」の Worker の中の制限時間、ADR-0005、ADR-0024）。
// pdf.js のページと OffscreenCanvas は、呼ばれ方を記録する偽物にする（実物での描画は 15 章 U11 で確かめた）。

import { describe, expect, it } from 'vitest';
import {
  LOSSY_WEBP_QUALITY,
  planRender,
  renderGeometry,
  renderRegions,
  SAME_SCALE_RATIO,
  WEBP_QUALITY,
  type RenderPage,
  type Timers,
} from '../src/extract/render.ts';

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
  getContext: (type: '2d') => { imageSmoothingEnabled: boolean; drawImage: (...args: unknown[]) => void };
  /** drawImage に渡された引数（写し元の canvas を除く）と、そのときの imageSmoothingEnabled。 */
  drawn: { args: unknown[]; smoothing: boolean }[];
}

function fakeCanvas(blobType: string, width = 0, height = 0): FakeCanvas {
  const ctx = {
    imageSmoothingEnabled: true,
    drawImage: (...args: unknown[]) => {
      c.drawn.push({ args: args.slice(1), smoothing: ctx.imageSmoothingEnabled });
    },
  };
  const c: FakeCanvas = {
    width,
    height,
    requested: [],
    drawn: [],
    getContext: () => ctx,
    convertToBlob: (options) => {
      c.requested.push(options);
      return Promise.resolve(new Blob([`${String(c.width)}x${String(c.height)}`], { type: blobType }));
    },
  };
  return c;
}

/** 作ったキャンバスを記録する createCanvas。 */
function canvasFactory(blobType = 'image/webp') {
  const created: FakeCanvas[] = [];
  return {
    created,
    create: (w: number, h: number) => {
      const c = fakeCanvas(blobType, w, h);
      created.push(c);
      return c as unknown as OffscreenCanvas;
    },
  };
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

/** 幅と高さから倍率 2 で描く範囲（px は 1 pt を 2 px）。 */
function spec(xPt: number, yPt: number, wPt: number, hPt: number, scale = 2) {
  return { rect: { x: xPt * 64, y: yPt * 64, w: wPt * 64, h: hPt * 64 }, width: wPt * scale, height: hPt * scale };
}

describe('planRender', () => {
  it('1 つだけの範囲は、その範囲だけを描くまとまりにする（1 つずつ描いていたときと同じ描き方）', () => {
    const r = spec(100, 50, 200, 100);
    expect(planRender([r])).toEqual([
      { geometry: renderGeometry(r.rect, r.width, r.height), members: [{ index: 0, sx: 0, sy: 0, width: 400, height: 200 }] },
    ]);
  });

  it('同じ倍率の範囲は、合わせた矩形を 1 回で描くまとまりにし、切り出す位置を整数の px にする', () => {
    const plans = planRender([spec(300, 400, 50, 10), spec(100, 50, 200, 100)]);
    expect(plans).toHaveLength(1);
    const [plan] = plans;
    // 合わせた矩形は x 100〜350 pt、y 50〜410 pt。切り出す位置の丸めの分だけ 1 px 大きくする。
    expect(plan?.geometry).toEqual({ scale: 2, canvasWidth: 501, canvasHeight: 721, transform: [1, 0, 0, 1, -200, -100] });
    expect(plan?.members).toEqual([
      { index: 0, sx: 400, sy: 700, width: 100, height: 20 },
      { index: 1, sx: 0, sy: 0, width: 400, height: 200 },
    ]);
  });

  it('倍率の違いが SAME_SCALE_RATIO を超える範囲は、別のまとまりにする（縮めたり広げたりして写さない）', () => {
    const plans = planRender([spec(0, 0, 100, 100, 2), spec(0, 200, 100, 100, 2 * SAME_SCALE_RATIO * 1.01)]);
    expect(plans).toHaveLength(2);
    expect(plans.map((p) => p.members.map((m) => m.index))).toEqual([[0], [1]]);
  });

  it('合わせた矩形が 4096 px を超えるなら、別のまとまりにする', () => {
    // 倍率 4 で高さ 600 pt の範囲 2 つ（合わせると 4800 px を超える）。
    const plans = planRender([spec(0, 0, 100, 600, 4), spec(0, 700, 100, 600, 4)]);
    expect(plans).toHaveLength(2);
    for (const plan of plans) expect(plan.geometry.canvasHeight).toBeLessThanOrEqual(4096);
  });

  it('描けない範囲（幅か高さが 0）は、どのまとまりにも入れない', () => {
    const plans = planRender([{ rect: { x: 0, y: 0, w: 0, h: 64 }, width: 10, height: 10 }, spec(0, 0, 10, 10)]);
    expect(plans.flatMap((p) => p.members.map((m) => m.index))).toEqual([1]);
  });
});

describe('renderRegions', () => {
  const RECT_SPEC = { rect: RECT, width: 400, height: 200 };

  it('1 つだけの範囲は、倍率つきの viewport と平行移動の行列で描き、可逆の WebP（品質 1）にする', async () => {
    const page = fakePage('ok');
    const canvases = canvasFactory();
    const blobs = await renderRegions(page, [RECT_SPEC], canvases.create, fakeTimers());
    expect(blobs.map((b) => b?.type)).toEqual(['image/webp']);
    expect(canvases.created.map((c) => [c.width, c.height])).toEqual([[0, 0]]);
    expect(page.calls).toEqual([
      { canvas: canvases.created[0], viewport: { scale: 2 }, transform: [1, 0, 0, 1, -200, -100], annotationMode: 0 },
    ]);
    expect(canvases.created[0]?.requested).toEqual([{ type: 'image/webp', quality: 1 }]);
    expect(WEBP_QUALITY).toBe(1);
    expect(page.cleaned).toBe(1);
  });

  it('同じ倍率の範囲は 1 回だけ描き、範囲ごとに補間せずに切り出して、渡した順に返す', async () => {
    const page = fakePage('ok');
    const canvases = canvasFactory();
    const blobs = await renderRegions(page, [spec(300, 400, 50, 10), spec(100, 50, 200, 100)], canvases.create, fakeTimers());
    expect(page.calls).toHaveLength(1);
    const [, first, second] = canvases.created;
    expect(first?.drawn).toEqual([{ args: [400, 700, 100, 20, 0, 0, 100, 20], smoothing: false }]);
    expect(second?.drawn).toEqual([{ args: [0, 0, 400, 200, 0, 0, 400, 200], smoothing: false }]);
    // 範囲ごとの画像は、切り出した大きさのキャンバスから作る。
    expect(await Promise.all(blobs.map((b) => b?.text()))).toEqual(['100x20', '400x200']);
    // 描き終えたキャンバスは、大きさを 0 にして手放す。
    expect(canvases.created.every((c) => c.width === 0 && c.height === 0)).toBe(true);
    expect(page.cleaned).toBe(1);
  });

  it('倍率の違うまとまりの間では page.cleanup() を呼ばない（ページの描画の命令を読み直さないため）', async () => {
    const page = fakePage('ok');
    const cleanedDuring: number[] = [];
    const render = page.render.bind(page);
    page.render = (params) => {
      cleanedDuring.push(page.cleaned);
      return render(params);
    };
    await renderRegions(page, [spec(0, 0, 100, 100, 2), spec(0, 200, 100, 100, 3)], canvasFactory().create, fakeTimers());
    expect(cleanedDuring).toEqual([0, 0]);
    expect(page.cleaned).toBe(1);
  });

  it('可逆の WebP が 1 画素あたり 1 バイトを超えたら、品質 0.85 の非可逆の WebP にし直す', async () => {
    const created: FakeCanvas[] = [];
    const create = (w: number, h: number) => {
      const c = fakeCanvas('image/webp', w, h);
      // 品質 1（可逆）のときだけ、400 × 200 px で 1 画素あたり 1 バイトを超える大きさにする。
      c.convertToBlob = (options) => {
        c.requested.push(options);
        const size = options.quality === 1 ? 400 * 200 + 1 : 10;
        return Promise.resolve(new Blob([new Uint8Array(size)], { type: 'image/webp' }));
      };
      created.push(c);
      return c as unknown as OffscreenCanvas;
    };
    // 1 つだけの範囲は、描いたキャンバス（400 × 200 px）をそのまま画像にする。
    const page = fakePage('ok');
    page.render = (params) => {
      params.canvas.width = 400;
      params.canvas.height = 200;
      return { promise: Promise.resolve(), cancel: () => undefined };
    };
    const blobs = await renderRegions(page, [RECT_SPEC], create, fakeTimers());
    expect(created[0]?.requested.map((r) => r.quality)).toEqual([1, LOSSY_WEBP_QUALITY]);
    expect(LOSSY_WEBP_QUALITY).toBe(0.85);
    expect(blobs[0]?.size).toBe(10);
  });

  it('convertToBlob が PNG を返したら、その PNG を使う', async () => {
    const blobs = await renderRegions(fakePage('ok'), [RECT_SPEC], canvasFactory('image/png').create, fakeTimers());
    expect(blobs[0]?.type).toBe('image/png');
  });

  it('convertToBlob が WebP でも PNG でもない Blob を返したら、その範囲を null にする', async () => {
    const page = fakePage('ok');
    expect(await renderRegions(page, [RECT_SPEC], canvasFactory('image/svg+xml').create, fakeTimers())).toEqual([null]);
    expect(page.cleaned).toBe(1);
  });

  it('8 秒で描き終わらなければ renderTask.cancel() を呼び、そのまとまりの範囲を null にする', async () => {
    const page = fakePage('hang');
    const timers = fakeTimers();
    const pending = renderRegions(page, [RECT_SPEC], canvasFactory().create, timers);
    await Promise.resolve();
    expect(timers.delays).toEqual([8000]);
    timers.fire();
    expect(await pending).toEqual([null]);
    expect(page.cancelled).toBe(1);
    expect(page.cleaned).toBe(1);
  });

  it('描画が失敗したら、制限時間の時計を止め、そのまとまりの範囲だけを null にする', async () => {
    const page = fakePage('ok');
    let calls = 0;
    const render = page.render.bind(page);
    page.render = (params) => {
      calls += 1;
      if (calls === 1) return { promise: Promise.reject(new Error('描けない')), cancel: () => undefined };
      return render(params);
    };
    const timers = fakeTimers();
    const blobs = await renderRegions(page, [spec(0, 0, 100, 100, 2), spec(0, 200, 100, 100, 3)], canvasFactory().create, timers);
    expect(blobs.map((b) => b === null)).toEqual([true, false]);
    expect(timers.cleared).toBe(2);
    expect(page.cleaned).toBe(1);
  });

  it('範囲が空なら、描かずに null にし、ページの資源を解放する', async () => {
    const page = fakePage('ok');
    expect(await renderRegions(page, [{ rect: { x: 0, y: 0, w: 0, h: 0 }, width: 10, height: 10 }])).toEqual([null]);
    expect(page.calls).toEqual([]);
    expect(page.cleaned).toBe(1);
  });
});
