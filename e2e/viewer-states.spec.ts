// viewer の表示の状態とエラーの状態、上部のバーの操作（設計書 9 章、6 章「操作」、7 章「ワンクリック変換」の 9、13 章）。
// 図、画像にする数式、目次の組み立ては、コアの仮の実装では出ないので、作り物の ConvertOutput の単体テスト
// （extension/test/document-view.test.ts、regions.test.ts）で確かめる。

import { expect, test } from './fixtures.ts';

test.describe('viewer の状態', () => {
  test('取得したものが PDF でなければ、PDF でないことの文言と「元の PDF を開く」を出し、上部のバーを出さない', async ({
    page,
    extensionId,
    pdfOrigin,
  }) => {
    // HTTP のエラーは Chrome がコンソールにエラーを出し、共通の後処理で落ちるので、PDF でない応答で確かめる。
    // HTTP のエラーの文言は extension/test/viewer-errors.test.ts で確かめる。
    const src = `${pdfOrigin}/not-a-pdf.pdf`;
    await page.route(src, (route) =>
      route.fulfill({
        status: 200,
        contentType: 'text/html',
        headers: { 'Access-Control-Allow-Origin': '*' },
        body: '<!doctype html><title>not a pdf</title>',
      }),
    );
    await page.goto(`chrome-extension://${extensionId}/viewer.html?src=${encodeURIComponent(src)}`);

    const error = page.getByTestId('viewer-error');
    await expect(error).toContainText(
      'このタブの内容は PDF ではありません。PDF を開いたタブでアイコンを押してください。',
    );
    await expect(page.getByRole('button', { name: '元の PDF を開く' })).toBeVisible();
    await expect(page.getByRole('button', { name: '元の PDF', exact: true })).toBeHidden();
    await expect(page.getByTestId('viewer-title')).toBeHidden();
    await expect(page.getByTestId('viewer-status')).toBeHidden();
  });

  test('変換を終えたら進捗バーと状態の文言を隠し、PDF でないものを取得したときも隠す', async ({
    page,
    viewerUrl,
    extensionId,
    pdfOrigin,
  }) => {
    await page.goto(viewerUrl('basic.pdf'));
    await expect(page.getByTestId('viewer-paragraph').first()).toBeVisible();
    await expect(page.getByTestId('viewer-progress-area')).toBeHidden();
    await expect(page.getByTestId('viewer-error')).toBeHidden();

    const src = `${pdfOrigin}/not-a-pdf.pdf`;
    await page.route(src, (route) =>
      route.fulfill({
        status: 200,
        contentType: 'text/html',
        headers: { 'Access-Control-Allow-Origin': '*' },
        body: '<!doctype html><title>not a pdf</title>',
      }),
    );
    await page.goto(`chrome-extension://${extensionId}/viewer.html?src=${encodeURIComponent(src)}`);
    await expect(page.getByTestId('viewer-error')).toBeVisible();
    await expect(page.getByTestId('viewer-progress-area')).toBeHidden();
  });

  test('「元の PDF」を押すと、viewer を開いた元の URL を新しいタブで開く', async ({ page, viewerUrl, pdfOrigin }) => {
    // 拡張が開いたタブは、負荷が高いと Playwright が URL を読めるまでに時間がかかり、落ちることがあった（2026-12-05）。
    // そのため chrome.tabs.create を包んで、開こうとした URL を記録して確かめる（e2e/fixtures.ts の recordReaderTabs が reader の URL を記録するのと同じしくみを、すべての URL に広げる）。
    await page.addInitScript(() => {
      if (location.protocol !== 'chrome-extension:') return;
      Reflect.set(chrome.tabs, 'create', (props: chrome.tabs.CreateProperties) => {
        const opened: unknown = Reflect.get(globalThis, 'pdf2htmlOpened');
        Reflect.set(globalThis, 'pdf2htmlOpened', [...(Array.isArray(opened) ? opened : []), props.url]);
        return Promise.resolve({});
      });
    });
    await page.goto(viewerUrl('basic.pdf'));
    await expect(page.getByTestId('viewer-paragraph').first()).toBeVisible();

    await page.getByRole('button', { name: '元の PDF', exact: true }).click();
    // 変換を終えると reader の URL も開こうとする（ADR-0009）ので、記録した URL のうち元の PDF のものを待つ。
    await expect
      .poll(() => page.evaluate(() => Reflect.get(globalThis, 'pdf2htmlOpened') as unknown))
      .toContain(`${pdfOrigin}/basic.pdf`);
  });

  test('取得にかかった時間を pdf2html:fetch として、取得のあとの時間と分けて記録する', async ({ page, viewerUrl }) => {
    await page.goto(viewerUrl('basic.pdf'));

    await expect
      .poll(() => page.evaluate(() => performance.getEntriesByType('measure').map((m) => m.name)))
      .toEqual(expect.arrayContaining(['pdf2html:fetch', 'pdf2html:after-fetch']));
  });

  test('狭い画面（375 px）でも横にはみ出さずに本文を表示する', async ({ page, viewerUrl }, testInfo) => {
    await page.setViewportSize({ width: 375, height: 800 });
    await page.goto(viewerUrl('basic.pdf'));
    await expect(page.getByTestId('viewer-paragraph').first()).toBeVisible();

    const overflow = await page.evaluate(() => document.documentElement.scrollWidth - window.innerWidth);
    expect(overflow).toBeLessThanOrEqual(0);
    // 見た目の記録として残す（画像の比較はしない。docs/dev/e2e.md「見た目を確かめるとき」）。
    await testInfo.attach('viewer-375', { body: await page.screenshot({ fullPage: true }), contentType: 'image/png' });
  });
});
