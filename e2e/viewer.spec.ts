// viewer で、テスト用 PDF を変換して表示する（設計書 14 章「E2E」、7 章「ワンクリック変換」、13 章）。
// 今のコアは仮の実装なので、本文の語が段落に出ることまでを確かめる。見出しと数式は各担当が足す。

import { expect, test } from './fixtures.ts';

test.describe('viewer', () => {
  test('テスト用 PDF の URL で開くと、本文の語が段落に表示される', async ({ page, viewerUrl }) => {
    await page.goto(viewerUrl('basic.pdf'));

    // 概要も段落なので、最初の段落ではなく、本文の語を含む段落を探す。
    const paragraphs = page.getByTestId('viewer-paragraph');
    await expect(paragraphs.filter({ hasText: 'quick brown fox' })).toHaveCount(1);
    await expect(page.getByTestId('viewer-status')).toBeHidden();
    await expect(page.getByTestId('viewer-error')).toBeHidden();
    await expect(page.getByRole('button', { name: '元の PDF', exact: true })).toBeVisible();
  });

  test('テスト用 PDF の URL で開くと、タブの URL の末尾を name=<PDF の名前>.html にし、src は変えない', async ({
    page,
    viewerUrl,
    pdfOrigin,
  }) => {
    await page.goto(viewerUrl('basic.pdf'));

    await expect(page).toHaveURL(/&name=basic\.html$/);
    expect(new URL(page.url()).searchParams.get('src')).toBe(`${pdfOrigin}/basic.pdf`);
  });

  test('変換の時間を performance.measure で記録する', async ({ page, viewerUrl }) => {
    await page.goto(viewerUrl('basic.pdf'));

    // measure は最初の描画を待ってから記録するので、本文が出たあとも記録されるまで待つ。
    await expect
      .poll(() => page.evaluate(() => performance.getEntriesByType('measure').map((m) => m.name)))
      .toEqual(expect.arrayContaining(['pdf2html:convert', 'pdf2html:after-fetch']));
  });

  test('reason=file-access で開くと案内を出し、「拡張の詳細を開く」で拡張の詳細を新しいタブで開く', async ({
    page,
    context,
    extensionId,
  }) => {
    await page.goto(`chrome-extension://${extensionId}/viewer.html?reason=file-access`);

    await expect(page.getByTestId('viewer-error')).toContainText(
      'PC に保存した PDF を読むには、拡張の詳細で『ファイルの URL へのアクセスを許可』をオンにしてください。',
    );
    const opened = context.waitForEvent('page');
    await page.getByRole('button', { name: '拡張の詳細を開く' }).click();
    await expect.poll(async () => (await opened).url()).toBe(`chrome://extensions/?id=${extensionId}`);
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
