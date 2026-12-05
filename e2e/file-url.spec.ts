// file:// の PDF を、「ローカルのファイルの読み込みを許可」を押して file:///* を許可してから変換する（ADR-0007、設計書 6 章「操作」、7 章「ワンクリック変換」の 4、13 章）。
// Playwright の Chromium では、確認の画面が出ずに許可される（2026-12-04 の実測、ADR-0007）。本物の Chrome の確認の画面は手で確かめる（docs/dev/e2e.md「E2E で確かめられないこと」）。

import { join } from 'node:path';
import { pathToFileURL } from 'node:url';
import { expect, fixturePdfDir, test } from './fixtures.ts';
import { waitForConversion } from './layout-checks.ts';

test.describe('file:// の PDF', () => {
  test('file:///* を許可する前は案内とボタンを出し、ボタンを押して許可すると変換して本文を出す', async ({
    page,
    extensionId,
  }) => {
    const src = pathToFileURL(join(fixturePdfDir, 'basic.pdf')).href;
    await page.goto(`chrome-extension://${extensionId}/viewer.html?src=${encodeURIComponent(src)}`);

    const error = page.getByTestId('viewer-error');
    await expect(error).toContainText('PC に保存した PDF を読むには、ローカルのファイルの読み込みを許可してください。');
    const grant = page.getByTestId('viewer-error-grant-file');
    await expect(grant).toHaveText('ローカルのファイルの読み込みを許可');
    await expect(page.getByRole('button', { name: '元の PDF を開く' })).toBeVisible();
    await expect(page.getByRole('button', { name: '拡張の詳細を開く' })).toBeHidden();
    await expect(page.getByTestId('viewer-title')).toBeHidden();
    await expect(page.getByTestId('viewer-progress-area')).toBeHidden();
    // 許可する前は取得しないので、権限はまだない。
    expect(await page.evaluate(() => chrome.permissions.contains({ origins: ['file:///*'] }))).toBe(false);

    await grant.click();
    await waitForConversion(page);

    await expect(page.getByTestId('viewer-paragraph').filter({ hasText: 'quick brown fox' })).toHaveCount(1);
    await expect(grant).toBeHidden();
    await expect(page.getByRole('button', { name: '元の PDF', exact: true })).toBeVisible();
    expect(await page.evaluate(() => chrome.permissions.contains({ origins: ['file:///*'] }))).toBe(true);
  });

  test('一度許可したあとに開き直すと、ボタンを押さずに変換する', async ({ page, extensionId }) => {
    const src = pathToFileURL(join(fixturePdfDir, 'basic.pdf')).href;
    const url = `chrome-extension://${extensionId}/viewer.html?src=${encodeURIComponent(src)}`;
    await page.goto(url);
    await page.getByTestId('viewer-error-grant-file').click();
    await waitForConversion(page);

    await page.goto(url);
    await waitForConversion(page);
    await expect(page.getByTestId('viewer-paragraph').filter({ hasText: 'quick brown fox' })).toHaveCount(1);
    await expect(page.getByTestId('viewer-error-grant-file')).toBeHidden();
  });
});
