// @vitest-environment jsdom
// 図と、画像にする表と数式を、画面に近づいたときに描く（設計書 7 章「描き方」「描く画素数」、9 章、13 章「図の描画の失敗」）。
// IntersectionObserver と blob の URL は、このファイルの偽物に差し替える（docs/dev/testing.md「モック」）。

import { describe, expect, it } from 'vitest';
import { buildArticle } from '../src/viewer/document-view.ts';
import { RegionRenderer, type RegionTarget } from '../src/viewer/regions.ts';
import type { RegionRequest } from '../src/viewer/worker-client.ts';
import { fakeOutput } from './viewer-fake-output.ts';

/** 観測している要素を持ち、テストが enter() で「画面に近づいた」と知らせる観測者。 */
class FakeObserver {
  observed = new Set<Element>();
  disconnected = false;
  private readonly onEnter: (targets: Element[]) => void;
  constructor(onEnter: (targets: Element[]) => void) {
    this.onEnter = onEnter;
  }
  observe(el: Element): void {
    this.observed.add(el);
  }
  unobserve(el: Element): void {
    this.observed.delete(el);
  }
  disconnect(): void {
    this.disconnected = true;
    this.observed.clear();
  }
  enter(...els: Element[]): void {
    this.onEnter(els);
  }
}

interface Deferred {
  request: RegionRequest;
  resolve: (blob: Blob) => void;
  reject: (e: unknown) => void;
}

function setup(targets?: RegionTarget[], figureWidth = 300) {
  const all = targets ?? buildArticle(fakeOutput(), document, () => undefined)?.targets ?? [];
  const requests: Deferred[] = [];
  const created: string[] = [];
  const revoked: string[] = [];
  let observer: FakeObserver | null = null;
  let idle = 0;
  /** displayWidths に渡された対象の番号の列（呼ぶたびに 1 つ）と、そのときに差し込まれていた画像の数。 */
  const widthCalls: { indexes: string[]; images: number }[] = [];
  const frames: (() => void)[] = [];
  /** alignImages に渡された画像の列（呼ぶたびに 1 つ）。 */
  const aligned: HTMLImageElement[][] = [];
  const renderer = new RegionRenderer(all, {
    render: (request) =>
      new Promise<Blob>((resolve, reject) => {
        requests.push({ request, resolve, reject });
      }),
    createObserver: (onEnter) => {
      observer = new FakeObserver(onEnter);
      return observer;
    },
    createObjectURL: () => {
      const url = `blob:chrome-extension://abc/${String(created.length)}`;
      created.push(url);
      return url;
    },
    revokeObjectURL: (url) => {
      revoked.push(url);
    },
    displayWidths: (list) => {
      widthCalls.push({
        indexes: list.map((t) => `${t.kind}:${String(t.index)}`),
        images: all.filter((t) => t.frame.querySelector('img') !== null).length,
      });
      return list.map((t) => (t.kind === 'figure' ? figureWidth : 40));
    },
    devicePixelRatio: () => 2,
    requestFrame: (fn) => {
      frames.push(fn);
    },
    alignImages: (images) => {
      aligned.push([...images]);
    },
    onIdle: () => {
      idle += 1;
    },
  });
  return {
    targets: all,
    renderer,
    requests,
    created,
    revoked,
    observer: (): FakeObserver => {
      if (observer === null) throw new Error('観測者がない');
      return observer;
    },
    idle: () => idle,
    widthCalls,
    aligned,
    /** 待っている requestFrame の数。 */
    pendingFrames: (): number => frames.length,
    /** 待っている requestFrame をすべて呼ぶ（次の描画の前）。 */
    frame: (): void => {
      for (const fn of frames.splice(0)) fn();
    },
  };
}

const flush = (): Promise<void> => new Promise((r) => setTimeout(r, 0));
const webp = (): Blob => new Blob([new Uint8Array([1])], { type: 'image/webp' });

describe('RegionRenderer', () => {
  it('すべての枠を観測し、近づくまでは描かない', () => {
    const s = setup();
    s.renderer.start();
    expect(s.observer().observed.size).toBe(3);
    expect(s.requests).toEqual([]);
  });

  it('近づいた図は、表示の幅と devicePixelRatio から決めた画素数で描き、読み込み中の印を付ける', () => {
    const s = setup();
    s.renderer.start();
    const figure = s.targets[0];
    if (figure === undefined) throw new Error('図がない');
    s.observer().enter(figure.frame);
    expect(s.requests.map((r) => r.request)).toEqual([
      { kind: 'figure', index: 0, page: 1, rect: { x: 6400, y: 12800, w: 19200, h: 9600 }, width: 600, height: 300 },
    ]);
    expect(figure.frame.getAttribute('aria-busy')).toBe('true');
    expect(figure.frame.classList.contains('is-loading')).toBe(true);
    expect(s.observer().observed.has(figure.frame)).toBe(false);
  });

  it('図の表示の幅に端数があれば、整数に切り捨てた幅と四捨五入した高さのちょうど 2 倍で描き、reader にはその幅を渡す', async () => {
    // 端数のある大きさで描くと、ちょうど 2 分の 1 に縮めて見せられずにぼやける（設計書 7 章「描く画素数」）。
    const s = setup(undefined, 300.7);
    s.renderer.start();
    const figure = s.targets[0];
    if (figure === undefined) throw new Error('図がない');
    s.observer().enter(figure.frame);
    expect(s.requests[0]?.request).toMatchObject({ kind: 'figure', width: 600, height: 300 });
    s.requests[0]?.resolve(webp());
    const results = s.renderer.renderAll();
    for (const r of s.requests.slice(1)) r.resolve(webp());
    await flush();
    expect((await results)[0]?.displayWidth).toBe(300);
  });

  it('差し込んだ図と画像の表の画像を、1 回の差し込みごとにまとめて格子に合わせ、数式の画像は合わせない', async () => {
    const s = setup();
    s.renderer.start();
    const [figure, table, math] = s.targets;
    if (figure === undefined || table === undefined || math === undefined) throw new Error('対象がない');
    s.observer().enter(figure.frame, table.frame, math.frame);
    for (const r of s.requests) r.resolve(webp());
    await flush();
    expect(s.aligned).toEqual([]);
    s.frame();
    expect(s.aligned).toEqual([[figure.frame.querySelector('img'), table.frame.querySelector('img')]]);
  });

  it('元の画素数で頭打ちにする画像の表は、元の画素数より大きく描かない', () => {
    const s = setup();
    s.renderer.start();
    const table = s.targets[1];
    if (table === undefined) throw new Error('表がない');
    s.observer().enter(table.frame);
    expect(s.requests[0]?.request).toMatchObject({ width: 64, height: 32 });
  });

  it('描いた画像を blob の URL の img にして枠に入れ、alt にキャプションを入れる', async () => {
    const s = setup();
    s.renderer.start();
    const figure = s.targets[0];
    if (figure === undefined) throw new Error('図がない');
    s.observer().enter(figure.frame);
    s.requests[0]?.resolve(webp());
    await flush();
    s.frame();
    const img = figure.frame.querySelector('img');
    expect(img?.getAttribute('src')).toBe(s.created[0]);
    expect(img?.alt).toBe('Figure 1: caption');
    expect(figure.frame.hasAttribute('aria-busy')).toBe(false);
    expect(figure.frame.classList.contains('is-loading')).toBe(false);
  });

  it('画像にした数式の alt は「数式」にする', async () => {
    const s = setup();
    s.renderer.start();
    const math = s.targets[2];
    if (math === undefined) throw new Error('数式がない');
    s.observer().enter(math.frame);
    expect(s.requests[0]?.request).toMatchObject({ kind: 'math', index: 1, width: 80, height: 40 });
    s.requests[0]?.resolve(webp());
    await flush();
    s.frame();
    expect(math.frame.querySelector('img')?.alt).toBe('数式');
  });

  it('描けなかったら、図、表、数式ごとの文言を枠に出し、ほかの枠はそのままにする', async () => {
    const s = setup();
    s.renderer.start();
    const [figure, table, math] = s.targets;
    if (figure === undefined || table === undefined || math === undefined) throw new Error('対象がない');
    s.observer().enter(figure.frame, table.frame, math.frame);
    for (const r of s.requests) r.reject(new Error('render'));
    await flush();
    expect(figure.frame.textContent).toBe('図を描けませんでした。');
    expect(table.frame.textContent).toBe('表を描けませんでした。');
    expect(math.frame.textContent).toBe('数式を描けませんでした。');
    expect(math.frame.style.width).toBe('');
    expect(math.frame.style.verticalAlign).toBe('');
    expect(figure.frame.style.maxWidth).toBe('');
    expect(figure.frame.classList.contains('is-failed')).toBe(true);
    expect(figure.frame.hasAttribute('aria-busy')).toBe(false);
  });

  it('描いていない対象がなくなったら、1 回だけ onIdle を呼んで観測をやめる', async () => {
    const s = setup();
    s.renderer.start();
    const frames = s.targets.map((t) => t.frame);
    s.observer().enter(...frames);
    s.requests[0]?.resolve(webp());
    s.requests[1]?.reject(new Error('x'));
    await flush();
    expect(s.idle()).toBe(0);
    s.requests[2]?.resolve(webp());
    await flush();
    expect(s.idle()).toBe(1);
    expect(s.observer().disconnected).toBe(true);
  });

  it('描く対象が初めから 0 個なら、start ですぐ onIdle を呼ぶ', () => {
    const s = setup([]);
    s.renderer.start();
    expect(s.idle()).toBe(1);
  });

  it('renderWithin で、画面に近づいていなくても、その要素の中の描いていない対象だけを 1 回描き始める', () => {
    const s = setup();
    s.renderer.start();
    const frame = s.targets[0]?.frame;
    if (frame === undefined) throw new Error('図がない');
    s.renderer.renderWithin(frame);
    s.renderer.renderWithin(frame);
    s.observer().enter(frame);
    expect(s.requests).toHaveLength(1);
    expect(s.observer().observed.has(frame)).toBe(false);
    expect(s.observer().observed.size).toBe(2);
  });

  it('同じ枠が続けて近づいても、描く要求は 1 回だけ送る', () => {
    const s = setup();
    s.renderer.start();
    const frame = s.targets[0]?.frame;
    if (frame === undefined) throw new Error('図がない');
    s.observer().enter(frame);
    s.observer().enter(frame);
    expect(s.requests).toHaveLength(1);
  });

  it('dispose で作った blob の URL をすべて解放し、あとから届いた画像は入れず、onIdle も呼ばない', async () => {
    const s = setup();
    s.renderer.start();
    const [figure, table, math] = s.targets;
    if (figure === undefined || table === undefined || math === undefined) throw new Error('対象がない');
    s.observer().enter(figure.frame, table.frame, math.frame);
    s.requests[0]?.resolve(webp());
    await flush();
    s.frame();
    s.renderer.dispose();
    expect(s.revoked).toEqual(s.created);
    // 残りの要求がすべて終わり、描いていない対象がなくなっても onIdle を呼ばない。
    s.requests[1]?.resolve(webp());
    s.requests[2]?.reject(new Error('x'));
    await flush();
    s.frame();
    expect(table.frame.querySelector('img')).toBeNull();
    expect(s.created).toHaveLength(1);
    expect(s.idle()).toBe(0);
  });

  it('failAll で、描いていない対象をすべて失敗の文言にして観測をやめ、onIdle を呼ぶ', async () => {
    const s = setup();
    s.renderer.start();
    const [figure, table, math] = s.targets;
    if (figure === undefined || table === undefined || math === undefined) throw new Error('対象がない');
    s.observer().enter(figure.frame);
    s.renderer.failAll();
    expect(table.frame.textContent).toBe('表を描けませんでした。');
    expect(math.frame.textContent).toBe('数式を描けませんでした。');
    expect(s.observer().observed.size).toBe(0);
    expect(s.idle()).toBe(0);
    // 描いている途中の図は、その要求の失敗で文言になり、そこで描くものがなくなる。
    s.requests[0]?.reject(new Error('unavailable'));
    await flush();
    expect(figure.frame.textContent).toBe('図を描けませんでした。');
    expect(s.idle()).toBe(1);
  });

  it('renderAll で、画面から遠い対象も描き、描いている途中のものを待ってから、対象ごとの結果を返す', async () => {
    const s = setup();
    s.renderer.start();
    const [figure, table, math] = s.targets;
    if (figure === undefined || table === undefined || math === undefined) throw new Error('対象がない');
    s.observer().enter(figure.frame);
    const first = webp();
    s.requests[0]?.resolve(first);
    await flush();
    const all = s.renderer.renderAll();
    // 描き終えた図は描き直さず、残りの 2 つだけを求める。
    expect(s.requests).toHaveLength(3);
    const second = webp();
    s.requests[1]?.resolve(second);
    s.requests[2]?.reject(new Error('x'));
    expect(await all).toEqual([
      // displayWidth は、描く画素数を決めたときの表示の幅（reader に渡す。ADR-0008）。
      { kind: figure.kind, index: figure.index, blob: first, displayWidth: 300 },
      { kind: table.kind, index: table.index, blob: second, displayWidth: 300 },
      { kind: math.kind, index: math.index, blob: null, displayWidth: 40 },
    ]);
    expect(s.idle()).toBe(1);
  });

  it('renderAll は、結果の出た対象の数と対象の数を onProgress に渡す', async () => {
    const s = setup();
    s.renderer.start();
    const progress: [number, number][] = [];
    const all = s.renderer.renderAll((done, total) => progress.push([done, total]));
    expect(progress).toEqual([[0, 3]]);
    s.requests[0]?.resolve(webp());
    s.requests[1]?.reject(new Error('x'));
    s.requests[2]?.resolve(webp());
    await all;
    expect(progress).toEqual([
      [0, 3],
      [1, 3],
      [2, 3],
      [3, 3],
    ]);
  });

  it('failAll のあとの renderAll は、描いていない対象を null にして、新しくは描かない', async () => {
    const s = setup();
    s.renderer.start();
    s.renderer.failAll();
    const results = await s.renderer.renderAll();
    expect(results.map((r) => r.blob)).toEqual([null, null, null]);
    expect(results.map((r) => r.displayWidth)).toEqual([null, null, null]);
    expect(s.requests).toEqual([]);
  });

  it('dispose のあとの renderAll は、新しくは描かない', async () => {
    const s = setup();
    s.renderer.start();
    s.renderer.dispose();
    const results = await s.renderer.renderAll();
    expect(results.map((r) => r.blob)).toEqual([null, null, null]);
    expect(s.requests).toEqual([]);
  });
  it('近づいた枠の表示の幅は、まとめて 1 回で読む', () => {
    const s = setup();
    s.renderer.start();
    const [figure, table, math] = s.targets;
    if (figure === undefined || table === undefined || math === undefined) throw new Error('対象がない');
    s.observer().enter(figure.frame, table.frame, math.frame);
    expect(s.widthCalls.map((c) => c.indexes)).toEqual([['figure:0', 'figure:1', 'math:1']]);
    expect(s.requests).toHaveLength(3);
  });

  it('renderAll は、描いていないすべての対象の表示の幅を、どの画像も差し込む前に 1 回で読んでから描き始める', async () => {
    const s = setup();
    s.renderer.start();
    const [figure] = s.targets;
    if (figure === undefined) throw new Error('図がない');
    s.observer().enter(figure.frame);
    s.requests[0]?.resolve(webp());
    await flush();
    s.frame();
    const all = s.renderer.renderAll();
    // 描き終えた図は読み直さず、残りの 2 つを 1 回で読む。
    expect(s.widthCalls.map((c) => c.indexes)).toEqual([['figure:0'], ['figure:1', 'math:1']]);
    expect(s.widthCalls[1]?.images).toBe(1);
    for (const r of s.requests.slice(1)) r.resolve(webp());
    await all;
    expect(s.widthCalls).toHaveLength(2);
  });

  it('描いた画像は、次の描画の前の 1 回でまとめて差し込む', async () => {
    const s = setup();
    s.renderer.start();
    const [figure, table, math] = s.targets;
    if (figure === undefined || table === undefined || math === undefined) throw new Error('対象がない');
    s.observer().enter(figure.frame, table.frame, math.frame);
    for (const r of s.requests) r.resolve(webp());
    await flush();
    // blob を受け取っただけでは差し込まず、requestFrame は 1 回だけ頼む。
    expect(s.pendingFrames()).toBe(1);
    expect(s.created).toEqual([]);
    expect(figure.frame.querySelector('img')).toBeNull();
    expect(figure.frame.getAttribute('aria-busy')).toBe('true');
    s.frame();
    expect(s.created).toHaveLength(3);
    for (const t of [figure, table, math]) {
      expect(t.frame.querySelector('img')).not.toBeNull();
      expect(t.frame.hasAttribute('aria-busy')).toBe(false);
    }
  });

  it('差し込みを待っている間に dispose したら、差し込まず、blob の URL も作らない', async () => {
    const s = setup();
    s.renderer.start();
    const figure = s.targets[0];
    if (figure === undefined) throw new Error('図がない');
    s.observer().enter(figure.frame);
    s.requests[0]?.resolve(webp());
    await flush();
    s.renderer.dispose();
    s.frame();
    expect(figure.frame.querySelector('img')).toBeNull();
    expect(s.created).toEqual([]);
  });

  it('renderAll の進み具合は、blob を受け取った時点で数え、差し込みを待たずに単調に増える', async () => {
    const s = setup();
    s.renderer.start();
    const progress: number[] = [];
    const all = s.renderer.renderAll((done) => progress.push(done));
    s.requests[1]?.resolve(webp());
    s.requests[0]?.resolve(webp());
    s.requests[2]?.resolve(webp());
    const results = await all;
    expect(s.pendingFrames()).toBe(1);
    expect(progress).toEqual([0, 1, 2, 3]);
    expect(results.every((r) => r.blob !== null)).toBe(true);
  });
});
