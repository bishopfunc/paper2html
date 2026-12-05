// 長い PDF をページごとに複数の抽出 Worker で抽出しても、Worker 0 だけで抽出したときと同じ本文になること
// （設計書 6 章「ページごとの抽出の並列」、14 章「速さ」、ADR-0011）。
// Worker 0 だけで抽出させるには、navigator.hardwareConcurrency を 2 に見せる（maxExtractWorkers が 1 になり、extract を送る）。
// 製品のコードにテスト用の切り替えを足さずに、2 つの経路を同じビルドで比べるためである。

import type { Page } from '@playwright/test';
import { PARALLEL_EXTRACT_MIN_PAGES } from '../extension/src/shared/limits.ts';
import { expect, test } from './fixtures.ts';
import { waitForConversion } from './layout-checks.ts';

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
  let workers = 0;
  page.on('worker', () => {
    workers += 1;
  });
  // long.pdf は 57 ページで、しきい値より長い。
  expect(PARALLEL_EXTRACT_MIN_PAGES).toBeLessThan(57);
  const parallel = await convertedHtml(page, viewerUrl('long.pdf'));
  const cores = await page.evaluate(() => navigator.hardwareConcurrency);
  // Worker 0、描画の補助、抽出だけの Worker の 3 つ（機種の条件は worker-client.ts の maxExtractWorkers）。
  // コアが 4 つ以上の機種でだけ 3 つになる。
  if (cores >= 4) expect(workers).toBe(3);
  await expect(page.getByTestId('viewer-article').locator('.is-failed')).toHaveCount(0);

  const sequentialPage = await context.newPage();
  await sequentialPage.addInitScript(() => {
    Object.defineProperty(Navigator.prototype, 'hardwareConcurrency', { get: () => 2 });
  });
  let sequentialWorkers = 0;
  sequentialPage.on('worker', () => {
    sequentialWorkers += 1;
  });
  const sequential = await convertedHtml(sequentialPage, viewerUrl('long.pdf'));
  expect(sequentialWorkers).toBe(1);
  expect(parallel.length).toBeGreaterThan(0);
  expect(parallel).toBe(sequential);
});
