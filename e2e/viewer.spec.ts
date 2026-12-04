// viewer で、テスト用 PDF を変換して表示する（設計書 14 章「E2E」、7 章「ワンクリック変換」、13 章）。
// 今のコアは仮の実装なので、本文の語が段落に出ることまでを確かめる。見出しと数式は各担当が足す。

import { expect, test } from './fixtures.ts';

test.describe('viewer', () => {
  test('テスト用 PDF の URL で開くと、本文の語が段落に表示される', async ({ page, viewerUrl }) => {
    await page.goto(viewerUrl('basic.pdf'));

    const paragraphs = page.getByTestId('viewer-paragraph');
    await expect(paragraphs.first()).toContainText('quick brown fox');
    await expect(page.getByTestId('viewer-status')).toBeHidden();
    await expect(page.getByTestId('viewer-error')).toBeHidden();
    await expect(page.getByRole('button', { name: '元の PDF', exact: true })).toBeVisible();
  });

  test('変換の時間を performance.measure で記録する', async ({ page, viewerUrl }) => {
    await page.goto(viewerUrl('basic.pdf'));
    await expect(page.getByTestId('viewer-paragraph').first()).toBeVisible();

    const names = await page.evaluate(() =>
      performance.getEntriesByType('measure').map((m) => m.name),
    );
    expect(names).toEqual(expect.arrayContaining(['pdf2html:convert', 'pdf2html:after-fetch']));
  });

  test('src が許さないスキームなら、取得せずにエラーを出し、「元の PDF を開く」を出さない', async ({
    page,
    extensionId,
  }) => {
    await page.goto(`chrome-extension://${extensionId}/viewer.html?src=${encodeURIComponent('javascript:alert(1)')}`);

    const error = page.getByTestId('viewer-error');
    await expect(error).toBeVisible();
    await expect(error).toContainText('このタブの URL は変換できません。PDF を開いたタブでアイコンを押してください。');
    await expect(page.getByRole('button', { name: '元の PDF を開く' })).toBeHidden();
  });
});
