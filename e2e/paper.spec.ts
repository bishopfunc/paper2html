// 2 段組みの論文の形をした fixture（fixtures/tex/paper.tex）を viewer で変換した表示（設計書 14 章「E2E」、7 章、9 章「表示の状態」）。
// 期待値は paper.tex のソースから書いた。コアが仮の実装の機能は、統合のあとに通るテストとして expectPending を呼ぶ（e2e/pending.ts）。

import type { Page } from '@playwright/test';
import { expect, test } from './fixtures.ts';
import { expectPending } from './pending.ts';
import { expectGeneratedLabelsVisible, expectReferenceCard, expectReferenceCardOnTopAndFromLabel } from './reference-card-checks.ts';

const TITLE = 'Smoothing Noisy Sensor Readings with Local Averages';

/** paper.tex の \section と \subsection と参考文献の見出し（番号と本文を 1 つの空白でつなぐ）。 */
const HEADINGS = [
  '1 Introduction',
  '2 Method',
  '2.1 Model',
  '2.2 Reset Rule',
  '3 Experiments',
  '4 Conclusion',
  'References',
];

/** 空白の続きを 1 つにし、前後の空白を除く。 */
function squash(text: string): string {
  return text.replace(/\s+/g, ' ').trim();
}

async function openPaper(page: Page, viewerUrl: (name: string) => string): Promise<void> {
  await page.goto(viewerUrl('paper.pdf'));
  // 変換を終えると状態の行が消える（設計書 9 章「変換中の状態」）。エラーなら、ここで分かるようにする。
  await expect(page.getByTestId('viewer-status')).toBeHidden({ timeout: 15_000 });
  await expect(page.getByTestId('viewer-error')).toBeHidden();
}

test.describe('viewer（2 段組みの論文）', () => {
  test('論文の形をした PDF を開くと、エラーにならずに本文の段落が表示される', async ({ page, viewerUrl }) => {
    await openPaper(page, viewerUrl);

    await expect(page.getByTestId('viewer-paragraph').first()).toBeVisible();
    await expect(page.getByTestId('viewer-article')).toContainText('Cheap sensors are everywhere');
  });

  test('上部のバーに題名と著者を表示し、タブの題名を論文の題名にする', async ({ page, viewerUrl }) => {
    expectPending('headings');
    await openPaper(page, viewerUrl);

    await expect(page.getByTestId('viewer-title')).toHaveText(TITLE);
    await expect(page.getByTestId('viewer-authors')).toContainText('Alice Example');
    await expect(page.getByTestId('viewer-authors')).toContainText('Bob Example');
    await expect(page).toHaveTitle(TITLE);
  });

  test('節と小節と参考文献の見出しを、番号つきでソースの順に表示する', async ({ page, viewerUrl }) => {
    expectPending('headings');
    await openPaper(page, viewerUrl);

    // 概要の見出し（Abstract）は、本文の見出しに出さない（コアの FrontMatter::abstract_heading）。
    const headings = (await page.getByTestId('viewer-heading').allTextContents()).map(squash);
    expect(headings).toEqual(HEADINGS);
  });

  test('目次に節と小節を並べ、目次の項目を押すとその節へ移る', async ({ page, viewerUrl }) => {
    expectPending('headings');
    await openPaper(page, viewerUrl);

    const toc = page.getByTestId('viewer-toc');
    const items = (await toc.getByRole('link').allTextContents()).map(squash);
    expect(items).toEqual(HEADINGS);
    await toc.getByRole('link', { name: '3 Experiments' }).click();
    await expect(page).toHaveURL(/#sec-3$/);
    await expect(page.locator('#sec-3').getByTestId('viewer-heading')).toBeInViewport();
  });

  test('広い画面では目次と本文の列の組を画面の中央に置き、画面が組より狭ければ本文の列を縮めて目次と重ねない', async ({
    page,
    viewerUrl,
  }) => {
    expectPending('headings');
    await page.setViewportSize({ width: 1600, height: 800 });
    await openPaper(page, viewerUrl);

    // 設計書 9 章「表示の状態」の目次。位置は CSS のグリッドで決まるので、本物のブラウザで測る。
    const measure = (): Promise<{
      viewport: number;
      padLeft: number;
      padRight: number;
      gap: number;
      toc: DOMRect;
      main: DOMRect;
      columnMax: number;
    }> =>
      page.evaluate(() => {
        const layout = document.getElementById('viewer-layout');
        const toc = document.getElementById('viewer-toc');
        const main = document.getElementById('viewer-article-column');
        if (layout === null || toc === null || main === null) throw new Error('配置の要素がない');
        const rem = Number.parseFloat(getComputedStyle(document.documentElement).fontSize);
        const columnMax = Number.parseFloat(getComputedStyle(document.documentElement).getPropertyValue('--column-max')) * rem;
        const style = getComputedStyle(layout);
        return {
          viewport: document.documentElement.clientWidth,
          padLeft: Number.parseFloat(style.paddingLeft),
          padRight: Number.parseFloat(style.paddingRight),
          gap: Number.parseFloat(style.columnGap),
          toc: toc.getBoundingClientRect().toJSON() as DOMRect,
          main: main.getBoundingClientRect().toJSON() as DOMRect,
          columnMax,
        };
      });

    // 1600 px：本文の列は最大の幅で、目次の左端から本文の列の右端までの組の左右の余白が等しい。
    const wide = await measure();
    expect(Math.abs(wide.main.width - wide.columnMax)).toBeLessThanOrEqual(1);
    expect(Math.abs(wide.main.left - (wide.toc.right + wide.gap))).toBeLessThanOrEqual(1);
    const leftSpace = wide.toc.left - wide.padLeft;
    const rightSpace = wide.viewport - wide.padRight - wide.main.right;
    expect(leftSpace).toBeGreaterThan(0);
    expect(Math.abs(leftSpace - rightSpace)).toBeLessThanOrEqual(1);

    // 1100 px：組が画面より広いので、本文の列を縮めて画面いっぱいにし、目次と重ねない。
    await page.setViewportSize({ width: 1100, height: 800 });
    const narrow = await measure();
    expect(Math.abs(narrow.toc.left - narrow.padLeft)).toBeLessThanOrEqual(1);
    expect(narrow.main.width).toBeLessThan(narrow.columnMax);
    expect(Math.abs(narrow.main.left - (narrow.toc.right + narrow.gap))).toBeLessThanOrEqual(1);
    expect(Math.abs(narrow.viewport - narrow.padRight - narrow.main.right)).toBeLessThanOrEqual(1);
  });

  test('本文の字を PDF を 125% で見たときの大きさにし、キャプション、HTML の表、KaTeX の数式を PDF と同じく本文と同じ大きさにする', async ({
    page,
    viewerUrl,
  }) => {
    await openPaper(page, viewerUrl);

    // 設計書 9 章「字と図の大きさ」、ADR-0013。paper.tex は article の 10pt（cmr10 は 9.9626 pt）で、
    // \caption と tabular は \normalsize のままなので、キャプションと表の字も本文と同じ大きさになる。
    const sizes = await page.evaluate(() => {
      const px = (selector: string): number => {
        const el = document.querySelector(selector);
        if (el === null) throw new Error(`${selector} がない`);
        return Number.parseFloat(getComputedStyle(el).fontSize);
      };
      return {
        body: px('[data-testid="viewer-paragraph"]'),
        caption: px('figcaption'),
        table: px('.article table td'),
        katex: px('[data-testid="viewer-paragraph"] .katex'),
      };
    });
    expect(sizes.body).toBeCloseTo((9.9626 * 1.25 * 96) / 72, 1);
    expect(sizes.caption).toBeCloseTo(sizes.body, 1);
    expect(sizes.table).toBeCloseTo(sizes.body, 1);
    expect(sizes.katex).toBeCloseTo(sizes.body, 1);
  });

  test('2 段組みのページでは、左の段の段落を右の段の段落より先に、ページの順に表示する', async ({
    page,
    viewerUrl,
  }) => {
    expectPending('readingOrder');
    await openPaper(page, viewerUrl);

    // 1 ページ目の左の段、1 ページ目の右の段、2 ページ目の順に並ぶ段落の書き出し（数式を含まないもの）。
    const starts = [
      'Cheap sensors are everywhere',
      'Earlier notes on this problem',
      'This section defines the average and the reset rule.',
      'We recorded a thermometer next to a window',
      'The reset rule lowered the error',
      'A local average with a reset rule',
    ];
    const paragraphs = (await page.getByTestId('viewer-paragraph').allTextContents()).map(squash);
    const positions = starts.map((s) => paragraphs.findIndex((p) => p.startsWith(s)));
    expect(
      positions.every((p) => p >= 0),
      `段落の書き出しが見つからない: ${JSON.stringify(positions)}`,
    ).toBe(true);
    expect([...positions].sort((a, b) => a - b)).toEqual(positions);
  });

  test('数式を KaTeX で描き、別行数式の右に式の番号を置く', async ({ page, viewerUrl }) => {
    expectPending('math');
    await openPaper(page, viewerUrl);

    // 別行数式は、式の番号から作った ID（設計書 7 章「図、表、数式、節への参照」）で探す。
    await expect(page.locator('#eq-1').getByText('(1)', { exact: true })).toBeVisible();
    await expect(page.locator('#eq-2').getByText('(2)', { exact: true })).toBeVisible();
    await expect(page.locator('#eq-3')).toHaveCount(0);
    // 別行数式 2 個とインライン数式（$x_t$ など）がどれも KaTeX で描かれている（.katex は KaTeX が出す要素）。
    const math = page.getByTestId('viewer-math');
    expect(await math.count()).toBeGreaterThan(2);
    for (const el of await math.all()) {
      await expect(el.locator('.katex')).toHaveCount(1);
    }
  });

  test('別行数式と番号とボタンが 1 行に入らなければ、ボタンを次の行に送り、式の右端を隠さない', async ({ page, viewerUrl }) => {
    expectPending('math');
    await openPaper(page, viewerUrl);

    // 設計書 9 章「表示の状態」の「数式」。列の幅を式より 20 px だけ広くすると、ボタン（約 80 px）は式の右に入らない。
    const equation = page.locator('.equation').first();
    const measure = (width: string): Promise<{ hidden: number; below: boolean; formula: number }> =>
      equation.evaluate((el, w) => {
        (el as HTMLElement).style.width = w;
        const display = el.querySelector('.math-display');
        const katex = el.querySelector('.katex-html');
        const button = el.querySelector('.copy-tex');
        if (display === null || katex === null || button === null) throw new Error('別行数式の部品がない');
        // .katex-html は列の幅いっぱいのブロックなので、中身の範囲で式の幅を測る。
        const range = document.createRange();
        range.selectNodeContents(katex);
        return {
          hidden: display.scrollWidth - display.clientWidth,
          below: button.getBoundingClientRect().top >= display.getBoundingClientRect().bottom,
          formula: range.getBoundingClientRect().width,
        };
      }, width);
    const wide = await measure('');
    expect(wide.below).toBe(false);
    expect(wide.formula).toBeGreaterThan(50);
    expect(wide.formula).toBeLessThan(600);
    const narrow = await measure(`${String(Math.ceil(wide.formula) + 20)}px`);
    expect(narrow.below).toBe(true);
    expect(narrow.hidden).toBeLessThanOrEqual(1);
  });

  test('別行数式の「TeX をコピー」を押すと、その数式の TeX がクリップボードに入り、「コピーしました」と出る', async ({
    page,
    context,
    viewerUrl,
  }) => {
    // origin に chrome-extension:// の URL を渡すと「opaque origins には与えられない」と拒まれるので、
    // origin を付けずにコンテキストの全体に与える（Playwright 1.65.2 の Chromium で実測、2026-12-04）。
    await context.grantPermissions(['clipboard-read', 'clipboard-write']);
    await openPaper(page, viewerUrl);

    const first = page.locator('#eq-1');
    // KaTeX の MathML の出力は、描いた TeX を annotation に持つ。描いた TeX とコピーした TeX が同じであることを確かめる。
    const annotation = first.locator('annotation[encoding="application/x-tex"]');
    await expect(annotation).toHaveCount(1);
    const tex = await annotation.textContent();
    expect(tex ?? '').not.toBe('');
    await first.getByRole('button', { name: 'TeX をコピー' }).click();

    await expect(first.getByRole('button', { name: 'コピーしました' })).toBeVisible();
    expect(await page.evaluate(() => navigator.clipboard.readText())).toBe(tex);
  });

  test('図をキャプションつきで表示する', async ({ page, viewerUrl }) => {
    expectPending('figures');
    await openPaper(page, viewerUrl);

    const figure = page.locator('#fig-1');
    await expect(figure.getByTestId('viewer-figure')).toHaveCount(1);
    await expect(figure.locator('figcaption')).toHaveText(
      /^Figure 1: Error of the plain average for each window length\. The error is smallest at a length of four\.$/,
    );
  });

  test('1 行に収まるキャプションは中央に、2 行以上のキャプションは両端にそろえて最後の行を左に置く', async ({
    page,
    viewerUrl,
  }) => {
    expectPending('figures');
    await openPaper(page, viewerUrl);

    // 設計書 9 章「図」。行の数は表示の幅で決まるので、本物のブラウザで画面の幅を変えて測る。
    const measure = (selector: string): Promise<{ caption: DOMRect; parent: DOMRect; lines: number; lastLeft: number }> =>
      page.evaluate((sel) => {
        const caption = document.querySelector(sel);
        const parent = caption?.parentElement;
        if (!(caption instanceof HTMLElement) || parent == null) throw new Error(`${sel} が見つからない`);
        const range = document.createRange();
        range.selectNodeContents(caption);
        const rects = [...range.getClientRects()].filter((r) => r.width > 0);
        const tops = [...new Set(rects.map((r) => Math.round(r.top)))].sort((a, b) => a - b);
        const lastTop = tops[tops.length - 1] ?? 0;
        const lastLeft = Math.min(...rects.filter((r) => Math.round(r.top) === lastTop).map((r) => r.left));
        return {
          caption: caption.getBoundingClientRect().toJSON() as DOMRect,
          parent: parent.getBoundingClientRect().toJSON() as DOMRect,
          lines: tops.length,
          lastLeft,
        };
      }, selector);

    // 1280 px：表 1 のキャプションは 1 行で、figure より狭い箱が figure の中央に来る。
    const single = await measure('#tab-1 figcaption');
    expect(single.lines).toBe(1);
    expect(single.caption.width).toBeLessThan(single.parent.width - 20);
    const center = (r: DOMRect): number => r.left + r.width / 2;
    expect(Math.abs(center(single.caption) - center(single.parent))).toBeLessThanOrEqual(1);

    // 700 px（40rem より広い）：図 1 のキャプションは 2 行以上になり、箱は figure の幅いっぱいで、最後の行は左端から始まる。
    await page.setViewportSize({ width: 700, height: 800 });
    const multi = await measure('#fig-1 figcaption');
    expect(multi.lines).toBeGreaterThanOrEqual(2);
    expect(Math.abs(multi.caption.width - multi.parent.width)).toBeLessThanOrEqual(1);
    expect(Math.abs(multi.lastLeft - multi.caption.left)).toBeLessThanOrEqual(1);
  });

  test('図の画像の左上を画面の画素の格子に合わせ、画面の幅が変わっても合わせ直す', async ({ page, viewerUrl }) => {
    expectPending('figures');
    await openPaper(page, viewerUrl);

    // 設計書 7 章「描く画素数」。端数の位置に置いた画像は Chromium がぼかして縮めるので、本物のブラウザで位置を測る。
    const img = page.locator('#fig-1 img.region-image');
    await img.scrollIntoViewIfNeeded();
    await expect(img).toHaveCount(1, { timeout: 15_000 });
    const offGrid = (): Promise<number[]> =>
      img.evaluate((el) => {
        const r = el.getBoundingClientRect();
        const frame = el.parentElement?.getBoundingClientRect();
        const dpr = window.devicePixelRatio;
        const frac = (v: number): number => Math.abs(v * dpr - Math.round(v * dpr));
        // 画像のずらしは 1 画素より小さく、枠の外へは出さない向き（左と上）。
        const shift = frame === undefined ? 0 : Math.max(frame.left - r.left, frame.top - r.top);
        return [frac(r.left + window.scrollX), frac(r.top + window.scrollY), shift];
      });
    for (const width of [1280, 1111, 1600, 1601]) {
      await page.setViewportSize({ width, height: 800 });
      await expect.poll(offGrid).toEqual([expect.closeTo(0, 2), expect.closeTo(0, 2), expect.any(Number)]);
      const [, , shift] = await offGrid();
      expect(shift).toBeLessThan(1);
    }
  });

  test('画像を入れた図の枠は面の色を塗らず、画像をずらした端に薄い線を残さない', async ({ page, viewerUrl }) => {
    expectPending('figures');
    await openPaper(page, viewerUrl);

    // 設計書 7 章「描く画素数」。画像を上と左へずらした枠の端に、枠の面の色の帯が見えないことを本物の CSS で確かめる。
    const img = page.locator('#fig-1 img.region-image');
    await img.scrollIntoViewIfNeeded();
    await expect(img).toHaveCount(1, { timeout: 15_000 });
    const background = await img.evaluate((el) => {
      const frame = el.parentElement;
      return frame === null ? null : getComputedStyle(frame).backgroundColor;
    });
    expect(background).toBe('rgba(0, 0, 0, 0)');
  });

  test('booktabs の表を、見出しの行とデータの行をもつ HTML の表として表示する', async ({ page, viewerUrl }) => {
    expectPending('tables');
    await openPaper(page, viewerUrl);

    const table = page.locator('#tab-1').getByTestId('viewer-table');
    await expect(page.locator('#tab-1 figcaption')).toHaveText('Table 1: Mean squared error on the one-day recording.');
    await expect(table.locator('thead th')).toHaveText(['Method', 'Error', 'Delay']);
    await expect(table.locator('tbody tr')).toHaveCount(3);
    await expect(table.locator('tbody tr').first().locator('td')).toHaveText(['Fixed window', '1.60', '4']);
    await expect(table.locator('tbody tr').last().locator('td')).toHaveText(['Window with reset', '0.92', '1']);
  });

  test('参考文献を一覧にし、本文の引用の番号を参考文献の項目へのリンクにする', async ({ page, viewerUrl }) => {
    expectPending('references');
    await openPaper(page, viewerUrl);

    const references = page.getByTestId('viewer-reference');
    await expect(references).toHaveCount(3);
    await expect(references.first()).toHaveText(/^\[1\]\s*A\. Example\. Averaging readings over a fixed window\./);
    await expect(references.first()).toHaveAttribute('id', 'bib-1');
    // 刷られた番号の項目は、PDF と同じく番号を左端に出し、2 行目からを番号の幅だけ下げる（ぶら下げ）。
    const hang = await references.first().evaluate((li) => {
      const label = li.querySelector('.reference-label');
      return {
        padding: parseFloat(getComputedStyle(li).paddingLeft),
        offset: label === null ? Number.NaN : label.getBoundingClientRect().left - li.getBoundingClientRect().left,
      };
    });
    expect(hang.padding).toBeGreaterThan(0);
    expect(Math.abs(hang.offset)).toBeLessThan(1);
    // 一覧の項目の番号のリンク（参考文献のカードを開く）は除き、本文の引用だけを数える。
    const article = page.getByTestId('viewer-article');
    const cites = (id: string) => article.locator(`a[href="#${id}"]:not([data-testid="viewer-reference-label-link"])`);
    await expect(cites('bib-1')).toHaveText([/^\[?1\]?$/]);
    await expect(cites('bib-3')).toHaveText([/^\[?3\]?$/]);
  });

  test('本文の引用にマウスを載せるか、フォーカスするか、タッチで押すと参考文献のカードが出て、「Google Scholar で検索」で検索のページを開き、「項目へ移動」で項目へ移る', async ({
    page,
    viewerUrl,
  }) => {
    expectPending('references');
    await openPaper(page, viewerUrl);

    await expectReferenceCard(page, 'viewer');
  });

  test('参考文献のカードは本文に重ねた要素より前に出て、一覧の項目の番号のリンクに載せても開き、「引用をコピー」で項目の文をコピーし、「本文の引用へ移動」で本文の引用へ移る', async ({
    page,
    viewerUrl,
  }) => {
    expectPending('references');
    await openPaper(page, viewerUrl);

    await expectReferenceCardOnTopAndFromLabel(page, 'viewer');
  });

  test('番号の刷られていない参考文献の一覧では、作ったラベルが項目の先頭にいつも見え、載せると参考文献のカードが開く', async ({
    page,
    viewerUrl,
  }) => {
    await page.goto(viewerUrl('refs-authoryear.pdf'));
    await expect(page.getByTestId('viewer-status')).toBeHidden({ timeout: 15_000 });
    await expect(page.getByTestId('viewer-error')).toBeHidden();

    await expectGeneratedLabelsVisible(page, 'viewer');
  });

  test('本文の図、表、式、節への参照を、それぞれの箇所へのリンクにする', async ({ page, viewerUrl }) => {
    expectPending('references');
    await openPaper(page, viewerUrl);

    const article = page.getByTestId('viewer-article');
    for (const id of ['fig-1', 'tab-1', 'eq-1', 'sec-3']) {
      await expect(article.locator(`a[href="#${id}"]`).first(), id).toBeVisible();
      await expect(page.locator(`#${id}`), id).toHaveCount(1);
    }
  });
});
