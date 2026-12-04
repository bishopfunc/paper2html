// viewer から抽出 Worker を呼ぶ ExtractClient（設計書 6 章「viewer と抽出 Worker」、14 章「安全性」）。
// Worker のモックはこのファイルの FakeWorker にまとめ、時計は差し替える（docs/dev/testing.md「モック」）。

import { describe, expect, it } from 'vitest';
import { ExtractBuilder } from '../src/extract/pack.ts';
import { MathClass } from '../src/shared/layout.ts';
import type { PdfjsResources } from '../src/shared/messages.ts';
import { ExtractClient, ExtractError } from '../src/viewer/worker-client.ts';

const RESOURCES: PdfjsResources = {
  cMapUrl: 'chrome-extension://abc/pdfjs/cmaps/',
  standardFontDataUrl: 'chrome-extension://abc/pdfjs/standard_fonts/',
  wasmUrl: 'chrome-extension://abc/pdfjs/wasm/',
  workerSrc: 'chrome-extension://abc/pdfjs/pdf.worker.mjs',
};

/** postMessage を記録し、テストから応答とイベントを送れる Worker の偽物。 */
class FakeWorker extends EventTarget {
  posted: unknown[] = [];
  terminated = false;
  throwOnPost = false;
  postMessage(message: unknown): void {
    if (this.throwOnPost) throw new DOMException('DataCloneError');
    this.posted.push(message);
  }
  terminate(): void {
    this.terminated = true;
  }
  reply(data: unknown): void {
    this.dispatchEvent(new MessageEvent('message', { data }));
  }
}

/** 呼ばれた順に記録し、テストが fire() で進める時計。 */
class FakeClock {
  pending: (() => void)[] = [];
  cleared = 0;
  setTimeout = (fn: () => void): unknown => {
    this.pending.push(fn);
    return this.pending.length;
  };
  clearTimeout = (): void => {
    this.cleared += 1;
  };
  fire(): void {
    for (const fn of this.pending.splice(0)) fn();
  }
}

function setup() {
  const worker = new FakeWorker();
  const clock = new FakeClock();
  const client = new ExtractClient({
    createWorker: () => worker as unknown as Worker,
    setTimeout: clock.setTimeout,
    clearTimeout: clock.clearTimeout,
  });
  return { worker, clock, client };
}

function extracted() {
  const b = new ExtractBuilder();
  b.addFont('CMR10', 0, MathClass.None);
  b.beginPage(0, 64, 64);
  b.endPage();
  return b.build();
}

describe('ExtractClient', () => {
  it('extract を送り、extracted を受け取ったら中身を返して時計を止める', async () => {
    const { worker, clock, client } = setup();
    const promise = client.extract(new ArrayBuffer(8), RESOURCES);
    expect(worker.posted).toEqual([{ type: 'extract', pdf: expect.any(ArrayBuffer), resources: RESOURCES }]);
    const data = extracted();
    worker.reply({ type: 'extracted', data });
    await expect(promise).resolves.toBe(data);
    expect(clock.cleared).toBe(1);
  });

  it('形の違うメッセージは捨てて、次の応答を待つ', async () => {
    const { worker, client } = setup();
    const promise = client.extract(new ArrayBuffer(8), RESOURCES);
    worker.reply({ type: 'eval', code: '1' });
    worker.reply({ type: 'extracted', data: { pages: [] } });
    const data = extracted();
    worker.reply({ type: 'extracted', data });
    await expect(promise).resolves.toBe(data);
  });

  it('failed を受け取ったら、その種類と上限の ExtractError で失敗する', async () => {
    const { worker, client } = setup();
    const promise = client.extract(new ArrayBuffer(8), RESOURCES);
    worker.reply({ type: 'failed', kind: 'limit', limitItem: 'pages', limit: 500 });
    await expect(promise).rejects.toMatchObject({ kind: 'limit', limitItem: 'pages', limit: 500 });
  });

  it('Worker の error と messageerror のイベントでは parse の ExtractError で失敗する', async () => {
    for (const type of ['error', 'messageerror']) {
      const { worker, client } = setup();
      const promise = client.extract(new ArrayBuffer(8), RESOURCES);
      worker.dispatchEvent(new Event(type));
      await expect(promise).rejects.toMatchObject({ kind: 'parse' });
    }
  });

  it('制限時間を過ぎたら Worker を止め、timeout の ExtractError で失敗する', async () => {
    const { worker, clock, client } = setup();
    const promise = client.extract(new ArrayBuffer(8), RESOURCES);
    clock.fire();
    await expect(promise).rejects.toBeInstanceOf(ExtractError);
    await expect(promise).rejects.toMatchObject({ kind: 'timeout' });
    expect(worker.terminated).toBe(true);
  });

  it('時間切れのあとに届いた応答は無視する', async () => {
    const { worker, clock, client } = setup();
    const promise = client.extract(new ArrayBuffer(8), RESOURCES);
    clock.fire();
    worker.reply({ type: 'extracted', data: extracted() });
    await expect(promise).rejects.toMatchObject({ kind: 'timeout' });
  });

  it('postMessage が投げたら parse の ExtractError で失敗し、時計を止める', async () => {
    const { worker, clock, client } = setup();
    worker.throwOnPost = true;
    await expect(client.extract(new ArrayBuffer(8), RESOURCES)).rejects.toMatchObject({ kind: 'parse' });
    expect(clock.cleared).toBe(1);
  });
});
