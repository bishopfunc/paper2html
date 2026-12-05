// viewer から抽出 Worker を呼ぶ ExtractClient（設計書 6 章「viewer と抽出 Worker」、7 章「描き方」、14 章「安全性」）。
// Worker のモックはこのファイルの FakeWorker にまとめ、時計は差し替える（docs/dev/testing.md「モック」）。

import { describe, expect, it } from 'vitest';
import { ExtractBuilder } from '../src/extract/pack.ts';
import { MathClass } from '../src/shared/layout.ts';
import type { PdfjsResources } from '../src/shared/messages.ts';
import { ExtractClient, ExtractError, RenderError, type RegionRequest } from '../src/viewer/worker-client.ts';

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
    worker.reply({ type: 'regionRendered', requestId: 0, kind: 'figure', index: 0, blob: webp() });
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
  if (last?.type !== 'renderRegion') throw new Error('最後に送ったのが renderRegion でない');
  return last.requestId;
}

const webp = (): Blob => new Blob([new Uint8Array([1])], { type: 'image/webp' });

describe('ExtractClient の renderRegion', () => {
  it('renderRegion を送り、要求の ID が合う regionRendered の Blob を返す', async () => {
    const { worker, client } = await extractedSetup();
    const promise = client.renderRegion(REGION);
    expect(worker.posted.at(-1)).toEqual({ type: 'renderRegion', requestId: 0, ...REGION });
    const blob = webp();
    worker.reply({ type: 'regionRendered', requestId: 0, kind: 'figure', index: 0, blob });
    await expect(promise).resolves.toBe(blob);
  });

  it('要求は 1 つずつ送り、前の応答を受け取ってから次を送る', async () => {
    const { worker, client } = await extractedSetup();
    const first = client.renderRegion(REGION);
    const second = client.renderRegion({ ...REGION, index: 1 });
    expect(worker.posted.filter((m) => (m as { type: string }).type === 'renderRegion')).toHaveLength(1);
    worker.reply({ type: 'regionRendered', requestId: 0, kind: 'figure', index: 0, blob: webp() });
    await first;
    expect(worker.posted.at(-1)).toMatchObject({ type: 'renderRegion', requestId: 1, index: 1 });
    worker.reply({ type: 'regionRendered', requestId: 1, kind: 'figure', index: 1, blob: webp() });
    await expect(second).resolves.toBeInstanceOf(Blob);
  });

  it('要求の ID が合わない応答と、許さない型の Blob は捨てて、待ち続ける（セキュリティ）', async () => {
    const { worker, client } = await extractedSetup();
    const promise = client.renderRegion(REGION);
    worker.reply({ type: 'regionRendered', requestId: 7, kind: 'figure', index: 0, blob: webp() });
    worker.reply({
      type: 'regionRendered',
      requestId: 0,
      kind: 'figure',
      index: 0,
      blob: new Blob(['<svg/>'], { type: 'image/svg+xml' }),
    });
    worker.reply({ type: 'failed', kind: 'render', requestId: 7 });
    const blob = webp();
    worker.reply({ type: 'regionRendered', requestId: 0, kind: 'figure', index: 0, blob });
    await expect(promise).resolves.toBe(blob);
  });

  it('要求の ID のある failed を受け取ったら、その図だけ render の RenderError で失敗し、次を送る', async () => {
    const { worker, client } = await extractedSetup();
    const first = client.renderRegion(REGION);
    const second = client.renderRegion({ ...REGION, index: 1 });
    worker.reply({ type: 'failed', kind: 'render', requestId: 0 });
    await expect(first).rejects.toMatchObject({ kind: 'render' });
    expect(lastRequestId(worker)).toBe(1);
    worker.reply({ type: 'regionRendered', requestId: 1, kind: 'figure', index: 1, blob: webp() });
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
    const second = client.renderRegion({ ...REGION, index: 1 });
    expect(clock.delays()).toEqual([30_000]);
    const fresh = workers[1];
    fresh?.reply({ type: 'regionRendered', requestId: lastRequestId(fresh), kind: 'figure', index: 1, blob: webp() });
    await second;
    void client.renderRegion({ ...REGION, index: 2 });
    expect(clock.delays()).toEqual([10_000]);
  });

  it('止めた Worker から遅れて届いた応答は捨てる', async () => {
    const { worker, workers, clock, client } = await extractedSetup();
    void client.renderRegion(REGION).catch(() => undefined);
    clock.fire();
    const second = client.renderRegion({ ...REGION, index: 1 });
    const id = lastRequestId(workers[1]);
    worker.reply({ type: 'regionRendered', requestId: id, kind: 'figure', index: 1, blob: webp() });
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
    const waiting = client.renderRegion({ ...REGION, index: 1 });
    const queued = client.renderRegion({ ...REGION, index: 2 });
    expect(client.isUnavailable()).toBe(false);
    workers[1]?.reply({ type: 'failed', kind: 'parse' });
    expect(client.isUnavailable()).toBe(true);
    await expect(waiting).rejects.toMatchObject({ kind: 'unavailable' });
    await expect(queued).rejects.toMatchObject({ kind: 'unavailable' });
    await expect(client.renderRegion({ ...REGION, index: 3 })).rejects.toMatchObject({ kind: 'unavailable' });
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
    await expect(client.renderRegion({ ...REGION, index: 1 })).rejects.toMatchObject({ kind: 'unavailable' });
  });

  it('抽出のあと描く要求を待っている間に Worker が error を出したら、作り直して open で開き直す', async () => {
    const { worker, workers, client } = await extractedSetup();
    worker.dispatchEvent(new Event('error'));
    expect(worker.terminated).toBe(true);
    expect(workers[1]?.posted[0]).toMatchObject({ type: 'open' });
    const promise = client.renderRegion(REGION);
    const fresh = workers[1];
    fresh?.reply({ type: 'regionRendered', requestId: lastRequestId(fresh), kind: 'figure', index: 0, blob: webp() });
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
