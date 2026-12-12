// fixtures/pdf/ のどの PDF を変換しても、広い画面と狭い画面で表示が崩れないこと（設計書 9 章「表示の状態」、docs/dev/e2e.md「表示の崩れを確かめる」）。
// 確かめる中身は layout-checks.ts の expectReadableLayout と expectReadableText にある。

import { fixturePdfNames, test } from './fixtures.ts';
import {
  attachFullPage,
  expectCenteredFigures,
  expectReadableLayout,
  expectReadableText,
  waitForConversion,
} from './layout-checks.ts';

/** 確かめる画面の大きさ。ノートの PC の画面と、狭い画面の代表（iPhone の 375 × 812）。 */
const VIEWPORTS = [
  { label: '広い画面（1280 × 800）', width: 1280, height: 800 },
  { label: '狭い画面（375 × 812）', width: 375, height: 812 },
] as const;

for (const viewport of VIEWPORTS) {
  test.describe(`表示の崩れ（${viewport.label}）`, () => {
    test.use({ viewport: { width: viewport.width, height: viewport.height } });

    for (const name of fixturePdfNames()) {
      test(`${name} を変換すると、本文が列に収まり、重ならず、数式と図を描き終え、文字の並びが崩れない`, async ({
        page,
        viewerUrl,
      }, testInfo) => {
        // large.pdf（10 ページ、数式 200 個、図と表 10 個）の変換と、図を描き終えるまでを待てる長さにする。
        // long.pdf は、狭い画面で全体のスクリーンショットが 163 枚になる。CMEX の異体字セレクターを補正表で引くようにしてから
        // （issue #96）、それまで画像にしていた 264 個の数式を KaTeX で描くようになり、変換を終えるまでの時間は変わらない（6.9 秒）が、
        // スクリーンショットに時間がかかるようになった。GitHub のランナーで 120 秒を超えたので、long.pdf だけ長くする（2026-12-12）。
        test.setTimeout(name === 'long.pdf' ? 240_000 : 120_000);
        await page.goto(viewerUrl(name));
        await waitForConversion(page);

        await expectReadableLayout(page);
        await expectCenteredFigures(page);
        await expectReadableText(page);
        await attachFullPage(page, testInfo, `${name}-${String(viewport.width)}.png`);
      });
    }
  });
}
