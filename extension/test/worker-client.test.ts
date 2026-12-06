// viewer から抽出 Worker を呼ぶ ExtractClient（設計書 6 章「viewer と抽出 Worker」、7 章「描き方」、14 章「安全性」）。
// Worker のモックはこのファイルの FakeWorker にまとめ、時計は差し替える（docs/dev/testing.md「モック」）。

import { describe, expect, it } from 'vitest';
import { ExtractBuilder } from '../src/extract/pack.ts';
import { MathClass } from '../src/shared/layout.ts';
import {
  EXTRACT_CHUNK_PAGES,
  EXTRACT_TIMEOUT_MS,
  MAX_CONCURRENT_RENDERS,
  MAX_EXTRACT_WORKERS,
  MAX_PDF_BYTES_FOR_HELPER,
  MAX_RULES,
  PARALLEL_EXTRACT_THRESHOLD_PAGES,
} from '../src/shared/limits.ts';
import { mergeExtracted } from '../src/shared/merge-extracted.ts';
import type { PdfjsResources } from '../src/shared/messages.ts';
import {
  canStartRenderHelper,
  ExtractClient,
  ExtractError,
  extractWorkersForBytes,
  extractWorkersForPages,
  maxExtractWorkers,
  RenderError,
  type RegionRequest,
} from '../src/viewer/worker-client.ts';

const RESOURCES: PdfjsResources = {
  cMapUrl: 'chrome-extension://abc/pdfjs/cmaps/',
  standardFontDataUrl: 'chrome-extension://abc/pdfjs/standard_fonts/',
  wasmUrl: 'chrome-extension://abc/pdfjs/wasm/',
  workerSrc: 'chrome-extension://abc/pdfjs/pdf.worker.mjs',
};

/** postMessage を記録し、テストから応答とイベントを送れる Worker の偽物。 */
class FakeWorker extends EventTarget {
  posted: unknown[] = [];
  transferred: unknown[][] = [];
  terminated = false;
  throwOnPost = false;
  postMessage(message: unknown, transfer: unknown[] = []): void {
    if (this.throwOnPost) throw new DOMException('DataCloneError');
    this.posted.push(message);
    this.transferred.push(transfer);
  }
  terminate(): void {
    this.terminated = true;
  }
  reply(data: unknown): void {
    this.dispatchEvent(new MessageEvent('message', { data }));
  }
}

/** 動いている時計を記録し、テストが fire() で進める時計。 */
class FakeClock {
  private timers = new Map<number, { fn: () => void; ms: number }>();
  private next = 1;
  cleared = 0;
  setTimeout = (fn: () => void, ms: number): unknown => {
    const id = this.next;
    this.next += 1;
    this.timers.set(id, { fn, ms });
    return id;
  };
  clearTimeout = (handle: unknown): void => {
    if (this.timers.delete(handle as number)) this.cleared += 1;
  };
  /** 動いている時計の制限時間の一覧。 */
  delays(): number[] {
    return [...this.timers.values()].map((t) => t.ms);
  }
  fire(): void {
    const timers = [...this.timers.values()];
    this.timers.clear();
    for (const t of timers) t.fn();
  }
  /** 制限時間が ms の時計だけを進める。 */
  fireDelay(ms: number): void {
    const due = [...this.timers.entries()].filter(([, t]) => t.ms === ms);
    for (const [id] of due) this.timers.delete(id);
    for (const [, t] of due) t.fn();
  }
}

function setup() {
  const workers: FakeWorker[] = [];
  const clock = new FakeClock();
  let unavailable = 0;
  const client = new ExtractClient({
    onUnavailable: () => {
      unavailable += 1;
    },
    createWorker: () => {
      const w = new FakeWorker();
      workers.push(w);
      return w as unknown as Worker;
    },
    setTimeout: clock.setTimeout,
    clearTimeout: clock.clearTimeout,
  });
  const worker = workers[0];
  if (worker === undefined) throw new Error('Worker が作られていない');
  return { worker, workers, clock, client, unavailable: () => unavailable };
}

const PDF = new Uint8Array([0x25, 0x50, 0x44, 0x46, 0x2d]);

function extracted() {
  const b = new ExtractBuilder();
  b.addFont('CMR10', 0, MathClass.None);
  b.beginPage(0, 64, 64);
  b.endPage();
  return b.build();
}

describe('ExtractClient の extract', () => {
  it('extract を送り、extracted を受け取ったら中身を返して時計を止める', async () => {
    const { worker, clock, client } = setup();
    const promise = client.extract(PDF, RESOURCES);
    expect(worker.posted).toEqual([{ type: 'extract', pdf: expect.any(ArrayBuffer), resources: RESOURCES }]);
    expect(worker.transferred[0]).toHaveLength(1);
    const data = extracted();
    worker.reply({ type: 'extracted', data });
    await expect(promise).resolves.toBe(data);
    expect(clock.cleared).toBe(1);
  });

  it('PDF の写しを移し、元の PDF は手元に残す', () => {
    const { worker, client } = setup();
    const pdf = new Uint8Array([1, 2, 3]);
    void client.extract(pdf, RESOURCES);
    const sent = (worker.posted[0] as { pdf: ArrayBuffer }).pdf;
    expect(sent).not.toBe(pdf.buffer);
    expect([...new Uint8Array(sent)]).toEqual([1, 2, 3]);
    expect([...pdf]).toEqual([1, 2, 3]);
  });

  it('形の違うメッセージは捨てて、次の応答を待つ', async () => {
    const { worker, client } = setup();
    const promise = client.extract(PDF, RESOURCES);
    worker.reply({ type: 'eval', code: '1' });
    worker.reply({ type: 'extracted', data: { pages: [] } });
    const data = extracted();
    worker.reply({ type: 'extracted', data });
    await expect(promise).resolves.toBe(data);
  });

  it('failed を受け取ったら、その種類と上限の ExtractError で失敗する', async () => {
    const { worker, client } = setup();
    const promise = client.extract(PDF, RESOURCES);
    worker.reply({ type: 'failed', kind: 'limit', limitItem: 'pages', limit: 500 });
    await expect(promise).rejects.toMatchObject({ kind: 'limit', limitItem: 'pages', limit: 500 });
  });

  it('Worker の error と messageerror のイベントでは parse の ExtractError で失敗する', async () => {
    for (const type of ['error', 'messageerror']) {
      const { worker, client } = setup();
      const promise = client.extract(PDF, RESOURCES);
      worker.dispatchEvent(new Event(type));
      await expect(promise).rejects.toMatchObject({ kind: 'parse' });
    }
  });

  it('制限時間（30 秒）を過ぎたら Worker を止め、timeout の ExtractError で失敗する', async () => {
    const { worker, clock, client } = setup();
    const promise = client.extract(PDF, RESOURCES);
    expect(clock.delays()).toEqual([30_000]);
    clock.fire();
    await expect(promise).rejects.toBeInstanceOf(ExtractError);
    await expect(promise).rejects.toMatchObject({ kind: 'timeout' });
    expect(worker.terminated).toBe(true);
  });

  it('時間切れのあとに届いた応答は無視する', async () => {
    const { worker, clock, client } = setup();
    const promise = client.extract(PDF, RESOURCES);
    clock.fire();
    worker.reply({ type: 'extracted', data: extracted() });
    await expect(promise).rejects.toMatchObject({ kind: 'timeout' });
  });

  it('extract を送る前（PDF の取得中）に Worker が error を出したら、extract をすぐ parse で失敗させる', async () => {
    const { worker, clock, client } = setup();
    worker.dispatchEvent(new Event('error'));
    expect(worker.terminated).toBe(true);
    await expect(client.extract(PDF, RESOURCES)).rejects.toMatchObject({ kind: 'parse' });
    expect(worker.posted).toEqual([]);
    expect(clock.delays()).toEqual([]);
  });

  it('抽出の途中で release したら、parse で失敗させて時計を止める', async () => {
    const { clock, client } = setup();
    const promise = client.extract(PDF, RESOURCES);
    client.release();
    await expect(promise).rejects.toMatchObject({ kind: 'parse' });
    expect(clock.delays()).toEqual([]);
  });

  it('postMessage が投げたら parse の ExtractError で失敗し、時計を止める', async () => {
    const { worker, clock, client } = setup();
    worker.throwOnPost = true;
    await expect(client.extract(PDF, RESOURCES)).rejects.toMatchObject({ kind: 'parse' });
    expect(clock.cleared).toBe(1);
  });
});

describe('ExtractClient の extract の進み具合', () => {
  it('抽出を待っている間に届いた progress を、処理し終えたページの数とページの数で onProgress に伝える', async () => {
    const { worker, client } = setup();
    const calls: [number, number][] = [];
    const promise = client.extract(PDF, RESOURCES, (done, total) => {
      calls.push([done, total]);
    });
    worker.reply({ type: 'progress', done: 1, total: 2 });
    worker.reply({ type: 'progress', done: 2, total: 2 });
    worker.reply({ type: 'extracted', data: extracted() });
    await promise;
    expect(calls).toEqual([
      [1, 2],
      [2, 2],
    ]);
  });

  it('形の違う progress は伝えない（セキュリティ）', async () => {
    const { worker, client } = setup();
    const calls: [number, number][] = [];
    const promise = client.extract(PDF, RESOURCES, (done, total) => {
      calls.push([done, total]);
    });
    worker.reply({ type: 'progress', done: 3, total: 2 });
    worker.reply({ type: 'extracted', data: extracted() });
    await promise;
    expect(calls).toEqual([]);
  });

  it('extracted を受け取ったあとと、描画を待っている間に届いた progress は捨てる', async () => {
    const { worker, client } = setup();
    const calls: [number, number][] = [];
    const promise = client.extract(PDF, RESOURCES, (done, total) => {
      calls.push([done, total]);
    });
    worker.reply({ type: 'extracted', data: extracted() });
    await promise;
    worker.reply({ type: 'progress', done: 1, total: 1 });
    const render = client.renderRegion(REGION);
    worker.reply({ type: 'progress', done: 1, total: 1 });
    worker.reply({ type: 'regionsRendered', requestId: 0, blobs: [webp()] });
    await expect(render).resolves.toBeInstanceOf(Blob);
    expect(calls).toEqual([]);
  });
});

const REGION: RegionRequest = {
  kind: 'figure',
  index: 0,
  page: 1,
  rect: { x: 0, y: 0, w: 640, h: 320 },
  width: 200,
  height: 100,
};

/** index 番目の対象の要求。同じページの要求はまとめて送るので（ADR-0024）、1 つずつ送られるよう、対象ごとにページを変える。 */
function at(index: number): RegionRequest {
  return { ...REGION, index, page: index + 1 };
}

/** 抽出を終えた ExtractClient。 */
async function extractedSetup() {
  const s = setup();
  const promise = s.client.extract(PDF, RESOURCES);
  s.worker.reply({ type: 'extracted', data: extracted() });
  await promise;
  return s;
}

function lastRequestId(worker: FakeWorker | undefined): number {
  const last = worker?.posted.at(-1) as { type: string; requestId: number } | undefined;
  if (last?.type !== 'renderRegions') throw new Error('最後に送ったのが renderRegions でない');
  return last.requestId;
}

const webp = (): Blob => new Blob([new Uint8Array([1])], { type: 'image/webp' });

describe('ExtractClient の renderRegion', () => {
  it('renderRegion を送り、要求の ID が合う regionRendered の Blob を返す', async () => {
    const { worker, client } = await extractedSetup();
    const promise = client.renderRegion(REGION);
    expect(worker.posted.at(-1)).toEqual({
      type: 'renderRegions',
      requestId: 0,
      page: REGION.page,
      regions: [{ rect: REGION.rect, width: REGION.width, height: REGION.height }],
    });
    const blob = webp();
    worker.reply({ type: 'regionsRendered', requestId: 0, blobs: [blob] });
    await expect(promise).resolves.toBe(blob);
  });

  it('要求は 1 つずつ送り、前の応答を受け取ってから次を送る', async () => {
    const { worker, client } = await extractedSetup();
    const first = client.renderRegion(REGION);
    const second = client.renderRegion(at(1));
    expect(renderRequests(worker)).toHaveLength(1);
    worker.reply({ type: 'regionsRendered', requestId: 0, blobs: [webp()] });
    await first;
    expect(worker.posted.at(-1)).toMatchObject({ type: 'renderRegions', requestId: 1, page: 2 });
    worker.reply({ type: 'regionsRendered', requestId: 1, blobs: [webp()] });
    await expect(second).resolves.toBeInstanceOf(Blob);
  });

  it('要求の ID が合わない応答と、許さない型の Blob は捨てて、待ち続ける（セキュリティ）', async () => {
    const { worker, client } = await extractedSetup();
    const promise = client.renderRegion(REGION);
    worker.reply({ type: 'regionsRendered', requestId: 7, blobs: [webp()] });
    worker.reply({ type: 'regionsRendered', requestId: 0, blobs: [new Blob(['<svg/>'], { type: 'image/svg+xml' })] });
    // 頼んだ範囲の数と blobs の数が違う応答も捨てる。
    worker.reply({ type: 'regionsRendered', requestId: 0, blobs: [webp(), webp()] });
    worker.reply({ type: 'failed', kind: 'render', requestId: 7 });
    const blob = webp();
    worker.reply({ type: 'regionsRendered', requestId: 0, blobs: [blob] });
    await expect(promise).resolves.toBe(blob);
  });

  it('要求の ID のある failed を受け取ったら、その図だけ render の RenderError で失敗し、次を送る', async () => {
    const { worker, client } = await extractedSetup();
    const first = client.renderRegion(REGION);
    const second = client.renderRegion(at(1));
    worker.reply({ type: 'failed', kind: 'render', requestId: 0 });
    await expect(first).rejects.toMatchObject({ kind: 'render' });
    expect(lastRequestId(worker)).toBe(1);
    worker.reply({ type: 'regionsRendered', requestId: 1, blobs: [webp()] });
    await expect(second).resolves.toBeInstanceOf(Blob);
  });

  it('制限時間は 10 秒にする', async () => {
    const { clock, client } = await extractedSetup();
    void client.renderRegion(REGION);
    expect(clock.delays()).toEqual([10_000]);
  });

  it('時間切れでは Worker を止めて作り直し、open で PDF の写しを開き直させ、その図だけ timeout で失敗する', async () => {
    const { worker, workers, clock, client } = await extractedSetup();
    const first = client.renderRegion(REGION);
    clock.fire();
    await expect(first).rejects.toBeInstanceOf(RenderError);
    await expect(first).rejects.toMatchObject({ kind: 'timeout' });
    expect(worker.terminated).toBe(true);
    const fresh = workers[1];
    expect(fresh?.posted[0]).toEqual({ type: 'open', pdf: expect.any(ArrayBuffer), resources: RESOURCES });
    expect([...new Uint8Array((fresh?.posted[0] as { pdf: ArrayBuffer }).pdf)]).toEqual([...PDF]);
  });

  it('作り直した Worker への最初の renderRegion には extract と同じ制限時間を当て、その次からは 10 秒に戻す', async () => {
    const { workers, clock, client } = await extractedSetup();
    void client.renderRegion(REGION).catch(() => undefined);
    clock.fire();
    const second = client.renderRegion(at(1));
    expect(clock.delays()).toEqual([30_000]);
    const fresh = workers[1];
    fresh?.reply({ type: 'regionsRendered', requestId: lastRequestId(fresh), blobs: [webp()] });
    await second;
    void client.renderRegion(at(2));
    expect(clock.delays()).toEqual([10_000]);
  });

  it('止めた Worker から遅れて届いた応答は捨てる', async () => {
    const { worker, workers, clock, client } = await extractedSetup();
    void client.renderRegion(REGION).catch(() => undefined);
    clock.fire();
    const second = client.renderRegion(at(1));
    const id = lastRequestId(workers[1]);
    worker.reply({ type: 'regionsRendered', requestId: id, blobs: [webp()] });
    let settled = false;
    second.then(
      () => (settled = true),
      () => (settled = true),
    );
    await Promise.resolve();
    expect(settled).toBe(false);
  });

  it('描画中に Worker が error を出したら、作り直してその図だけ crashed で失敗する', async () => {
    const { worker, workers, client } = await extractedSetup();
    const promise = client.renderRegion(REGION);
    worker.dispatchEvent(new Event('error'));
    await expect(promise).rejects.toMatchObject({ kind: 'crashed' });
    expect(worker.terminated).toBe(true);
    expect(workers[1]?.posted[0]).toMatchObject({ type: 'open' });
  });

  it('作り直した Worker が open に失敗したら、待っている図とまだ送っていない図を unavailable で失敗させ、Worker を止めて onUnavailable を 1 回呼ぶ', async () => {
    const { clock, workers, client, unavailable } = await extractedSetup();
    void client.renderRegion(REGION).catch(() => undefined);
    clock.fire();
    const waiting = client.renderRegion(at(1));
    const queued = client.renderRegion(at(2));
    expect(client.isUnavailable()).toBe(false);
    workers[1]?.reply({ type: 'failed', kind: 'parse' });
    expect(client.isUnavailable()).toBe(true);
    await expect(waiting).rejects.toMatchObject({ kind: 'unavailable' });
    await expect(queued).rejects.toMatchObject({ kind: 'unavailable' });
    await expect(client.renderRegion(at(3))).rejects.toMatchObject({ kind: 'unavailable' });
    expect(workers[1]?.terminated).toBe(true);
    expect(unavailable()).toBe(1);
  });

  it('作り直した Worker が open を処理している間に error を出したら、open の失敗として扱う', async () => {
    const { clock, workers, client, unavailable } = await extractedSetup();
    void client.renderRegion(REGION).catch(() => undefined);
    clock.fire();
    workers[1]?.dispatchEvent(new Event('error'));
    expect(workers[1]?.terminated).toBe(true);
    expect(unavailable()).toBe(1);
    await expect(client.renderRegion(at(1))).rejects.toMatchObject({ kind: 'unavailable' });
  });

  it('抽出のあと描く要求を待っている間に Worker が error を出したら、作り直して open で開き直す', async () => {
    const { worker, workers, client } = await extractedSetup();
    worker.dispatchEvent(new Event('error'));
    expect(worker.terminated).toBe(true);
    expect(workers[1]?.posted[0]).toMatchObject({ type: 'open' });
    const promise = client.renderRegion(REGION);
    const fresh = workers[1];
    fresh?.reply({ type: 'regionsRendered', requestId: lastRequestId(fresh), blobs: [webp()] });
    await expect(promise).resolves.toBeInstanceOf(Blob);
  });

  it('作り直した Worker に open を送れなければ、open の失敗として扱う', async () => {
    const workers: FakeWorker[] = [];
    const clock = new FakeClock();
    let unavailable = 0;
    const client = new ExtractClient({
      createWorker: () => {
        const w = new FakeWorker();
        // 2 つ目からの Worker は postMessage で投げる（送れない）。
        w.throwOnPost = workers.length > 0;
        workers.push(w);
        return w as unknown as Worker;
      },
      setTimeout: clock.setTimeout,
      clearTimeout: clock.clearTimeout,
      onUnavailable: () => {
        unavailable += 1;
      },
    });
    const extracting = client.extract(PDF, RESOURCES);
    workers[0]?.reply({ type: 'extracted', data: extracted() });
    await extracting;
    const first = client.renderRegion(REGION);
    clock.fire();
    await expect(first).rejects.toMatchObject({ kind: 'unavailable' });
    expect(workers[1]?.terminated).toBe(true);
    expect(unavailable).toBe(1);
    expect(client.isUnavailable()).toBe(true);
    await expect(client.renderRegion(REGION)).rejects.toMatchObject({ kind: 'unavailable' });
  });

  it('release のあとは Worker を止め、待っている図と新しい図を unavailable で失敗させる', async () => {
    const { worker, client } = await extractedSetup();
    const waiting = client.renderRegion(REGION);
    client.release();
    expect(worker.terminated).toBe(true);
    await expect(waiting).rejects.toMatchObject({ kind: 'unavailable' });
    await expect(client.renderRegion(REGION)).rejects.toMatchObject({ kind: 'unavailable' });
  });
});

describe('canStartRenderHelper', () => {
  it('コアが 3 つ以上で、deviceMemory が 4 GB より大きいか取れないときだけ、描画の補助の Worker を起動する（ADR-0011）', () => {
    expect(canStartRenderHelper({ deviceMemory: 8, hardwareConcurrency: 10 })).toBe(true);
    expect(canStartRenderHelper({ deviceMemory: undefined, hardwareConcurrency: 3 })).toBe(true);
    expect(canStartRenderHelper({ deviceMemory: 4, hardwareConcurrency: 10 })).toBe(false);
    expect(canStartRenderHelper({ deviceMemory: 8, hardwareConcurrency: 2 })).toBe(false);
    expect(canStartRenderHelper({ deviceMemory: 8, hardwareConcurrency: undefined })).toBe(false);
  });
});

/** 描画の補助の Worker を使う ExtractClient。workers[0] が Worker 0、workers[1] が補助。 */
function helperSetup() {
  const workers: FakeWorker[] = [];
  const clock = new FakeClock();
  let unavailable = 0;
  const client = new ExtractClient({
    renderHelper: true,
    onUnavailable: () => {
      unavailable += 1;
    },
    createWorker: () => {
      const w = new FakeWorker();
      workers.push(w);
      return w as unknown as Worker;
    },
    setTimeout: clock.setTimeout,
    clearTimeout: clock.clearTimeout,
  });
  const main = workers[0];
  const helper = workers[1];
  if (main === undefined || helper === undefined) throw new Error('Worker が 2 つ作られていない');
  return { main, helper, workers, clock, client, unavailable: () => unavailable };
}

async function helperExtracted(pdf: Uint8Array = PDF) {
  const s = helperSetup();
  const promise = s.client.extract(pdf, RESOURCES);
  s.main.reply({ type: 'extracted', data: extracted() });
  await promise;
  return s;
}

/** Worker に送った renderRegions。index は、at() で決めたページから戻した対象の番号。 */
function renderRequests(worker: FakeWorker | undefined): { requestId: number; index: number }[] {
  return (worker?.posted ?? [])
    .filter((m) => (m as { type: string }).type === 'renderRegions')
    .map((m) => {
      const r = m as { requestId: number; page: number };
      return { requestId: r.requestId, index: r.page - 1 };
    });
}

function settledFlag(promise: Promise<unknown>): () => boolean {
  let settled = false;
  promise.then(
    () => (settled = true),
    () => (settled = true),
  );
  return () => settled;
}

describe('ExtractClient の描画の補助の Worker（ADR-0011）', () => {
  it('Worker 0 と一緒に補助の Worker を起動し、extract を送るときに補助には PDF の写しを open させる', () => {
    const { main, helper, client } = helperSetup();
    expect(helper.posted).toEqual([]);
    void client.extract(PDF, RESOURCES);
    expect(main.posted).toEqual([{ type: 'extract', pdf: expect.any(ArrayBuffer), resources: RESOURCES }]);
    expect(helper.posted).toEqual([{ type: 'open', pdf: expect.any(ArrayBuffer), resources: RESOURCES }]);
    const sent = (helper.posted[0] as { pdf: ArrayBuffer }).pdf;
    expect(sent).not.toBe((main.posted[0] as { pdf: ArrayBuffer }).pdf);
    expect([...new Uint8Array(sent)]).toEqual([...PDF]);
  });

  it('抽出を終えるまでは、どちらの Worker にも描く要求を送らない', async () => {
    const { main, helper, client } = helperSetup();
    const extracting = client.extract(PDF, RESOURCES);
    const render = client.renderRegion(REGION);
    expect(renderRequests(main)).toEqual([]);
    expect(renderRequests(helper)).toEqual([]);
    main.reply({ type: 'extracted', data: extracted() });
    await extracting;
    expect(renderRequests(main)).toHaveLength(1);
    main.reply({ type: 'regionsRendered', requestId: lastRequestId(main), blobs: [webp()] });
    await expect(render).resolves.toBeInstanceOf(Blob);
  });

  it('抽出のあとは、Worker 0 と補助の 2 つに 1 件ずつ送り、手の空いた Worker が次を取る', async () => {
    const { main, helper, client } = await helperExtracted();
    const renders = [0, 1, 2, 3].map((index) => client.renderRegion(at(index)));
    expect(renderRequests(main).map((r) => r.index)).toEqual([0]);
    expect(renderRequests(helper).map((r) => r.index)).toEqual([1]);
    helper.reply({ type: 'regionsRendered', requestId: lastRequestId(helper), blobs: [webp()] });
    await renders[1];
    // 手の空いた補助が次を取り、Worker 0 は前の応答を待ったまま。
    expect(renderRequests(main).map((r) => r.index)).toEqual([0]);
    expect(renderRequests(helper).map((r) => r.index)).toEqual([1, 2]);
    main.reply({ type: 'regionsRendered', requestId: lastRequestId(main), blobs: [webp()] });
    await renders[0];
    expect(renderRequests(main).map((r) => r.index)).toEqual([0, 3]);
    main.reply({ type: 'regionsRendered', requestId: lastRequestId(main), blobs: [webp()] });
    helper.reply({ type: 'regionsRendered', requestId: lastRequestId(helper), blobs: [webp()] });
    await expect(Promise.all(renders)).resolves.toHaveLength(4);
  });

  it('ほかの Worker に送った要求の ID の応答は捨てる（セキュリティ）', async () => {
    const { main, helper, client } = await helperExtracted();
    const first = client.renderRegion(REGION);
    const second = client.renderRegion(at(1));
    helper.reply({ type: 'regionsRendered', requestId: lastRequestId(main), blobs: [webp()] });
    const firstSettled = settledFlag(first);
    await Promise.resolve();
    expect(firstSettled()).toBe(false);
    main.reply({ type: 'regionsRendered', requestId: lastRequestId(main), blobs: [webp()] });
    helper.reply({ type: 'regionsRendered', requestId: lastRequestId(helper), blobs: [webp()] });
    await expect(Promise.all([first, second])).resolves.toHaveLength(2);
  });

  it('補助の Worker への最初の要求には、open の時間を含めて extract と同じ制限時間を当てる', async () => {
    const { clock, client } = await helperExtracted();
    void client.renderRegion(REGION);
    void client.renderRegion(at(1));
    expect(clock.delays().sort((a, b) => a - b)).toEqual([10_000, 30_000]);
  });

  it(`PDF が ${String(MAX_PDF_BYTES_FOR_HELPER)} バイトを超えたら、補助の Worker を止めて open させず、Worker 0 だけで 1 件ずつ描く`, async () => {
    const big = new Uint8Array(MAX_PDF_BYTES_FOR_HELPER + 1);
    const { main, helper, client } = await helperExtracted(big);
    expect(helper.terminated).toBe(true);
    expect(helper.posted).toEqual([]);
    void client.renderRegion(REGION);
    void client.renderRegion(at(1));
    expect(renderRequests(main).map((r) => r.index)).toEqual([0]);
  });

  it('補助の Worker が open に失敗したら、補助だけを止め、補助に送った図は失敗にせず Worker 0 で描き直す', async () => {
    const { main, helper, client, unavailable } = await helperExtracted();
    const first = client.renderRegion(REGION);
    const second = client.renderRegion(at(1));
    helper.reply({ type: 'failed', kind: 'parse' });
    expect(helper.terminated).toBe(true);
    expect(client.isUnavailable()).toBe(false);
    expect(unavailable()).toBe(0);
    main.reply({ type: 'regionsRendered', requestId: lastRequestId(main), blobs: [webp()] });
    await first;
    expect(renderRequests(main).map((r) => r.index)).toEqual([0, 1]);
    main.reply({ type: 'regionsRendered', requestId: lastRequestId(main), blobs: [webp()] });
    await expect(second).resolves.toBeInstanceOf(Blob);
  });

  it('補助の Worker が最初の要求の間に error を出したら、open の失敗とみなして補助を外し、その図を Worker 0 で描き直す', async () => {
    const { main, helper, workers, client } = await helperExtracted();
    void client.renderRegion(REGION);
    const second = client.renderRegion(at(1));
    helper.dispatchEvent(new Event('error'));
    expect(helper.terminated).toBe(true);
    // 補助は作り直さない。
    expect(workers).toHaveLength(2);
    main.reply({ type: 'regionsRendered', requestId: lastRequestId(main), blobs: [webp()] });
    await Promise.resolve();
    await Promise.resolve();
    main.reply({ type: 'regionsRendered', requestId: lastRequestId(main), blobs: [webp()] });
    await expect(second).resolves.toBeInstanceOf(Blob);
  });

  it('PDF の取得中に補助の Worker が error を出したら、補助を外し、抽出は Worker 0 で続ける', async () => {
    const { main, helper, client } = helperSetup();
    helper.dispatchEvent(new Event('error'));
    expect(helper.terminated).toBe(true);
    const extracting = client.extract(PDF, RESOURCES);
    expect(helper.posted).toEqual([]);
    main.reply({ type: 'extracted', data: extracted() });
    await expect(extracting).resolves.toBeDefined();
  });

  it('補助の Worker の 2 件目からの時間切れでは、補助だけを作り直し、その図だけ timeout で失敗する', async () => {
    const { main, helper, workers, clock, client } = await helperExtracted();
    const first = client.renderRegion(REGION);
    const second = client.renderRegion(at(1));
    main.reply({ type: 'regionsRendered', requestId: lastRequestId(main), blobs: [webp()] });
    helper.reply({ type: 'regionsRendered', requestId: lastRequestId(helper), blobs: [webp()] });
    await Promise.all([first, second]);
    const third = client.renderRegion(at(2));
    const fourth = client.renderRegion(at(3));
    expect(renderRequests(helper).map((r) => r.index)).toEqual([1, 3]);
    // Worker 0 の図を先に終え、補助の図だけを時間切れにする。
    main.reply({ type: 'regionsRendered', requestId: lastRequestId(main), blobs: [webp()] });
    await third;
    clock.fire();
    await expect(fourth).rejects.toMatchObject({ kind: 'timeout' });
    expect(helper.terminated).toBe(true);
    expect(main.terminated).toBe(false);
    expect(workers[2]?.posted[0]).toEqual({ type: 'open', pdf: expect.any(ArrayBuffer), resources: RESOURCES });
    expect(client.isUnavailable()).toBe(false);
  });

  it('Worker 0 が開き直せなかったら、補助の Worker も止め、残りの図をすべて unavailable にして onUnavailable を 1 回呼ぶ', async () => {
    const { helper, workers, clock, client, unavailable } = await helperExtracted();
    void client.renderRegion(REGION).catch(() => undefined);
    const onHelper = client.renderRegion(at(1));
    // Worker 0 の要求だけを時間切れにする（補助の最初の要求は制限時間が長い）。
    clock.fireDelay(10_000);
    const recreated = workers[2];
    recreated?.reply({ type: 'failed', kind: 'parse' });
    expect(helper.terminated).toBe(true);
    await expect(onHelper).rejects.toMatchObject({ kind: 'unavailable' });
    expect(unavailable()).toBe(1);
    expect(client.isUnavailable()).toBe(true);
  });

  it('release では、2 つの Worker を止め、どちらの待っている図も unavailable で失敗させる', async () => {
    const { main, helper, client } = await helperExtracted();
    const first = client.renderRegion(REGION);
    const second = client.renderRegion(at(1));
    client.release();
    expect(main.terminated).toBe(true);
    expect(helper.terminated).toBe(true);
    await expect(first).rejects.toMatchObject({ kind: 'unavailable' });
    await expect(second).rejects.toMatchObject({ kind: 'unavailable' });
  });

  it('stopHelper で補助の Worker を止め、補助が描いていた図は Worker 0 で描き直す。止めた補助の応答は捨てる', async () => {
    const { main, helper, client } = await helperExtracted();
    const first = client.renderRegion(REGION);
    const second = client.renderRegion(at(1));
    const helperId = lastRequestId(helper);
    client.stopHelper();
    expect(helper.terminated).toBe(true);
    helper.reply({ type: 'regionsRendered', requestId: helperId, blobs: [webp()] });
    const secondSettled = settledFlag(second);
    await Promise.resolve();
    expect(secondSettled()).toBe(false);
    main.reply({ type: 'regionsRendered', requestId: lastRequestId(main), blobs: [webp()] });
    await first;
    expect(renderRequests(main).map((r) => r.index)).toEqual([0, 1]);
    main.reply({ type: 'regionsRendered', requestId: lastRequestId(main), blobs: [webp()] });
    await expect(second).resolves.toBeInstanceOf(Blob);
  });
});

describe('ページごとの抽出の Worker の数（ADR-0011）', () => {
  it('機種からは、メインスレッドに 1 コアを残して上限までにし、deviceMemory が 4 GB 以下なら 2 つまでにする', () => {
    expect(MAX_EXTRACT_WORKERS).toBe(3);
    expect(maxExtractWorkers({ deviceMemory: 8, hardwareConcurrency: 10 })).toBe(3);
    expect(maxExtractWorkers({ deviceMemory: undefined, hardwareConcurrency: 3 })).toBe(2);
    expect(maxExtractWorkers({ deviceMemory: 4, hardwareConcurrency: 10 })).toBe(2);
    expect(maxExtractWorkers({ deviceMemory: 8, hardwareConcurrency: 2 })).toBe(1);
    expect(maxExtractWorkers({ deviceMemory: 8, hardwareConcurrency: undefined })).toBe(1);
  });

  it('PDF が大きいほど、写しを持つ Worker の数を減らす', () => {
    expect(extractWorkersForBytes(1024 * 1024)).toBeGreaterThanOrEqual(3);
    expect(extractWorkersForBytes(100 * 1024 * 1024)).toBe(3);
    expect(extractWorkersForBytes(200 * 1024 * 1024)).toBe(1);
  });

  it('しきい値以下の文書は Worker 0 だけにし、それより長い文書は 1 つあたり 8 ページ以上にする', () => {
    expect(extractWorkersForPages(PARALLEL_EXTRACT_THRESHOLD_PAGES - 1, 3)).toBe(1);
    expect(extractWorkersForPages(PARALLEL_EXTRACT_THRESHOLD_PAGES, 3)).toBe(1);
    expect(extractWorkersForPages(PARALLEL_EXTRACT_THRESHOLD_PAGES + 1, 3)).toBeGreaterThan(1);
    expect(extractWorkersForPages(16, 3)).toBe(2);
    expect(extractWorkersForPages(17, 3)).toBe(3);
    expect(extractWorkersForPages(57, 2)).toBe(2);
    expect(extractWorkersForPages(500, 3)).toBe(3);
  });
});

/** ページごとの抽出を使う ExtractClient。workers[0] が Worker 0、workers[1] が描画の補助、workers[2] が抽出だけの Worker。 */
function parallelSetup() {
  const workers: FakeWorker[] = [];
  const clock = new FakeClock();
  const client = new ExtractClient({
    renderHelper: true,
    extractWorkers: 3,
    createWorker: () => {
      const w = new FakeWorker();
      workers.push(w);
      return w as unknown as Worker;
    },
    setTimeout: clock.setTimeout,
    clearTimeout: clock.clearTimeout,
  });
  const [main, helper, extra] = workers;
  if (main === undefined || helper === undefined || extra === undefined) throw new Error('Worker が 3 つ作られていない');
  return { main, helper, extra, workers, clock, client };
}

/** ページ start 以上 end 未満の、かたまりの中で閉じた受け渡しの型（ページごとに字形 1 つ）。 */
function chunk(start: number, end: number) {
  const b = new ExtractBuilder();
  const font = b.addFont('CMR10', 0, MathClass.None);
  for (let p = start; p < end; p += 1) {
    b.beginPage(p, 64, 64);
    b.addGlyph({ text: 'a', x: p, y: 0, w: 1, h: 1, depth: 0, fontId: font, size: 1 });
    b.endPage();
  }
  return b.build();
}

interface PagesRequest {
  type: 'extractPages';
  requestId: number;
  start: number;
  end: number;
}

function pagesRequests(worker: FakeWorker): PagesRequest[] {
  return worker.posted.filter((m) => (m as { type: string }).type === 'extractPages') as PagesRequest[];
}

/** worker に頼んだ最後のかたまりを、その範囲の受け渡しの型で返す（end は numPages で頭打ちにする）。 */
function replyPages(worker: FakeWorker, numPages: number) {
  const last = pagesRequests(worker).at(-1);
  if (last === undefined) throw new Error('extractPages を送っていない');
  const data = chunk(last.start, Math.min(last.end, numPages));
  worker.reply({ type: 'pagesExtracted', requestId: last.requestId, data });
  return data;
}

describe('ExtractClient のページごとの抽出（ADR-0011）', () => {
  // しきい値の初期値を bench で決め直しても通るよう、ページの番号はしきい値からの差で書く。
  const T = PARALLEL_EXTRACT_THRESHOLD_PAGES;
  it('Worker 0 と描画の補助に load を送り、Worker 0 には loaded を待たずに先頭のページを頼む。抽出だけの Worker にはまだ送らない', () => {
    const { main, helper, extra, client } = parallelSetup();
    void client.extract(PDF, RESOURCES);
    expect(main.posted).toEqual([
      { type: 'load', pdf: expect.any(ArrayBuffer), resources: RESOURCES },
      { type: 'extractPages', requestId: expect.any(Number), start: 0, end: PARALLEL_EXTRACT_THRESHOLD_PAGES },
    ]);
    expect(helper.posted).toEqual([{ type: 'load', pdf: expect.any(ArrayBuffer), resources: RESOURCES }]);
    expect(extra.posted).toEqual([]);
  });

  it('しきい値より短い文書は、Worker 0 の 1 つのかたまりをそのまま返し、抽出だけの Worker を止め、進み具合はページごとに伝える', async () => {
    const { main, extra, client } = parallelSetup();
    const progress: [number, number][] = [];
    const promise = client.extract(PDF, RESOURCES, (done, total) => progress.push([done, total]));
    main.reply({ type: 'loaded', numPages: 10 });
    expect(10).toBeLessThan(T);
    expect(extra.terminated).toBe(true);
    expect(extra.posted).toEqual([]);
    main.reply({ type: 'progress', done: 1, total: 10 });
    const data = replyPages(main, 10);
    await expect(promise).resolves.toBe(data);
    expect(progress).toEqual([
      [1, 10],
      [10, 10],
    ]);
  });

  it('しきい値ちょうどの文書は、Worker 0 の最初のかたまりで全ページを抽出し、抽出だけの Worker を止める', async () => {
    const { main, helper, extra, client } = parallelSetup();
    const promise = client.extract(PDF, RESOURCES);
    main.reply({ type: 'loaded', numPages: T });
    expect(extra.terminated).toBe(true);
    expect(extra.posted).toEqual([]);
    helper.reply({ type: 'loaded', numPages: T });
    expect(pagesRequests(helper)).toEqual([]);
    const data = replyPages(main, T);
    await expect(promise).resolves.toBe(data);
  });

  it('しきい値より 1 ページ長い文書は、残りの 1 ページをほかの Worker に頼む', async () => {
    const { main, helper, extra, client } = parallelSetup();
    const promise = client.extract(PDF, RESOURCES);
    main.reply({ type: 'loaded', numPages: T + 1 });
    helper.reply({ type: 'loaded', numPages: T + 1 });
    expect(pagesRequests(helper).map((r) => [r.start, r.end])).toEqual([[T, T + 1]]);
    expect(extra.terminated).toBe(true);
    replyPages(helper, T + 1);
    replyPages(main, T + 1);
    const result = await promise;
    expect(result.pages.length / 12).toBe(T + 1);
  });

  it('長い文書は、残りのページを 4 ページずつ手の空いた Worker に頼み、ページの順につなぐ。終えたら抽出だけの Worker を描画に使う（ADR-0024）', async () => {
    const { main, helper, extra, client } = parallelSetup();
    const numPages = T + 16;
    const progress: number[] = [];
    const promise = client.extract(PDF, RESOURCES, (done) => progress.push(done));
    main.reply({ type: 'loaded', numPages });
    expect(extra.posted).toEqual([{ type: 'load', pdf: expect.any(ArrayBuffer), resources: RESOURCES }]);
    helper.reply({ type: 'loaded', numPages });
    extra.reply({ type: 'loaded', numPages });
    expect(EXTRACT_CHUNK_PAGES).toBe(4);
    expect(pagesRequests(helper).map((r) => [r.start, r.end])).toEqual([[T, T + 4]]);
    expect(pagesRequests(extra).map((r) => [r.start, r.end])).toEqual([[T + 4, T + 8]]);
    // 返る順はページの順でなくてよい。
    const parts = new Map<number, ReturnType<typeof chunk>>();
    parts.set(T + 4, replyPages(extra, numPages));
    expect(pagesRequests(extra).map((r) => r.start)).toEqual([T + 4, T + 8]);
    parts.set(T, replyPages(helper, numPages));
    expect(pagesRequests(helper).map((r) => r.start)).toEqual([T, T + 12]);
    parts.set(T + 8, replyPages(extra, numPages));
    parts.set(T + 12, replyPages(helper, numPages));
    expect(extra.terminated).toBe(false);
    parts.set(0, replyPages(main, numPages));
    const result = await promise;
    const expected = mergeExtracted([0, T, T + 4, T + 8, T + 12].map((s) => parts.get(s) ?? chunk(0, 0)));
    expect(result).toEqual(expected);
    expect(extra.terminated).toBe(false);
    expect(helper.terminated).toBe(false);
    expect(progress).toEqual([4, 8, 12, 16, numPages]);
  });

  /** worker に送った limitPages。 */
  function limits(worker: FakeWorker): { requestId: number; end: number }[] {
    return worker.posted.filter((m) => (m as { type: string }).type === 'limitPages') as { requestId: number; end: number }[];
  }

  /** worker に頼んだ最後のかたまりの、start 以上 end 未満の受け渡しの型を返す。 */
  function replyRange(worker: FakeWorker, start: number, end: number) {
    const last = pagesRequests(worker).at(-1);
    if (last === undefined) throw new Error('extractPages を送っていない');
    const data = chunk(start, end);
    worker.reply({ type: 'pagesExtracted', requestId: last.requestId, data });
    return data;
  }

  it('分けると決まったら、Worker 0 の最初のかたまりを取り分まで縮め、空いたページを手の空いた Worker に頼む（ADR-0022）', async () => {
    const { main, helper, extra, client } = parallelSetup();
    const numPages = T + 8;
    const share = Math.ceil(numPages / 3);
    const promise = client.extract(PDF, RESOURCES);
    main.reply({ type: 'loaded', numPages });
    const mainId = pagesRequests(main)[0]?.requestId;
    expect(limits(main)).toEqual([{ type: 'limitPages', requestId: mainId, end: share }]);
    helper.reply({ type: 'loaded', numPages });
    extra.reply({ type: 'loaded', numPages });
    expect(pagesRequests(helper).map((r) => [r.start, r.end])).toEqual([[T, T + 4]]);
    expect(pagesRequests(extra).map((r) => [r.start, r.end])).toEqual([[T + 4, T + 8]]);
    // Worker 0 は取り分まで縮められた。空いたページは、手の空いた Worker に 4 ページずつ頼む。
    main.reply({ type: 'pagesLimited', requestId: mainId, end: share });
    const parts = new Map<number, ReturnType<typeof chunk>>();
    parts.set(T, replyPages(helper, numPages));
    expect(pagesRequests(helper).at(-1)).toMatchObject({ start: share, end: share + 4 });
    parts.set(T + 4, replyPages(extra, numPages));
    expect(pagesRequests(extra).at(-1)).toMatchObject({ start: share + 4, end: T });
    parts.set(0, replyRange(main, 0, share));
    parts.set(share, replyPages(helper, numPages));
    parts.set(share + 4, replyPages(extra, numPages));
    const result = await promise;
    expect(result).toEqual(mergeExtracted([0, share, share + 4, T, T + 4].map((s) => parts.get(s) ?? chunk(0, 0))));
  });

  it('頼むページが残っていなければ、手の空いた Worker は、処理中の Worker のまだ始めていないページの後ろ半分を引き取る（ADR-0022）', async () => {
    const { main, helper, client } = parallelSetup();
    const numPages = T + 4;
    const promise = client.extract(PDF, RESOURCES);
    main.reply({ type: 'loaded', numPages });
    const mainId = pagesRequests(main)[0]?.requestId;
    // Worker 0 が取り分まで縮められなかった（もう先へ進んでいた）。
    main.reply({ type: 'pagesLimited', requestId: mainId, end: T });
    helper.reply({ type: 'loaded', numPages });
    main.reply({ type: 'progress', done: 3, total: numPages });
    const tail = replyPages(helper, numPages);
    // 4 ページ目を処理中と見なし、始めていない 5〜12 ページ目の後ろ半分を引き取る。
    const left = T - 4;
    expect(limits(main).at(-1)).toEqual({ type: 'limitPages', requestId: mainId, end: T - Math.floor(left / 2) });
    // Worker 0 はその間に先へ進み、引き取れるページが減った。
    main.reply({ type: 'pagesLimited', requestId: mainId, end: T - 2 });
    expect(pagesRequests(helper).at(-1)).toMatchObject({ start: T - 2, end: T });
    const head = replyRange(main, 0, T - 2);
    const middle = replyPages(helper, numPages);
    await expect(promise).resolves.toEqual(mergeExtracted([head, middle, tail]));
  });

  it('Worker 0 を取り分まで縮める応答を待っている間も、手の空いた Worker はほかの Worker から引き取る（ADR-0022）', async () => {
    const { main, helper, extra, client } = parallelSetup();
    const numPages = T + 8;
    const promise = client.extract(PDF, RESOURCES);
    main.reply({ type: 'loaded', numPages });
    expect(limits(main)).toHaveLength(1);
    helper.reply({ type: 'loaded', numPages });
    extra.reply({ type: 'loaded', numPages });
    extra.reply({ type: 'progress', done: T + 4, total: numPages });
    // Worker 0 は重いページの途中で、まだ pagesLimited を返していない。
    const first = replyPages(helper, numPages);
    const extraId = pagesRequests(extra)[0]?.requestId;
    expect(limits(extra)).toEqual([{ type: 'limitPages', requestId: extraId, end: T + 7 }]);
    extra.reply({ type: 'pagesLimited', requestId: extraId, end: T + 7 });
    expect(pagesRequests(helper).at(-1)).toMatchObject({ start: T + 7, end: T + 8 });
    const last = replyPages(helper, numPages);
    const second = replyRange(extra, T + 4, T + 7);
    const head = replyPages(main, numPages);
    await expect(promise).resolves.toEqual(mergeExtracted([head, first, second, last]));
  });

  it('処理中の Worker のまだ始めていないページが 1 ページ以下なら、引き取らない（ADR-0022）', async () => {
    const { main, helper, client } = parallelSetup();
    const numPages = T + 4;
    const promise = client.extract(PDF, RESOURCES);
    main.reply({ type: 'loaded', numPages });
    const mainId = pagesRequests(main)[0]?.requestId;
    main.reply({ type: 'pagesLimited', requestId: mainId, end: T });
    helper.reply({ type: 'loaded', numPages });
    main.reply({ type: 'progress', done: T - 2, total: numPages });
    const tail = replyPages(helper, numPages);
    expect(limits(main)).toHaveLength(1);
    const head = replyPages(main, numPages);
    await expect(promise).resolves.toEqual(mergeExtracted([head, tail]));
  });

  it('pagesLimited より先にかたまりを終えたら、縮めずにそのかたまりを受け取り、後から届いた pagesLimited は捨てる（ADR-0022）', async () => {
    const { main, helper, client } = parallelSetup();
    const numPages = T + 4;
    const promise = client.extract(PDF, RESOURCES);
    main.reply({ type: 'loaded', numPages });
    const mainId = pagesRequests(main)[0]?.requestId;
    helper.reply({ type: 'loaded', numPages });
    const head = replyPages(main, numPages);
    main.reply({ type: 'pagesLimited', requestId: mainId, end: 8 });
    const tail = replyPages(helper, numPages);
    await expect(promise).resolves.toEqual(mergeExtracted([head, tail]));
    expect(pagesRequests(helper)).toHaveLength(1);
  });

  it('頼んだ範囲と違うかたまりと、ほかの Worker に頼んだ要求の ID の応答は捨てる（セキュリティ）', async () => {
    const { main, helper, extra, client } = parallelSetup();
    const promise = client.extract(PDF, RESOURCES);
    const settled = settledFlag(promise);
    main.reply({ type: 'loaded', numPages: T + 6 });
    helper.reply({ type: 'loaded', numPages: T + 6 });
    extra.reply({ type: 'loaded', numPages: T + 6 });
    const helperId = pagesRequests(helper)[0]?.requestId;
    helper.reply({ type: 'pagesExtracted', requestId: helperId, data: chunk(T, T + 3) });
    extra.reply({ type: 'pagesExtracted', requestId: helperId, data: chunk(T, T + 4) });
    main.reply({ type: 'pagesExtracted', requestId: pagesRequests(main)[0]?.requestId, data: chunk(0, T - 1) });
    await Promise.resolve();
    expect(settled()).toBe(false);
    replyPages(helper, T + 6);
    replyPages(extra, T + 6);
    replyPages(main, T + 6);
    await expect(promise).resolves.toBeDefined();
  });

  it('かたまりが失敗したら新しく頼まず、頼んだ分を待ってから、ページの番号のいちばん小さい失敗で全体を失敗にする', async () => {
    const { main, helper, extra, client } = parallelSetup();
    const promise = client.extract(PDF, RESOURCES);
    const settled = settledFlag(promise);
    main.reply({ type: 'loaded', numPages: T + 16 });
    helper.reply({ type: 'loaded', numPages: T + 16 });
    extra.reply({ type: 'loaded', numPages: T + 16 });
    const extraId = pagesRequests(extra)[0]?.requestId;
    extra.reply({ type: 'failed', kind: 'limit', limitItem: 'operators', limit: 1_000_000, requestId: extraId });
    expect(pagesRequests(extra)).toHaveLength(1);
    const helperId = pagesRequests(helper)[0]?.requestId;
    helper.reply({ type: 'failed', kind: 'parse', requestId: helperId });
    expect(pagesRequests(helper)).toHaveLength(1);
    await Promise.resolve();
    expect(settled()).toBe(false);
    replyPages(main, T + 16);
    await expect(promise).rejects.toMatchObject({ kind: 'parse' });
    expect(extra.terminated).toBe(true);
  });

  it('かたまりごとには上限の内でも、合計が全体の上限を超えたら、全ページを待たずに新しく頼むのをやめて limit で失敗する', async () => {
    // かたまりの Rule をそれぞれ上限の 6 割にし、2 つ目を受け取った時点で合計が上限を超えるようにする（Codex のレビュー、PR #29）。
    const heavy = (start: number, end: number) => {
      const b = new ExtractBuilder();
      const font = b.addFont('CMR10', 0, MathClass.None);
      for (let p = start; p < end; p += 1) {
        b.beginPage(p, 64, 64);
        b.addGlyph({ text: 'a', x: p, y: 0, w: 1, h: 1, depth: 0, fontId: font, size: 1 });
        if (p === start) for (let r = 0; r < MAX_RULES * 0.6; r += 1) b.addRule({ x: 0, y: 0, w: 1, h: 1 });
        b.endPage();
      }
      return b.build();
    };
    const { main, helper, extra, client } = parallelSetup();
    const promise = client.extract(PDF, RESOURCES);
    const settled = settledFlag(promise);
    const numPages = T + 40;
    main.reply({ type: 'loaded', numPages });
    helper.reply({ type: 'loaded', numPages });
    extra.reply({ type: 'loaded', numPages });
    const helperReq = pagesRequests(helper)[0];
    const extraReq = pagesRequests(extra)[0];
    if (helperReq === undefined || extraReq === undefined) throw new Error('かたまりを頼んでいない');
    helper.reply({ type: 'pagesExtracted', requestId: helperReq.requestId, data: heavy(helperReq.start, helperReq.end) });
    // 1 つ目では上限の内なので、補助に次のかたまりを頼む。
    expect(pagesRequests(helper)).toHaveLength(2);
    extra.reply({ type: 'pagesExtracted', requestId: extraReq.requestId, data: heavy(extraReq.start, extraReq.end) });
    // 2 つ目で合計が上限を超えたので、抽出だけの Worker には新しく頼まない。
    expect(pagesRequests(extra)).toHaveLength(1);
    await Promise.resolve();
    // 頼んだ分（Worker 0 と補助の 2 つ目）を待ってから失敗にする。
    expect(settled()).toBe(false);
    replyPages(helper, numPages);
    replyPages(main, numPages);
    await expect(promise).rejects.toMatchObject({ kind: 'limit', limitItem: 'rules', limit: MAX_RULES });
  }, 30_000);

  it('全体の締め切りを過ぎたら、使っている Worker をすべて止めて timeout で失敗する', async () => {
    const { main, helper, extra, clock, client } = parallelSetup();
    const promise = client.extract(PDF, RESOURCES);
    main.reply({ type: 'loaded', numPages: T + 16 });
    expect(clock.delays()).toEqual([EXTRACT_TIMEOUT_MS]);
    clock.fireDelay(EXTRACT_TIMEOUT_MS);
    await expect(promise).rejects.toMatchObject({ kind: 'timeout' });
    expect([main.terminated, helper.terminated, extra.terminated]).toEqual([true, true, true]);
  });

  it('Worker 0 が開けなければ、その種類で失敗する', async () => {
    const { main, client } = parallelSetup();
    const promise = client.extract(PDF, RESOURCES);
    main.reply({ type: 'failed', kind: 'password' });
    await expect(promise).rejects.toMatchObject({ kind: 'password' });
  });

  it('描画の補助が開けなければ、補助を止めて、残りの Worker で抽出を続ける', async () => {
    const { main, helper, extra, client } = parallelSetup();
    const promise = client.extract(PDF, RESOURCES);
    main.reply({ type: 'loaded', numPages: T + 6 });
    helper.reply({ type: 'failed', kind: 'parse' });
    expect(helper.terminated).toBe(true);
    extra.reply({ type: 'loaded', numPages: T + 6 });
    replyPages(extra, T + 6);
    replyPages(extra, T + 6);
    expect(pagesRequests(extra).map((r) => r.start)).toEqual([T, T + 4]);
    replyPages(main, T + 6);
    const result = await promise;
    expect(result.pages.length / 12).toBe(T + 6);
  });

  it('かたまりを処理している間に Worker が error を出したら、全体を parse で失敗にする', async () => {
    const { main, helper, extra, client } = parallelSetup();
    const promise = client.extract(PDF, RESOURCES);
    main.reply({ type: 'loaded', numPages: T + 6 });
    helper.reply({ type: 'loaded', numPages: T + 6 });
    extra.reply({ type: 'loaded', numPages: T + 6 });
    extra.dispatchEvent(new Event('error'));
    await expect(promise).rejects.toMatchObject({ kind: 'parse' });
    expect(extra.terminated).toBe(true);
  });

  it('release では、抽出を parse で失敗させ、すべての Worker を止める', async () => {
    const { main, helper, extra, client } = parallelSetup();
    const promise = client.extract(PDF, RESOURCES);
    main.reply({ type: 'loaded', numPages: T + 6 });
    client.release();
    await expect(promise).rejects.toMatchObject({ kind: 'parse' });
    expect([main.terminated, helper.terminated, extra.terminated]).toEqual([true, true, true]);
  });

  it('抽出を終えたあとで描画の補助が load を処理し終えたら、そこから補助にも描く要求を送る', async () => {
    const { main, helper, client } = parallelSetup();
    const promise = client.extract(PDF, RESOURCES);
    main.reply({ type: 'loaded', numPages: 10 });
    replyPages(main, 10);
    await promise;
    const renders = [0, 1].map((index) => client.renderRegion(at(index)));
    expect(renderRequests(main).map((r) => r.index)).toEqual([0]);
    expect(renderRequests(helper)).toEqual([]);
    helper.reply({ type: 'loaded', numPages: 10 });
    expect(renderRequests(helper).map((r) => r.index)).toEqual([1]);
    main.reply({ type: 'regionsRendered', requestId: lastRequestId(main), blobs: [webp()] });
    helper.reply({ type: 'regionsRendered', requestId: lastRequestId(helper), blobs: [webp()] });
    await expect(Promise.all(renders)).resolves.toHaveLength(2);
  });

  // main.ts は、描画の補助を起動するとき（コアが 3 つ以上）は必ず extractWorkers を 2 以上にするので、
  // 製品では補助は open ではなく load で開く。補助の失敗の規則を、この経路でも確かめる（設計書 6 章「描画の補助の Worker」）。
  async function parallelExtracted(numPages: number) {
    const s = parallelSetup();
    const promise = s.client.extract(PDF, RESOURCES);
    s.main.reply({ type: 'loaded', numPages });
    s.helper.reply({ type: 'loaded', numPages });
    if (numPages > T) {
      s.extra.reply({ type: 'loaded', numPages });
      replyPages(s.helper, numPages);
      replyPages(s.extra, numPages);
    }
    replyPages(s.main, numPages);
    await promise;
    return s;
  }

  for (const numPages of [10, T + 8]) {
    it(`load で開いた描画の補助が最初の描く要求の間に error を出したら、補助を外し、その図をほかの Worker で描き直す（${String(numPages)} ページ）`, async () => {
      const { main, helper, extra, workers, client } = await parallelExtracted(numPages);
      const first = client.renderRegion(REGION);
      const second = client.renderRegion(at(1));
      expect(renderRequests(helper).map((r) => r.index)).toEqual([1]);
      helper.dispatchEvent(new Event('error'));
      expect(helper.terminated).toBe(true);
      // 補助は作り直さない。
      expect(workers).toHaveLength(3);
      if (numPages > T) {
        // ページごとの抽出に使った抽出だけの Worker が手が空いているので、そこで描き直す（ADR-0024）。
        expect(renderRequests(extra).map((r) => r.index)).toEqual([1]);
        extra.reply({ type: 'regionsRendered', requestId: lastRequestId(extra), blobs: [webp()] });
        main.reply({ type: 'regionsRendered', requestId: lastRequestId(main), blobs: [webp()] });
        await expect(Promise.all([first, second])).resolves.toHaveLength(2);
      } else {
        main.reply({ type: 'regionsRendered', requestId: lastRequestId(main), blobs: [webp()] });
        await first;
        expect(renderRequests(main).map((r) => r.index)).toEqual([0, 1]);
        main.reply({ type: 'regionsRendered', requestId: lastRequestId(main), blobs: [webp()] });
        await expect(second).resolves.toBeInstanceOf(Blob);
      }
      expect(client.isUnavailable()).toBe(false);
    });
  }

  it('load で開いた描画の補助への最初の描く要求は、loaded を受け取ってから送るので、10 秒の制限時間にする', async () => {
    const { clock, client } = await parallelExtracted(10);
    void client.renderRegion(REGION);
    void client.renderRegion(at(1));
    expect(clock.delays()).toEqual([10_000, 10_000]);
  });

  it('load で開いた描画の補助の 2 件目からの error では、補助を作り直して open で開き直させ、その図だけ crashed で失敗する', async () => {
    const { main, helper, workers, client } = await parallelExtracted(10);
    const first = client.renderRegion(REGION);
    const second = client.renderRegion(at(1));
    main.reply({ type: 'regionsRendered', requestId: lastRequestId(main), blobs: [webp()] });
    helper.reply({ type: 'regionsRendered', requestId: lastRequestId(helper), blobs: [webp()] });
    await Promise.all([first, second]);
    void client.renderRegion(at(2));
    const fourth = client.renderRegion(at(3));
    expect(renderRequests(helper).map((r) => r.index)).toEqual([1, 3]);
    helper.dispatchEvent(new Event('error'));
    await expect(fourth).rejects.toMatchObject({ kind: 'crashed' });
    expect(helper.terminated).toBe(true);
    expect(workers[3]?.posted[0]).toEqual({ type: 'open', pdf: expect.any(ArrayBuffer), resources: RESOURCES });
  });

  it(`PDF が ${String(MAX_PDF_BYTES_FOR_HELPER)} バイトを超えたら、描画の補助を止めて load を送らず、Worker 0 だけで描く`, async () => {
    const { main, helper, client } = parallelSetup();
    const promise = client.extract(new Uint8Array(MAX_PDF_BYTES_FOR_HELPER + 1), RESOURCES);
    expect(helper.terminated).toBe(true);
    expect(helper.posted).toEqual([]);
    main.reply({ type: 'loaded', numPages: 10 });
    replyPages(main, 10);
    await promise;
    void client.renderRegion(REGION);
    void client.renderRegion(at(1));
    expect(renderRequests(main).map((r) => r.index)).toEqual([0]);
  });

  it('extractWorkers を渡さなければ、これまでどおり Worker 0 に extract を送る', () => {
    const { worker, client } = setup();
    void client.extract(PDF, RESOURCES);
    expect((worker.posted[0] as { type: string }).type).toBe('extract');
  });
});

describe('ExtractClient の描画のまとめ方と、抽出に使った Worker での描画（ADR-0024）', () => {
  it('同じページの要求は 1 つの renderRegions にまとめて送り、blobs の null はその要求だけを失敗にする', async () => {
    const { worker, client } = await extractedSetup();
    const results = client.renderRegions([REGION, at(1), { ...REGION, index: 2 }]);
    expect(renderRequests(worker).map((r) => r.index)).toEqual([0]);
    expect(worker.posted.at(-1)).toMatchObject({ type: 'renderRegions', page: REGION.page });
    expect((worker.posted.at(-1) as { regions: unknown[] }).regions).toHaveLength(2);
    const blob = webp();
    worker.reply({ type: 'regionsRendered', requestId: lastRequestId(worker), blobs: [blob, null] });
    await expect(results[0]).resolves.toBe(blob);
    await expect(results[2]).rejects.toMatchObject({ kind: 'render' });
    // 別のページの要求は、前の応答のあとに送る。
    expect(renderRequests(worker).map((r) => r.index)).toEqual([0, 1]);
    worker.reply({ type: 'regionsRendered', requestId: lastRequestId(worker), blobs: [webp()] });
    await expect(results[1]).resolves.toBeInstanceOf(Blob);
  });

  it('時間切れでは、まとめた要求をすべて timeout で失敗にする', async () => {
    const { clock, client } = await extractedSetup();
    const results = client.renderRegions([REGION, { ...REGION, index: 1 }]);
    clock.fire();
    for (const r of results) await expect(r).rejects.toMatchObject({ kind: 'timeout' });
  });

  /** ページごとの抽出（20 ページ）を終えた ExtractClient。抽出だけの Worker も文書を開き終えている。 */
  async function parallelDone() {
    const T = PARALLEL_EXTRACT_THRESHOLD_PAGES;
    const numPages = T + 8;
    const s = parallelSetup();
    const promise = s.client.extract(PDF, RESOURCES);
    s.main.reply({ type: 'loaded', numPages });
    s.helper.reply({ type: 'loaded', numPages });
    s.extra.reply({ type: 'loaded', numPages });
    replyPages(s.helper, numPages);
    replyPages(s.extra, numPages);
    replyPages(s.main, numPages);
    await promise;
    return s;
  }

  it('ページごとの抽出に使った抽出だけの Worker も描画に使い、全体で同時に 3 件まで描く', async () => {
    const { main, helper, extra, client } = await parallelDone();
    expect(MAX_CONCURRENT_RENDERS).toBe(3);
    const renders = [0, 1, 2, 3].map((index) => client.renderRegion(at(index)));
    expect(renderRequests(main).map((r) => r.index)).toEqual([0]);
    expect(renderRequests(helper).map((r) => r.index)).toEqual([1]);
    expect(renderRequests(extra).map((r) => r.index)).toEqual([2]);
    extra.reply({ type: 'regionsRendered', requestId: lastRequestId(extra), blobs: [webp()] });
    await renders[2];
    expect(renderRequests(extra).map((r) => r.index)).toEqual([2, 3]);
    for (const w of [main, helper, extra]) w.reply({ type: 'regionsRendered', requestId: lastRequestId(w), blobs: [webp()] });
    await expect(Promise.all(renders)).resolves.toHaveLength(4);
  });

  it('描画に使う抽出だけの Worker が error を出したら、その図を crashed で失敗にし、作り直さずに外す', async () => {
    const { main, helper, extra, workers, client } = await parallelDone();
    const renders = [0, 1, 2, 3].map((index) => client.renderRegion(at(index)));
    extra.dispatchEvent(new Event('error'));
    await expect(renders[2]).rejects.toMatchObject({ kind: 'crashed' });
    expect(extra.terminated).toBe(true);
    expect(workers).toHaveLength(3);
    // 残りは Worker 0 と補助で描く。
    main.reply({ type: 'regionsRendered', requestId: lastRequestId(main), blobs: [webp()] });
    await renders[0];
    expect(renderRequests(main).map((r) => r.index)).toEqual([0, 3]);
    main.reply({ type: 'regionsRendered', requestId: lastRequestId(main), blobs: [webp()] });
    helper.reply({ type: 'regionsRendered', requestId: lastRequestId(helper), blobs: [webp()] });
    await expect(Promise.all([renders[0], renders[1], renders[3]])).resolves.toHaveLength(3);
    expect(client.isUnavailable()).toBe(false);
  });

  it('描画に使う抽出だけの Worker の時間切れでは、その図を timeout で失敗にし、作り直さずに外す', async () => {
    const { extra, clock, workers, client } = await parallelDone();
    const renders = [0, 1, 2].map((index) => client.renderRegion(at(index)));
    clock.fire();
    for (const r of renders) await expect(r).rejects.toMatchObject({ kind: 'timeout' });
    expect(extra.terminated).toBe(true);
    // Worker 0 と補助は作り直し、抽出だけの Worker は作り直さない。
    expect(workers).toHaveLength(5);
  });

  it('描く対象が 1 つ以下で補助を止めるときは、描画に使う抽出だけの Worker も止める', async () => {
    const { main, helper, extra, client } = await parallelDone();
    client.stopHelper();
    expect(helper.terminated).toBe(true);
    expect(extra.terminated).toBe(true);
    const render = client.renderRegion(REGION);
    main.reply({ type: 'regionsRendered', requestId: lastRequestId(main), blobs: [webp()] });
    await expect(render).resolves.toBeInstanceOf(Blob);
  });

  it('ページごとの抽出が失敗したら、抽出だけの Worker は描画に使わずに止める', async () => {
    const s = parallelSetup();
    const promise = s.client.extract(PDF, RESOURCES);
    s.main.reply({ type: 'loaded', numPages: PARALLEL_EXTRACT_THRESHOLD_PAGES + 8 });
    s.extra.reply({ type: 'loaded', numPages: PARALLEL_EXTRACT_THRESHOLD_PAGES + 8 });
    s.main.reply({ type: 'failed', kind: 'parse', requestId: lastPagesId(s.main) });
    replyPages(s.extra, PARALLEL_EXTRACT_THRESHOLD_PAGES + 8);
    s.helper.reply({ type: 'loaded', numPages: PARALLEL_EXTRACT_THRESHOLD_PAGES + 8 });
    await expect(promise).rejects.toMatchObject({ kind: 'parse' });
    expect(s.extra.terminated).toBe(true);
  });
});

function lastPagesId(worker: FakeWorker): number {
  const last = [...worker.posted].reverse().find((m) => (m as { type: string }).type === 'extractPages') as
    | { requestId: number }
    | undefined;
  if (last === undefined) throw new Error('extractPages を送っていない');
  return last.requestId;
}
