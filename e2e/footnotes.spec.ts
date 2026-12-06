// 題名の脚注と本文の脚注のある 1 段組みの fixture（fixtures/tex/footnotes.tex）を viewer で変換した表示
// （設計書 14 章「E2E」、7 章「脚注」、9 章「表示の状態」）。期待値は footnotes.tex のソースから書いた。

import { expect, test } from './fixtures.ts';
import { expectFootnotes } from './footnote-checks.ts';

test.describe('viewer（脚注）', () => {
  test('題名の脚注は著者の欄のすぐ下に小さく出て著者名の右肩の記号から飛べ、本文の脚注は囲みに入り右肩の番号から脚注のカードが出る', async ({
    page,
    viewerUrl,
  }) => {
    await page.goto(viewerUrl('footnotes.pdf'));
    await expect(page.getByTestId('viewer-status')).toBeHidden({ timeout: 15_000 });
    await expect(page.getByTestId('viewer-error')).toBeHidden();

    await expectFootnotes(page, 'viewer');
  });
});
