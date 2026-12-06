// 著者を 1 人ずつのまとまりで横に並べた fixture（fixtures/tex/authors-grid.tex）を viewer で変換した表示
// （設計書 14 章「E2E」、7 章「題名、著者、概要」の著者の欄の格子、9 章「表示の状態」の題名の見出し）。

import { expect, test } from './fixtures.ts';
import { expectAuthorGrid } from './author-grid-checks.ts';

test.describe('viewer（著者の欄）', () => {
  test('横に並べた著者は、段ごとにセルを並べた格子で出て、名前が太字、メールが等幅で、右肩の記号から題名の脚注へ飛べる', async ({
    page,
    viewerUrl,
  }) => {
    await page.goto(viewerUrl('authors-grid.pdf'));
    await expect(page.getByTestId('viewer-status')).toBeHidden({ timeout: 15_000 });
    await expect(page.getByTestId('viewer-error')).toBeHidden();

    await expectAuthorGrid(page, 'viewer');
  });
});
