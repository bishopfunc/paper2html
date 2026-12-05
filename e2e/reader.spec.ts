// viewer の「Web ページとして開く」で、変換した論文を GitHub Pages の reader に渡して表示する（ADR-0008、設計書 6 章「viewer と reader」、
// 9 章「Web ページとして開く」「reader」、13 章の reader の行、docs/dev/e2e.md「reader」）。
// reader の URL は e2e/fixtures.ts が dist-site/reader/ のファイルで応答する（npm run build:site で作る）。

import { existsSync } from 'node:fs';
import { join } from 'node:path';
import type { BrowserContext, Page } from '@playwright/test';
import { KEY_TTL_MS, READER_URL } from '../extension/src/shared/reader-messages.ts';
import { expect, test } from './fixtures.ts';
import { expectReadableLayout, expectReadableText, waitForConversion } from './layout-checks.ts';

/** reader が中身を受け取れないときの文言（設計書 13 章「reader が中身を受け取れない」）。 */
const UNAVAILABLE = '論文を受け取れませんでした。変換したタブで『Web ページとして開く』をもう一度押してください。';
/** reader から拡張に届かないときの文言（設計書 13 章「reader から拡張に届かない」）。 */
const NO_EXTENSION =
  'pdf2html の拡張に接続できませんでした。pdf2html を入れた Chrome で、変換したタブの『Web ページとして開く』を押してください。';
/** ボタンの文言（設計書 9 章「Web ページとして開く」）。 */
const BUTTON = 'Web ページとして開く';

test.beforeAll(() => {
  if (!existsSync(join(import.meta.dirname, '..', 'dist-site', 'reader', 'index.html'))) {
    throw new Error('dist-site/reader/ がありません。npm run e2e（npm run build:site を含む）で流してください。');
  }
});

/**
 * viewer の chrome.tabs.create を包み、タブを開かずに、開こうとした URL（フラグメントの鍵を含む）と開く場所の指定を記録する。
 * reader はフラグメントを読んだらすぐ消すので、開いた後のタブの URL からは鍵を読めないため。
 * reader のタブは openRecordedUrl でテストの側から開く。鍵を使わずに残せば、期限切れや viewer を閉じた後も確かめられる。
 * viewer は変換を終えるとすぐに reader を自動で開く（ADR-0009）ので、viewer を開く前に初期化のスクリプトとして入れる。
 * viewer のコードにテスト用の分岐を入れず（docs/dev/e2e.md「しくみ」）、テストの側で包む。
 */
async function recordOpenedUrl(viewer: Page): Promise<void> {
  await viewer.addInitScript(() => {
    // 初期化のスクリプトは、viewer 以外の文書（reader の枠など）でも動くので、拡張のページだけで包む。
    if (location.protocol !== 'chrome-extension:') return;
    Reflect.set(chrome.tabs, 'create', (props: chrome.tabs.CreateProperties) => {
      const opened: unknown = Reflect.get(globalThis, 'pdf2htmlOpened');
      Reflect.set(globalThis, 'pdf2htmlOpened', [...(Array.isArray(opened) ? opened : []), props]);
      return Promise.resolve({});
    });
  });
}

/** viewer が開いた reader の URL の数。 */
function openedCount(viewer: Page): Promise<number> {
  return viewer.evaluate(() => {
    const opened: unknown = Reflect.get(globalThis, 'pdf2htmlOpened');
    return Array.isArray(opened) ? opened.length : 0;
  });
}

/** viewer が最後に開いた reader の URL と、開く場所の指定。 */
async function lastOpened(viewer: Page): Promise<chrome.tabs.CreateProperties> {
  const props: unknown = await viewer.evaluate(() => {
    const opened: unknown = Reflect.get(globalThis, 'pdf2htmlOpened');
    return Array.isArray(opened) ? opened.at(-1) : undefined;
  });
  if (typeof props !== 'object' || props === null) throw new Error('viewer が reader の URL を開いていない');
  return props as chrome.tabs.CreateProperties;
}

async function openedUrl(viewer: Page): Promise<string> {
  const { url } = await lastOpened(viewer);
  if (typeof url !== 'string') throw new Error('viewer が reader の URL を開いていない');
  return url;
}

/**
 * viewer が最後に開こうとした reader の URL を、テストの側で新しいタブに開く。
 * 拡張が chrome.tabs.create で開いたタブは、Playwright の route が付く前に読み込みを始めることがあり、
 * そのときは reader の要求が dist-site/ に応答されず外に出て失敗する（Playwright 1.65.2、2026-12-05 の実測。33 回中 0 回、負荷の高い全体の実行で 2 回）。
 * 開く場所の指定は lastOpened で確かめる。
 */
async function openRecordedUrl(context: BrowserContext, viewer: Page): Promise<Page> {
  const reader = await context.newPage();
  await reader.goto(await openedUrl(viewer));
  return reader;
}

/** PDF を viewer で変換し、変換を終えて自動で開こうとした reader の URL を開き、本文を出すまで待つ（ADR-0009）。 */
async function openReader(
  context: BrowserContext,
  viewer: Page,
  viewerUrl: (name: string) => string,
  pdfName: string,
): Promise<Page> {
  await recordOpenedUrl(viewer);
  await viewer.goto(viewerUrl(pdfName));
  await waitForConversion(viewer);
  await expect.poll(() => openedCount(viewer)).toBe(1);
  const reader = await openRecordedUrl(context, viewer);
  await expect(reader.getByTestId('reader-article').getByTestId('viewer-paragraph').first()).toBeVisible();
  expect(await openedCount(viewer)).toBe(1);
  // 開いた後は、ボタンを「Web ページとして開く」にして開き直せるようにし、ボタンの右に文言を出さない（設計書 9 章「Web ページとして開く」）。
  const button = viewer.getByTestId('viewer-open-reader');
  await expect(button).toHaveText(BUTTON);
  await expect(button).toBeEnabled();
  await expect(viewer.getByTestId('viewer-open-reader-message')).toBeHidden();
  return reader;
}

/**
 * PDF を viewer で変換し、タブを開かずに、自動で作った鍵を含む reader の URL を返す。
 * afterConversion があれば、変換の後にそれを呼んでから「Web ページとして開く」を押し、押して作った鍵の URL を返す。
 */
async function issueReaderUrl(
  viewer: Page,
  viewerUrl: (name: string) => string,
  pdfName: string,
  afterConversion?: () => Promise<void>,
): Promise<string> {
  await recordOpenedUrl(viewer);
  await viewer.goto(viewerUrl(pdfName));
  await waitForConversion(viewer);
  await expect.poll(() => openedCount(viewer)).toBe(1);
  const button = viewer.getByTestId('viewer-open-reader');
  await expect(button).toBeEnabled();
  if (afterConversion !== undefined) {
    await afterConversion();
    await button.click();
    await expect.poll(() => openedCount(viewer)).toBe(2);
    await expect(button).toHaveText(BUTTON);
  }
  return openedUrl(viewer);
}

/** 本文の図の枠ごとの、画像の表示の幅（CSS px を丸めたもの）。枠の番号（data-figure）を鍵にする。 */
function figureWidths(target: Page, articleTestId: string): Promise<Record<string, number>> {
  return target
    .getByTestId(articleTestId)
    .locator('[data-figure]')
    .evaluateAll((frames) =>
      Object.fromEntries(
        frames.flatMap((frame) => {
          const img = frame.querySelector('img');
          return img === null ? [] : [[frame.getAttribute('data-figure') ?? '', Math.round(img.getBoundingClientRect().width)]];
        }),
      ),
    );
}

test.describe('reader（Web ページとして開く）', () => {
  test('basic.pdf を開くと、reader が題名、著者、本文、数式を viewer と同じに出し、lang を入れ、フラグメントを消す', async ({
    context,
    page,
    viewerUrl,
  }) => {
    const reader = await openReader(context, page, viewerUrl, 'basic.pdf');

    expect(new URL(await openedUrl(page)).href.startsWith(`${READER_URL}#ext=`)).toBe(true);
    // 鍵を含むフラグメントは、読んだらすぐに消す（設計書 6 章「viewer と reader」の 4）。
    expect(reader.url()).toBe(READER_URL);
    const title = (await page.getByTestId('viewer-title').textContent()) ?? '';
    expect(title).not.toBe('');
    await expect(reader.getByTestId('reader-title')).toHaveText(title);
    await expect(reader.getByTestId('reader-doc-title')).toHaveText(title);
    await expect(reader).toHaveTitle(title);
    await expect(reader.getByTestId('reader-authors')).toHaveText((await page.getByTestId('viewer-authors').textContent()) ?? '');
    await expect(reader.getByTestId('reader-article').getByTestId('viewer-paragraph').filter({ hasText: 'quick brown fox' })).toHaveCount(1);
    await expect(reader.locator('html')).toHaveAttribute('lang', 'en');
    await expect(reader.getByTestId('reader-status')).toBeHidden();
    await expect(reader.getByTestId('reader-error')).toBeHidden();
    // 数式は TeX を受け取り、reader が同梱の KaTeX で描く。「TeX をコピー」のボタンは置かない（設計書 9 章「reader」）。
    expect(await reader.locator('[data-testid="reader-article"] .katex').count()).toBeGreaterThan(0);
    await expect(reader.locator('[data-testid="reader-article"] .katex-error')).toHaveCount(0);
    await expect(reader.getByRole('button', { name: 'TeX をコピー' })).toHaveCount(0);
  });

  test('paper.pdf を開くと、数式を KaTeX で描き、図を blob: の画像で出し、目次のリンクが本文の節を指す', async ({
    context,
    page,
    viewerUrl,
  }) => {
    test.setTimeout(60_000);
    const reader = await openReader(context, page, viewerUrl, 'paper.pdf');
    const article = reader.getByTestId('reader-article');

    await expect(article).toContainText('Cheap sensors are everywhere');
    expect(await article.locator('.katex').count()).toBeGreaterThan(0);
    await expect(article.locator('.katex-error')).toHaveCount(0);

    // 図は viewer が描いた画像を受け取り、reader が作った blob: の URL で出す。
    const images = article.locator('img[data-reader-image]');
    expect(await images.count()).toBeGreaterThan(0);
    await expect
      .poll(() =>
        images.evaluateAll((imgs) =>
          imgs.map((img) =>
            img instanceof HTMLImageElement && img.complete && img.naturalWidth > 0 && img.naturalHeight > 0
              ? img.src.slice(0, 5)
              : 'not loaded',
          ),
        ),
      )
      .toEqual(Array.from({ length: await images.count() }, () => 'blob:'));
    await expect(article.locator('[data-figure] img[data-reader-image]').first()).toBeVisible();

    // 図の表示の幅は viewer と同じにする。画素数からは逆算しない（設計書 6 章「reader での検査」の後の段落）。
    const viewerWidths = await figureWidths(page, 'viewer-article');
    const readerWidths = await figureWidths(reader, 'reader-article');
    expect(Object.keys(readerWidths).length).toBeGreaterThan(0);
    expect(readerWidths).toEqual(viewerWidths);

    // 目次は viewer と同じ項目を並べ、どのリンクも本文にある節を指す。
    const viewerToc = await page.locator('[data-testid="viewer-toc"] .toc-link').allTextContents();
    const links = reader.locator('[data-testid="reader-toc"] .toc-link');
    expect(viewerToc.length).toBeGreaterThan(0);
    expect(await links.allTextContents()).toEqual(viewerToc);
    for (const href of await links.evaluateAll((as) => as.map((a) => a.getAttribute('href') ?? ''))) {
      expect(href).toMatch(/^#sec-/);
      await expect(article.locator(`[id="${href.slice(1)}"]`)).toHaveCount(1);
    }

    await expectReadableLayout(reader, 'reader');
    await expectReadableText(reader, 'reader');
  });

  test('reader は viewer のタブのすぐ右に開き、前面のタブにし、1 回の変換で 1 回だけ自動で開く', async ({ context, page, viewerUrl }) => {
    const reader = await openReader(context, page, viewerUrl, 'basic.pdf');
    const viewerTab = await page.evaluate(() => chrome.tabs.getCurrent());
    const props = await lastOpened(page);
    expect(props.index).toBe((viewerTab?.index ?? -1) + 1);
    expect(props.openerTabId).toBe(viewerTab?.id);
    expect(props.active).toBeUndefined();
    await expect(reader.getByTestId('reader-article')).not.toBeEmpty();
    // 自動で開くのは 1 回だけで、しばらく待っても 2 つ目のタブを開かない。
    await page.waitForTimeout(500);
    expect(await openedCount(page)).toBe(1);
  });

  test('reader を再読み込みして受け取れなくなっても、viewer の「Web ページとして開く」で新しい鍵の reader を開き直せる', async ({
    context,
    page,
    viewerUrl,
  }) => {
    const first = await openReader(context, page, viewerUrl, 'basic.pdf');
    const firstUrl = await openedUrl(page);
    await first.reload();
    await expect(first.getByTestId('reader-error')).toHaveText(UNAVAILABLE);

    await page.getByTestId('viewer-open-reader').click();
    await expect.poll(() => openedCount(page)).toBe(2);
    const second = await openRecordedUrl(context, page);
    await expect(second.getByTestId('reader-article').getByTestId('viewer-paragraph').first()).toBeVisible();
    expect(await openedUrl(page)).not.toBe(firstUrl);
  });

  test('使い終えた鍵の URL を開き直すか、reader を再読み込みすると、受け取れない旨を出し、本文を出さない', async ({
    context,
    page,
    viewerUrl,
  }) => {
    const reader = await openReader(context, page, viewerUrl, 'basic.pdf');
    const url = await openedUrl(page);

    // 同じ鍵の URL を別のタブで開く。鍵は 1 回だけ使える（設計書 6 章「viewer と reader」）。
    const again = await context.newPage();
    await again.goto(url);
    await expect(again.getByTestId('reader-error')).toHaveText(UNAVAILABLE);
    await expect(again.getByTestId('reader-error')).toHaveAttribute('lang', 'ja');
    await expect(again.getByTestId('reader-status')).toBeHidden();
    await expect(again.getByTestId('reader-article')).toBeEmpty();
    expect(again.url()).toBe(READER_URL);

    // 再読み込みすると、フラグメントは消えているので、メッセージを送らずに同じ文言を出す（設計書 13 章）。
    await reader.reload();
    await expect(reader.getByTestId('reader-error')).toHaveText(UNAVAILABLE);
    await expect(reader.getByTestId('reader-article')).toBeEmpty();
  });

  test('viewer の作っていない鍵で reader を開くと、受け取れない旨を出し、本文を出さない', async ({
    context,
    page,
    viewerUrl,
    extensionId,
  }) => {
    // viewer は開いたまま、鍵を作っておく（作った鍵と違う鍵で求めても、中身を返さないことを確かめる）。
    await openReader(context, page, viewerUrl, 'basic.pdf');

    const forged = await context.newPage();
    await forged.goto(`${READER_URL}#ext=${extensionId}&key=${'0123456789abcdef'.repeat(2)}`);
    await expect(forged.getByTestId('reader-error')).toHaveText(UNAVAILABLE);
    await expect(forged.getByTestId('reader-article')).toBeEmpty();
    await expect(forged.getByTestId('reader-toc')).toBeHidden();
  });

  test('鍵の期限（60 秒）を過ぎてから reader を開くと、受け取れない旨を出し、本文を出さない', async ({ context, page, viewerUrl }) => {
    // 変換を終えてから、鍵を作る前に viewer の時計だけを差し替える。
    // 変換の前に差し替えると、変換が終わらなかった（Playwright 1.65.2、2026-12-04 の実測）。
    const url = await issueReaderUrl(page, viewerUrl, 'basic.pdf', () => page.clock.install());
    await page.clock.fastForward(KEY_TTL_MS + 1_000);

    const reader = await context.newPage();
    await reader.goto(url);
    await expect(reader.getByTestId('reader-error')).toHaveText(UNAVAILABLE);
    await expect(reader.getByTestId('reader-article')).toBeEmpty();
  });

  test('鍵を作った viewer のタブを閉じてから reader を開くと、拡張に接続できない旨ではなく、受け取れない旨を出す', async ({
    context,
    page,
    viewerUrl,
  }) => {
    const url = await issueReaderUrl(page, viewerUrl, 'basic.pdf');
    await page.close();

    const reader = await context.newPage();
    await reader.goto(url);
    // 受け手がないときの chrome.runtime.lastError は拡張がないときと同じ文言だが、13 章の「受け取れない」にする。
    await expect(reader.getByTestId('reader-error')).toHaveText(UNAVAILABLE);
    await expect(reader.getByTestId('reader-article')).toBeEmpty();
  });

  test('reader をほかのページの枠に入れると、中身を求めずに受け取れない旨を出し、鍵は使われずに残る', async ({
    context,
    page,
    viewerUrl,
  }) => {
    const url = await issueReaderUrl(page, viewerUrl, 'basic.pdf');

    // 同じオリジンの別のリポジトリのページが、まだ使っていない鍵の reader を枠に入れる（設計書 12 章「reader の公開」）。
    const parentUrl = 'https://bishopfunc.github.io/another-repo/';
    const parent = await context.newPage();
    await parent.route(parentUrl, (route) =>
      route.fulfill({
        status: 200,
        contentType: 'text/html; charset=utf-8',
        body: `<!doctype html><title>parent</title><iframe src="${url}"></iframe>`,
      }),
    );
    await parent.goto(parentUrl);
    const frame = parent.frameLocator('iframe');
    await expect(frame.getByTestId('reader-error')).toHaveText(UNAVAILABLE);
    await expect(frame.getByTestId('reader-article')).toBeEmpty();

    // 枠の中では求めていないので、同じ鍵でいちばん上のタブに開けば本文を受け取れる。
    const reader = await context.newPage();
    await reader.goto(url);
    await expect(reader.getByTestId('reader-article').getByTestId('viewer-paragraph').first()).toBeVisible();
  });

  test('フラグメントの拡張の ID が入っていない拡張のものなら、受け取れない旨を出す', async ({ context }) => {
    // 拡張の ID が違うときと viewer のタブがないときを、Chromium の文言では区別できない（設計書 13 章）。
    const other = await context.newPage();
    await other.goto(`${READER_URL}#ext=${'a'.repeat(32)}&key=${'0123456789abcdef'.repeat(2)}`);
    await expect(other.getByTestId('reader-error')).toHaveText(UNAVAILABLE);
    await expect(other.getByTestId('reader-article')).toBeEmpty();
  });

  test('ページに chrome.runtime.sendMessage がなければ、拡張に接続できない旨を出す', async ({ context, extensionId }) => {
    // pdf2html を入れていない Chrome では、Web のページに chrome.runtime がない。同じ状態をページの側で作る。
    const other = await context.newPage();
    await other.addInitScript(() => {
      Object.defineProperty(globalThis, 'chrome', { value: {}, configurable: true, writable: true });
    });
    await other.goto(`${READER_URL}#ext=${extensionId}&key=${'0123456789abcdef'.repeat(2)}`);
    await expect(other.getByTestId('reader-error')).toHaveText(NO_EXTENSION);
    await expect(other.getByTestId('reader-article')).toBeEmpty();
  });
});
