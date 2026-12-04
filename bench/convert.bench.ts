// fixtures/pdf/ の各 PDF の変換の時間を測る（設計書 14 章「速さ」、7 章「ワンクリック変換」の 9、15 章 U16）。
// 1 秒の目標は、PDF の取得を終えてから本文と数式を表示し終えるまで（pdf2html:after-fetch）に当てる（U16、利用者が確かめた）。
// viewer の読み込みの開始からの時間（pdf2html:convert）も記録する。
// 段階ごとの記録（Worker と pdf.js と WASM の読み込み、抽出、複製、変換、KaTeX、最初の描画）は、各段階の担当が measure を足して増やす。
// 結果は、機種と日付とともに PR の本文に書く（docs/dev/testing.md「変更の種類ごとに足すテスト」）。

import { readdirSync } from 'node:fs';
import { join } from 'node:path';
import { expect, test } from '../e2e/fixtures.ts';

const TARGET_MS = 1000;
const pdfs = readdirSync(join(import.meta.dirname, '..', 'fixtures', 'pdf'))
  .filter((f) => f.endsWith('.pdf'))
  .sort();
if (pdfs.length === 0) throw new Error('fixtures/pdf/ に PDF がありません。npm run fixtures で作ってください。');

for (const pdf of pdfs) {
  test(`${pdf} の変換が、取得を終えてから 1 秒以内に終わる`, async ({ page, viewerUrl }, testInfo) => {
    await page.goto(viewerUrl(pdf));
    await expect
      .poll(() => page.evaluate(() => performance.getEntriesByName('pdf2html:after-fetch').length), {
        timeout: 30_000,
      })
      .toBe(1);
    const measures = await page.evaluate(() =>
      Object.fromEntries(performance.getEntriesByType('measure').map((m) => [m.name, m.duration])),
    );
    const afterFetch = measures['pdf2html:after-fetch'] ?? Number.POSITIVE_INFINITY;
    const total = measures['pdf2html:convert'] ?? Number.POSITIVE_INFINITY;
    const line = `${pdf}: 取得のあと ${afterFetch.toFixed(1)} ms、viewer の読み込みから ${total.toFixed(1)} ms`;
    console.log(line);
    testInfo.annotations.push({ type: 'bench', description: line });
    expect(afterFetch).toBeLessThanOrEqual(TARGET_MS);
  });
}
