// viewer が変換した論文を GitHub Pages の reader に渡して表示し、表示し終えたら viewer のタブを閉じる
// （ADR-0008、ADR-0009、ADR-0010、設計書 6 章「viewer と reader」、9 章「Web ページとして開く」「reader」、13 章の reader の行、
// docs/dev/e2e.md「reader」）。
// reader の URL は e2e/fixtures.ts が dist-site/reader/ のファイルで応答する（npm run build:site で作る）。
// viewer が reader を開く chrome.tabs.create は e2e/fixtures.ts が記録するだけにするので、このファイルのテストが記録した URL を開く。

import { existsSync } from 'node:fs';
import { join } from 'node:path';
import type { BrowserContext, Page } from '@playwright/test';
import { KEY_TTL_MS, READER_URL, type ReaderToViewerMessage } from '../extension/src/shared/reader-messages.ts';
import { expect, readerTabRequests, test } from './fixtures.ts';
import { expectReadableLayout, expectReadableText, waitForConversion } from './layout-checks.ts';
import { expectGeneratedLabelsVisible, expectReferenceCard, expectReferenceCardOnTopAndFromLabel } from './reference-card-checks.ts';
import { expectFootnotes } from './footnote-checks.ts';

/** reader が中身を受け取れないときの文言（設計書 13 章「reader が中身を受け取れない」）。 */
const UNAVAILABLE = '論文を受け取れませんでした。PDF のタブで pdf2html のアイコンをもう一度押してください。';
/** reader から拡張に届かないときの文言（設計書 13 章「reader から拡張に届かない」）。 */
const NO_EXTENSION =
  'pdf2html の拡張に接続できませんでした。pdf2html を入れた Chrome で PDF を開き、pdf2html のアイコンを押してください。';
/** ボタンの文言（設計書 9 章「Web ページとして開く」）。 */
const BUTTON = 'Web ページとして開く';
/** 閉じないことを確かめるときに待つ時間（ミリ秒）。閉じるときは、reader の表示の直後に閉じる。 */
const STAY_OPEN_MS = 1_000;

test.beforeAll(() => {
  if (!existsSync(join(import.meta.dirname, '..', 'dist-site', 'reader', 'index.html'))) {
    throw new Error('dist-site/reader/ がありません。npm run e2e（npm run build:site を含む）で流してください。');
  }
});

/** viewer が開こうとした reader のタブの数。 */
async function openedCount(viewer: Page): Promise<number> {
  return (await readerTabRequests(viewer)).length;
}

/** viewer が最後に開こうとした reader のタブの指定（URL と開く場所）。 */
async function lastOpened(viewer: Page): Promise<chrome.tabs.CreateProperties> {
  const props = (await readerTabRequests(viewer)).at(-1);
  if (props === undefined) throw new Error('viewer が reader の URL を開いていない');
  return props;
}

async function openedUrl(viewer: Page): Promise<string> {
  const { url } = await lastOpened(viewer);
  if (typeof url !== 'string') throw new Error('viewer が reader の URL を開いていない');
  return url;
}

/** 拡張の ID とテストの鍵の、reader の URL。 */
function readerUrlFor(ext: string, key: string): string {
  return `${READER_URL}#ext=${ext}&key=${key}`;
}

/**
 * PDF を viewer で変換し、変換を終えて自動で開こうとした reader の URL を返す（ADR-0009）。
 * reader のタブは開かないので、viewer は閉じずに残る。
 */
async function convert(viewer: Page, viewerUrl: (name: string) => string, pdfName: string): Promise<string> {
  await viewer.goto(viewerUrl(pdfName));
  await waitForConversion(viewer);
  await expect.poll(() => openedCount(viewer)).toBe(1);
  await expect(viewer.getByTestId('viewer-open-reader')).toBeEnabled();
  return openedUrl(viewer);
}

/** reader の本文が出るまで待つ。 */
async function expectShown(reader: Page): Promise<void> {
  await expect(reader.getByTestId('reader-article').getByTestId('viewer-paragraph').first()).toBeVisible();
}

/** viewer のタブが閉じるまで待つ（ADR-0010）。 */
async function expectClosed(viewer: Page): Promise<void> {
  await expect.poll(() => viewer.isClosed()).toBe(true);
}

/** しばらく待っても viewer のタブが閉じないことを確かめる。 */
async function expectStaysOpen(viewer: Page): Promise<void> {
  await viewer.waitForTimeout(STAY_OPEN_MS);
  expect(viewer.isClosed()).toBe(false);
}

/**
 * url の reader をテストの側で新しいタブに開く。
 * 拡張が chrome.tabs.create で開いたタブは、Playwright の route が付く前に読み込みを始めることがあるため（docs/dev/e2e.md「reader」）。
 */
async function openReaderAt(context: BrowserContext, url: string): Promise<Page> {
  const reader = await context.newPage();
  await reader.goto(url);
  return reader;
}

/** viewer が最後に開こうとした reader を開き、本文が出て viewer のタブが閉じるまで待つ。 */
async function openAndShow(context: BrowserContext, viewer: Page): Promise<Page> {
  const reader = await openReaderAt(context, await openedUrl(viewer));
  await expectShown(reader);
  await expectClosed(viewer);
  return reader;
}

/**
 * reader のパスの下に、reader の代わりに viewer へメッセージを送るだけのページを開く。
 * 本物の reader は表示し終えると必ず documentShown を送るので、getDocument だけを送る場合や、
 * 作っていない鍵の documentShown を送る場合は、このページから送る。
 * パスが reader の下なので、manifest の externally_connectable で chrome.runtime.sendMessage が使え、viewer の送り手の検査も通る。
 * page.route は context.route より先に当たるので、このページだけを dist-site/ の外の中身で応答する。
 */
async function openProbe(context: BrowserContext): Promise<Page> {
  const url = `${READER_URL}probe.html`;
  const probe = await context.newPage();
  await probe.route(url, (route) =>
    route.fulfill({ status: 200, contentType: 'text/html; charset=utf-8', body: '<!doctype html><title>probe</title>' }),
  );
  await probe.goto(url);
  return probe;
}

/** probe のページから viewer にメッセージを送り、応答の type を返す（応答がなければ null）。 */
function sendFromProbe(probe: Page, ext: string, message: ReaderToViewerMessage): Promise<string | null> {
  return probe.evaluate(
    ([extId, msg]) =>
      new Promise<string | null>((resolve) => {
        chrome.runtime.sendMessage(extId, msg, (response: unknown) => {
          // 応答しない受け手のときの lastError を読み捨て、「Unchecked runtime.lastError」を出さない。
          void chrome.runtime.lastError;
          const type: unknown = typeof response === 'object' && response !== null ? Reflect.get(response, 'type') : null;
          resolve(typeof type === 'string' ? type : null);
        });
      }),
    [ext, message] as const,
  );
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
    const url = await convert(page, viewerUrl, 'basic.pdf');
    expect(url.startsWith(`${READER_URL}#ext=`)).toBe(true);
    // viewer は reader が表示し終えると閉じるので、比べる値は先に読む。
    const title = (await page.getByTestId('viewer-title').textContent()) ?? '';
    const authors = (await page.getByTestId('viewer-authors').textContent()) ?? '';
    expect(title).not.toBe('');
    const reader = await openAndShow(context, page);

    // 鍵を含むフラグメントは、読んだらすぐに消す（設計書 6 章「viewer と reader」の 4）。
    expect(reader.url()).toBe(READER_URL);
    await expect(reader.getByTestId('reader-title')).toHaveText(title);
    await expect(reader.getByTestId('reader-doc-title')).toHaveText(title);
    await expect(reader).toHaveTitle(title);
    await expect(reader.getByTestId('reader-authors')).toHaveText(authors);
    await expect(reader.getByTestId('reader-article').getByTestId('viewer-paragraph').filter({ hasText: 'quick brown fox' })).toHaveCount(1);
    await expect(reader.locator('html')).toHaveAttribute('lang', 'en');
    await expect(reader.getByTestId('reader-status')).toBeHidden();
    await expect(reader.getByTestId('reader-error')).toBeHidden();
    // 数式は TeX を受け取り、reader が同梱の KaTeX で描く。
    expect(await reader.locator('[data-testid="reader-article"] .katex').count()).toBeGreaterThan(0);
    await expect(reader.locator('[data-testid="reader-article"] .katex-error')).toHaveCount(0);
  });

  test('reader が表示し終えると viewer のタブが閉じ、viewer は reader を開いたほかにタブを残さない', async ({
    context,
    page,
    viewerUrl,
  }) => {
    await convert(page, viewerUrl, 'basic.pdf');
    const reader = await openAndShow(context, page);
    expect(context.pages()).toContain(reader);
    expect(context.pages()).not.toContain(page);
    expect(context.pages().filter((p) => p.url().startsWith('chrome-extension://'))).toEqual([]);
  });

  test('paper.pdf を開くと、数式を KaTeX で描き、図を blob: の画像で出し、目次のリンクが本文の節を指す', async ({
    context,
    page,
    viewerUrl,
  }) => {
    test.setTimeout(60_000);
    await convert(page, viewerUrl, 'paper.pdf');
    // viewer は reader が表示し終えると閉じるので、比べる値は先に読む。
    // reader を開くのは図をすべて描き終えた後なので、viewer の図の幅はこの時点で決まっている。
    const viewerWidths = await figureWidths(page, 'viewer-article');
    const viewerToc = await page.locator('[data-testid="viewer-toc"] .toc-link').allTextContents();
    const fontSizes = (p: Page, prefix: 'viewer' | 'reader'): Promise<string[]> =>
      p.evaluate((pre) => {
        const article = document.querySelector(`[data-testid="${pre}-article"]`);
        if (article === null) throw new Error('本文がない');
        return ['p', 'figcaption', 'td'].map((sel) => getComputedStyle(article.querySelector(sel) ?? article).fontSize);
      }, prefix);
    const viewerFontSizes = await fontSizes(page, 'viewer');
    const reader = await openAndShow(context, page);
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
    const readerWidths = await figureWidths(reader, 'reader-article');
    expect(Object.keys(readerWidths).length).toBeGreaterThan(0);
    expect(readerWidths).toEqual(viewerWidths);

    // 本文、キャプション、表の字は、viewer が決めた大きさ（ReaderDocument の sizes）にする（設計書 9 章「字と図の大きさ」）。
    expect(await fontSizes(reader, 'reader')).toEqual(viewerFontSizes);

    // 目次は viewer と同じ項目を並べ、どのリンクも本文にある節を指す。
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

  test('reader でも、本文の引用で参考文献のカードが出て、「Google Scholar で検索」で検索のページを開き、「項目へ移動」で項目へ移る', async ({ context, page, viewerUrl }) => {
    test.setTimeout(60_000);
    await convert(page, viewerUrl, 'paper.pdf');
    const reader = await openAndShow(context, page);

    await expectReferenceCard(reader, 'reader');
  });

  test('reader でも、参考文献のカードは本文に重ねた要素より前に出て、一覧の項目の番号のリンクに載せても開き、「引用をコピー」で項目の文をコピーし、「本文の引用へ移動」で本文の引用へ移る', async ({
    context,
    page,
    viewerUrl,
  }) => {
    test.setTimeout(60_000);
    await convert(page, viewerUrl, 'paper.pdf');
    const reader = await openAndShow(context, page);

    await expectReferenceCardOnTopAndFromLabel(reader, 'reader');
  });

  test('reader でも、番号の刷られていない参考文献の一覧では、作ったラベルが項目の先頭にいつも見え、載せると参考文献のカードが開く', async ({
    context,
    page,
    viewerUrl,
  }) => {
    test.setTimeout(60_000);
    await convert(page, viewerUrl, 'refs-authoryear.pdf');
    const reader = await openAndShow(context, page);

    await expectGeneratedLabelsVisible(reader, 'reader');
  });

  test('reader でも、題名の脚注は著者の欄のすぐ下に出て著者名の右肩の記号から飛べ、本文の右肩の番号から脚注のカードが出る', async ({
    context,
    page,
    viewerUrl,
  }) => {
    test.setTimeout(60_000);
    await convert(page, viewerUrl, 'footnotes.pdf');
    const reader = await openAndShow(context, page);

    await expectFootnotes(reader, 'reader');
  });

  test('large.pdf では、描画の補助の Worker と 2 つで図と画像にする数式をすべて描き、reader に同じ数の画像を渡す（ADR-0011）', async ({
    context,
    page,
    viewerUrl,
  }) => {
    test.setTimeout(90_000);
    let workers = 0;
    page.on('worker', () => {
      workers += 1;
    });
    await convert(page, viewerUrl, 'large.pdf');
    // 補助を起動するかは機種で決まる（extension/src/viewer/worker-client.ts の canStartRenderHelper）。
    // ページごとの抽出に使う Worker も、ページの数が分かる前に起動する（maxExtractWorkers。large.pdf はしきい値より短いので、
    // 抽出だけの Worker は load を送らずに止める）。
    const expected = await page.evaluate(() => {
      const memory = (navigator as Navigator & { deviceMemory?: number }).deviceMemory;
      const cores = navigator.hardwareConcurrency;
      const helper = (memory === undefined || memory > 4) && cores >= 3;
      const extract = Math.max(1, Math.min(3, cores - 1, memory !== undefined && memory <= 4 ? 2 : 3));
      return { helper, all: Math.max(helper ? 2 : 1, extract) };
    });
    expect(workers).toBe(expected.all);
    const viewerArticle = page.getByTestId('viewer-article');
    await expect(viewerArticle.locator('.is-failed')).toHaveCount(0);
    await expect(viewerArticle.locator('[aria-busy="true"]')).toHaveCount(0);
    // 描く対象は、図（画像にする表を含む）の枠と、KaTeX で描けずに画像にした数式の枠（render-math.ts の math-frame）。
    const targets = await viewerArticle.locator('[data-figure], [data-math].math-frame').count();
    const viewerImages = await viewerArticle.locator('[data-figure] img, [data-math].math-frame img').count();
    expect(targets).toBeGreaterThan(1);
    expect(viewerImages).toBe(targets);

    const reader = await openAndShow(context, page);
    const images = reader.getByTestId('reader-article').locator('img[data-reader-image]');
    await expect(images).toHaveCount(viewerImages);
    await expect(reader.getByTestId('reader-article').locator('.region-failed')).toHaveCount(0);
  });

  test('reader の別行数式の「TeX をコピー」を押すと、その数式の TeX がクリップボードに入り、「コピーしました」と出る', async ({
    context,
    page,
    viewerUrl,
  }) => {
    test.setTimeout(60_000);
    // origin を付けずにコンテキストの全体に与える（e2e/paper.spec.ts の viewer の同じテストと同じ）。
    await context.grantPermissions(['clipboard-read', 'clipboard-write']);
    await convert(page, viewerUrl, 'paper.pdf');
    const reader = await openAndShow(context, page);

    const first = reader.locator('#eq-1');
    // KaTeX の MathML の出力は、描いた TeX を annotation に持つ。描いた TeX とコピーした TeX が同じであることを確かめる。
    const annotation = first.locator('annotation[encoding="application/x-tex"]');
    await expect(annotation).toHaveCount(1);
    const tex = await annotation.textContent();
    expect(tex ?? '').not.toBe('');
    await first.getByRole('button', { name: 'TeX をコピー' }).click();

    await expect(first.getByRole('button', { name: 'コピーしました' })).toBeVisible();
    expect(await reader.evaluate(() => navigator.clipboard.readText())).toBe(tex);
  });

  test('reader は viewer のタブのすぐ右に開き、前面のタブにし、1 回の変換で 1 回だけ自動で開く', async ({ page, viewerUrl }) => {
    await convert(page, viewerUrl, 'basic.pdf');
    const viewerTab = await page.evaluate(() => chrome.tabs.getCurrent());
    const props = await lastOpened(page);
    expect(props.index).toBe((viewerTab?.index ?? -1) + 1);
    expect(props.openerTabId).toBe(viewerTab?.id);
    expect(props.active).toBeUndefined();
    // 自動で開くのは 1 回だけで、しばらく待っても 2 つ目のタブを開かない。
    await page.waitForTimeout(500);
    expect(await openedCount(page)).toBe(1);
  });

  test('reader を再読み込みすると、受け取れない旨を出し、本文を出さない（viewer はもう閉じている）', async ({
    context,
    page,
    viewerUrl,
  }) => {
    await convert(page, viewerUrl, 'basic.pdf');
    const reader = await openAndShow(context, page);

    // フラグメントは消えているので、メッセージを送らずに文言を出す（設計書 13 章）。
    await reader.reload();
    await expect(reader.getByTestId('reader-error')).toHaveText(UNAVAILABLE);
    await expect(reader.getByTestId('reader-error')).toHaveAttribute('lang', 'ja');
    await expect(reader.getByTestId('reader-article')).toBeEmpty();
  });

  test('reader が受け取らないうちは viewer が残り、「Web ページとして開く」で開き直した reader が表示すると viewer が閉じる', async ({
    context,
    page,
    viewerUrl,
  }) => {
    const firstUrl = await convert(page, viewerUrl, 'basic.pdf');
    await expectStaysOpen(page);

    const button = page.getByTestId('viewer-open-reader');
    await button.click();
    await expect.poll(() => openedCount(page)).toBe(2);
    await expect(button).toHaveText(BUTTON);
    // ボタンの右に文言を出さない（設計書 9 章「Web ページとして開く」）。
    await expect(page.getByTestId('viewer-open-reader-message')).toBeHidden();
    const secondUrl = await openedUrl(page);
    expect(secondUrl).not.toBe(firstUrl);

    await openAndShow(context, page);
  });

  test('getDocument に応答しただけでは viewer は閉じず、使い終えた鍵の reader は受け取れず、表示し終えた知らせで閉じる', async ({
    context,
    page,
    viewerUrl,
    extensionId,
  }) => {
    const url = await convert(page, viewerUrl, 'basic.pdf');
    const key = new URLSearchParams(new URL(url).hash.slice(1)).get('key') ?? '';
    const probe = await openProbe(context);

    expect(await sendFromProbe(probe, extensionId, { type: 'getDocument', key })).toBe('document');
    await expectStaysOpen(page);

    // 同じ鍵の URL を開く。鍵は 1 回だけ使える（設計書 6 章「viewer と reader」）。表示できないので知らせも送らない。
    const again = await openReaderAt(context, url);
    await expect(again.getByTestId('reader-error')).toHaveText(UNAVAILABLE);
    await expect(again.getByTestId('reader-error')).toHaveAttribute('lang', 'ja');
    await expect(again.getByTestId('reader-status')).toBeHidden();
    await expect(again.getByTestId('reader-article')).toBeEmpty();
    expect(again.url()).toBe(READER_URL);
    await expectStaysOpen(page);

    // 作っていない鍵の知らせでは閉じない。
    expect(await sendFromProbe(probe, extensionId, { type: 'documentShown', key: '0123456789abcdef'.repeat(2) })).toBeNull();
    await expectStaysOpen(page);

    // document を返した鍵の知らせで閉じる。viewer は応答しない。
    expect(await sendFromProbe(probe, extensionId, { type: 'documentShown', key })).toBeNull();
    await expectClosed(page);
  });

  test('viewer のタブが 2 つあるとき、reader が表示すると、その鍵を作った viewer だけが閉じる', async ({
    context,
    page,
    viewerUrl,
  }) => {
    await convert(page, viewerUrl, 'basic.pdf');
    const other = await context.newPage();
    await convert(other, viewerUrl, 'basic.pdf');

    await openAndShow(context, other);
    await expectStaysOpen(page);
  });

  test('viewer の作っていない鍵で reader を開くと、受け取れない旨を出し、本文を出さず、viewer は閉じない', async ({
    context,
    page,
    viewerUrl,
    extensionId,
  }) => {
    // viewer は開いたまま、鍵を作っておく（作った鍵と違う鍵で求めても、中身を返さないことを確かめる）。
    await convert(page, viewerUrl, 'basic.pdf');

    const forged = await openReaderAt(context, readerUrlFor(extensionId, '0123456789abcdef'.repeat(2)));
    await expect(forged.getByTestId('reader-error')).toHaveText(UNAVAILABLE);
    await expect(forged.getByTestId('reader-article')).toBeEmpty();
    await expect(forged.getByTestId('reader-toc')).toBeHidden();
    await expectStaysOpen(page);
  });

  test('鍵の期限（60 秒）を過ぎてから reader を開くと、受け取れない旨を出し、本文を出さない', async ({ context, page, viewerUrl }) => {
    // 変換を終えてから、鍵を作る前に viewer の時計だけを差し替え、「Web ページとして開く」で鍵を作り直す。
    // 変換の前に差し替えると、変換が終わらなかった（Playwright 1.65.2、2026-12-04 の実測）。
    await convert(page, viewerUrl, 'basic.pdf');
    await page.clock.install();
    await page.getByTestId('viewer-open-reader').click();
    await expect.poll(() => openedCount(page)).toBe(2);
    await expect(page.getByTestId('viewer-open-reader')).toHaveText(BUTTON);
    const url = await openedUrl(page);
    await page.clock.fastForward(KEY_TTL_MS + 1_000);

    const reader = await openReaderAt(context, url);
    await expect(reader.getByTestId('reader-error')).toHaveText(UNAVAILABLE);
    await expect(reader.getByTestId('reader-article')).toBeEmpty();
  });

  test('鍵を作った viewer のタブを閉じてから reader を開くと、拡張に接続できない旨ではなく、受け取れない旨を出す', async ({
    context,
    page,
    viewerUrl,
  }) => {
    const url = await convert(page, viewerUrl, 'basic.pdf');
    await page.close();

    const reader = await openReaderAt(context, url);
    // 受け手がないときの chrome.runtime.lastError は拡張がないときと同じ文言だが、13 章の「受け取れない」にする。
    await expect(reader.getByTestId('reader-error')).toHaveText(UNAVAILABLE);
    await expect(reader.getByTestId('reader-article')).toBeEmpty();
  });

  test('reader をほかのページの枠に入れると、中身を求めずに受け取れない旨を出し、鍵は使われずに残る', async ({
    context,
    page,
    viewerUrl,
  }) => {
    const url = await convert(page, viewerUrl, 'basic.pdf');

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
    expect(page.isClosed()).toBe(false);

    // 枠の中では求めていないので、同じ鍵でいちばん上のタブに開けば本文を受け取れ、viewer が閉じる。
    await openAndShow(context, page);
  });

  test('フラグメントの拡張の ID が入っていない拡張のものなら、受け取れない旨を出す', async ({ context }) => {
    // 拡張の ID が違うときと viewer のタブがないときを、Chromium の文言では区別できない（設計書 13 章）。
    const other = await openReaderAt(context, readerUrlFor('a'.repeat(32), '0123456789abcdef'.repeat(2)));
    await expect(other.getByTestId('reader-error')).toHaveText(UNAVAILABLE);
    await expect(other.getByTestId('reader-article')).toBeEmpty();
  });

  test('ページに chrome.runtime.sendMessage がなければ、拡張に接続できない旨を出す', async ({ context, extensionId }) => {
    // pdf2html を入れていない Chrome では、Web のページに chrome.runtime がない。同じ状態をページの側で作る。
    const other = await context.newPage();
    await other.addInitScript(() => {
      Object.defineProperty(globalThis, 'chrome', { value: {}, configurable: true, writable: true });
    });
    await other.goto(readerUrlFor(extensionId, '0123456789abcdef'.repeat(2)));
    await expect(other.getByTestId('reader-error')).toHaveText(NO_EXTENSION);
    await expect(other.getByTestId('reader-article')).toBeEmpty();
  });
});
