// 長い PDF をページごとに複数の抽出 Worker で抽出しても、Worker 0 だけで抽出したときと同じ本文になること
// （設計書 6 章「ページごとの抽出の並列」、14 章「速さ」、ADR-0011、ADR-0022）。
// 2 つの経路は、navigator.hardwareConcurrency と deviceMemory を見せかけて選ぶ。
// 10 コアに見せると Worker 0、描画の補助、抽出だけの Worker の 3 つで分け、2 コアに見せると Worker 0 だけで extract を送る。
// 製品のコードにテスト用の切り替えを足さずに、2 つの経路を同じビルドで比べるためである。
// 分けたことは、Worker の数ではなく、viewer と抽出 Worker の間のメッセージを記録して確かめる。
// Worker は、ページの数が分かる前に起動するので、数だけではページを分けずに Worker 0 だけで抽出しても区別できないためである。

import type { Page } from '@playwright/test';
import { PARALLEL_EXTRACT_THRESHOLD_PAGES } from '../extension/src/shared/limits.ts';
import { expect, test } from './fixtures.ts';
import { waitForConversion } from './layout-checks.ts';

/** Worker ごとの、viewer から送ったメッセージと Worker から受け取ったメッセージの type の列（Worker を作った順）。 */
interface WorkerLog {
  sent: string[];
  received: string[];
}

/**
 * 機種の値を見せかけ、Worker のコンストラクタを包んで、メッセージの type を作った順の Worker ごとに記録する。
 * 中身は記録しない（PDF の写しを持たないため）。
 */
async function instrument(page: Page, cores: number): Promise<void> {
  await page.addInitScript((hardwareConcurrency) => {
    Object.defineProperty(Navigator.prototype, 'hardwareConcurrency', { get: () => hardwareConcurrency });
    Object.defineProperty(Navigator.prototype, 'deviceMemory', { get: () => 8 });
    const logs: { sent: string[]; received: string[] }[] = [];
    Reflect.set(globalThis, 'pdf2htmlWorkerLogs', logs);
    const typeOf = (data: unknown): string =>
      typeof data === 'object' && data !== null && typeof Reflect.get(data, 'type') === 'string'
        ? String(Reflect.get(data, 'type'))
        : '?';
    const Original = globalThis.Worker;
    class RecordingWorker extends Original {
      private readonly log: { sent: string[]; received: string[] };
      constructor(url: string | URL, options?: WorkerOptions) {
        super(url, options);
        const log = { sent: [] as string[], received: [] as string[] };
        this.log = log;
        logs.push(log);
        this.addEventListener('message', (event: MessageEvent<unknown>) => {
          log.received.push(typeOf(event.data));
        });
      }
      override postMessage(message: unknown, transfer?: Transferable[] | StructuredSerializeOptions): void {
        this.log.sent.push(typeOf(message));
        if (Array.isArray(transfer)) super.postMessage(message, transfer);
        else super.postMessage(message, transfer);
      }
    }
    globalThis.Worker = RecordingWorker;
  }, cores);
}

async function workerLogs(page: Page): Promise<WorkerLog[]> {
  return page.evaluate(() => Reflect.get(globalThis, 'pdf2htmlWorkerLogs') as WorkerLog[]);
}

/** 変換を終え、reader に渡す前の図と画像にする数式をすべて描き終えるまで待ち、本文の HTML を返す。 */
async function convertedHtml(page: Page, url: string): Promise<string> {
  await page.goto(url);
  await waitForConversion(page);
  await expect
    .poll(() => page.evaluate(() => performance.getEntriesByName('pdf2html:reader-document', 'measure').length), {
      timeout: 60_000,
    })
    .toBe(1);
  // blob: の URL は変換のたびに変わるので、比べる前に消す。
  return page.evaluate(() =>
    (document.querySelector('[data-testid="viewer-article"]')?.innerHTML ?? '').replace(/blob:[^"]*/g, 'blob:'),
  );
}

test('long.pdf をページごとに複数の抽出 Worker で抽出しても、Worker 0 だけで抽出したときと同じ本文と図になる', async ({
  context,
  page,
  viewerUrl,
}) => {
  test.setTimeout(120_000);
  // long.pdf は 57 ページで、しきい値より長い。
  expect(PARALLEL_EXTRACT_THRESHOLD_PAGES).toBeLessThan(57);
  await instrument(page, 10);
  const parallel = await convertedHtml(page, viewerUrl('long.pdf'));
  const logs = await workerLogs(page);
  // Worker 0、描画の補助、抽出だけの Worker の 3 つ（worker-client.ts の maxExtractWorkers と canStartRenderHelper）。
  expect(logs).toHaveLength(3);
  const [main, helper, extra] = logs;
  // Worker 0 は先頭のしきい値ぶんを、抽出だけの Worker は残りのかたまりを抽出した。
  expect(main?.sent.slice(0, 2)).toEqual(['load', 'extractPages']);
  expect(main?.sent).not.toContain('extract');
  expect(extra?.sent[0]).toBe('load');
  expect(extra?.sent).toContain('extractPages');
  expect(extra?.received).toContain('pagesExtracted');
  // 描画の補助は load で開き、抽出のあとに図を描いた。抽出だけの Worker も、抽出のあとに図を描いた（ADR-0024）。
  expect(helper?.sent[0]).toBe('load');
  expect(helper?.received).toContain('regionsRendered');
  expect(extra?.received).toContain('regionsRendered');
  await expect(page.getByTestId('viewer-article').locator('.is-failed')).toHaveCount(0);

  const sequentialPage = await context.newPage();
  await instrument(sequentialPage, 2);
  const sequential = await convertedHtml(sequentialPage, viewerUrl('long.pdf'));
  const sequentialLogs = await workerLogs(sequentialPage);
  expect(sequentialLogs).toHaveLength(1);
  expect(sequentialLogs[0]?.sent[0]).toBe('extract');
  expect(sequentialLogs[0]?.sent).not.toContain('extractPages');
  expect(parallel.length).toBeGreaterThan(0);
  expect(parallel).toBe(sequential);
});

test('front-heavy.pdf では、Worker 0 にかたまりの途中で limitPages が届いて pagesLimited が返り、Worker 0 だけで抽出したときと同じ本文になる（ADR-0022）', async ({
  context,
  page,
  viewerUrl,
}) => {
  test.setTimeout(120_000);
  // front-heavy.pdf は 20 ページで、3 つの Worker に分けると Worker 0 の取り分（7 ページ）が最初のかたまりより小さい。
  // pdf.js の fake worker の受け渡しはマイクロタスクで進むので、Worker がページの合間に譲らなければ、
  // limitPages はかたまりを終えた後に届き、Worker は pagesLimited を返さない（worker.ts の yieldTask）。
  expect(Math.ceil(20 / 3)).toBeLessThan(PARALLEL_EXTRACT_THRESHOLD_PAGES);
  await instrument(page, 10);
  const parallel = await convertedHtml(page, viewerUrl('front-heavy.pdf'));
  const [main] = await workerLogs(page);
  expect(main?.sent.slice(0, 3)).toEqual(['load', 'extractPages', 'limitPages']);
  expect(main?.received).toContain('pagesLimited');
  expect(main?.received.indexOf('pagesLimited')).toBeLessThan(main?.received.indexOf('pagesExtracted') ?? -1);
  await expect(page.getByTestId('viewer-article').locator('.is-failed')).toHaveCount(0);

  const sequentialPage = await context.newPage();
  await instrument(sequentialPage, 2);
  const sequential = await convertedHtml(sequentialPage, viewerUrl('front-heavy.pdf'));
  expect(parallel.length).toBeGreaterThan(0);
  expect(parallel).toBe(sequential);
});
