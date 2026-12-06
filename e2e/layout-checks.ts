// 変換を終えた viewer の表示が崩れていないことを、要素の位置と大きさの数値で確かめる補助（docs/dev/e2e.md「表示の崩れを確かめる」、ui.md）。
// layout.spec.ts（fixtures/pdf/ の PDF）と real/layout.real.ts（手元の実在の論文）が使う。画像の比較はしない（e2e.md「見た目を確かめるとき」）。
// reader.spec.ts は、GitHub Pages の reader（ADR-0008）の表示も同じ検査で確かめる。本文の HTML は viewer と同じコアの出力なので、
// 本文の中のテスト用の ID（viewer-paragraph など）は共通で、ページの要素のテスト用の ID の接頭辞（viewer- か reader-）だけが違う。

import type { Page, TestInfo } from '@playwright/test';
import { expect } from './fixtures.ts';

/** ページの要素のテスト用の ID の接頭辞。viewer は viewer-、reader は reader-（site/reader/index.html）。 */
export type PagePrefix = 'viewer' | 'reader';

/** 1 回の変換を待つ上限。large.pdf と実在の論文（数十ページ）でも収まる長さにする。 */
const CONVERT_TIMEOUT_MS = 60_000;
/** 図と画像にする数式を描き終えるのを待つ上限。 */
const REGIONS_TIMEOUT_MS = 60_000;

/**
 * viewer の変換が終わる（pdf2html:after-fetch が記録される）まで待ち、状態の行とエラーが消えていることを確かめる。
 * 状態の行は変換を始める前は空で大きさが 0 なので、toBeHidden だけでは始まる前にも通ってしまう。
 * そのため、viewer が変換の終わりに記録する measure を待つ。
 */
export async function waitForConversion(page: Page): Promise<void> {
  const state = (): Promise<string> =>
    page.evaluate(() => {
      if (performance.getEntriesByName('pdf2html:after-fetch', 'measure').length > 0) return 'done';
      const error = document.querySelector('[data-testid="viewer-error"]');
      return error instanceof HTMLElement && !error.hidden ? `error: ${error.textContent ?? ''}` : 'running';
    });
  await expect.poll(state, { timeout: CONVERT_TIMEOUT_MS }).not.toBe('running');
  expect(await state(), 'viewer がエラーの状態になった').toBe('done');
  await expect(page.getByTestId('viewer-status')).toBeHidden();
  await expect(page.getByTestId('viewer-error')).toBeHidden();
}

/**
 * 本文を上から下へ 1 画面ずつ送り、画面に近づいたときに描く図と画像にする数式（regions.ts）をすべて描かせる。
 * 送るたびに 2 フレーム待つのは、IntersectionObserver の知らせが描画のあとに届くため。
 * 決まった時間は待たない。描き終わりは、このあとの自動で再試行する assertion で待つ。
 */
async function scrollThrough(page: Page): Promise<void> {
  await page.evaluate(async () => {
    const frame = (): Promise<void> =>
      new Promise((resolve) => {
        requestAnimationFrame(() => {
          resolve();
        });
      });
    const step = Math.max(1, Math.floor(window.innerHeight * 0.8));
    for (let y = 0; y < document.documentElement.scrollHeight; y += step) {
      window.scrollTo(0, y);
      await frame();
      await frame();
    }
    window.scrollTo(0, document.documentElement.scrollHeight);
    await frame();
    await frame();
  });
}

/**
 * 描き終えていない枠（描いている途中か、まだ描き始めていない図と画像にする数式）の数。
 * reader では、受け取った画像（img[data-reader-image]）のうち、読み込み終えていないものを数える。
 */
function pendingRegions(page: Page, prefix: PagePrefix): Promise<number> {
  return page.evaluate((p) => {
    const article = document.querySelector(`[data-testid="${p}-article"]`);
    if (article === null) return 0;
    if (p === 'reader') {
      return [...article.querySelectorAll('img[data-reader-image]')].filter(
        (img) => !(img instanceof HTMLImageElement) || !img.complete || img.naturalWidth === 0,
      ).length;
    }
    let pending = article.querySelectorAll('[aria-busy="true"]').length;
    for (const frame of article.querySelectorAll('.figure-frame, .math-frame')) {
      if (frame.getAttribute('aria-busy') === 'true') continue;
      if (!frame.classList.contains('is-failed') && frame.querySelector('img.region-image') === null) pending += 1;
    }
    return pending;
  }, prefix);
}

/** 確かめた結果。各配列は、崩れていた要素の説明（空なら崩れていない）。 */
interface LayoutReport {
  pageOverflow: { scrollWidth: number; innerWidth: number };
  outsideColumn: string[];
  contentOverflow: string[];
  overlaps: string[];
  katexErrors: string[];
  unrenderedMath: string[];
  emptyFigures: string[];
  failedRegions: string[];
  replacementChars: number;
  textLength: number;
  paragraphs: number;
  headings: number;
  title: string;
  titleOverflow: string[];
}

/** ページの中で位置と大きさを読み、崩れていた要素を集める。page.evaluate に渡すので、外の変数を使わない。 */
function collectLayout(prefix: PagePrefix): LayoutReport {
  const TOLERANCE = 1;
  const describe = (el: Element): string => {
    const r = el.getBoundingClientRect();
    const id = el.id === '' ? '' : `#${el.id}`;
    const testId = el.getAttribute('data-testid');
    const cls = el.classList.length > 0 ? `.${[...el.classList].join('.')}` : '';
    const text = (el.textContent ?? '').replace(/\s+/g, ' ').trim().slice(0, 40);
    return (
      `<${el.tagName.toLowerCase()}${id}${cls}${testId === null ? '' : `[data-testid=${testId}]`}> "${text}" ` +
      `(x=${r.left.toFixed(1)}, y=${r.top.toFixed(1)}, w=${r.width.toFixed(1)}, h=${r.height.toFixed(1)})`
    );
  };
  const box = (el: Element): string => {
    const r = el.getBoundingClientRect();
    return `${r.left.toFixed(1)}〜${r.right.toFixed(1)}`;
  };
  const isRendered = (el: Element): boolean => {
    const r = el.getBoundingClientRect();
    return r.width > 0 || r.height > 0;
  };
  const scrolls = (el: Element): boolean => {
    const x = getComputedStyle(el).overflowX;
    return x === 'auto' || x === 'scroll';
  };

  const main = document.querySelector(`main:has([data-testid="${prefix}-article"])`);
  const article = document.querySelector(`[data-testid="${prefix}-article"]`);
  if (!(main instanceof HTMLElement) || !(article instanceof HTMLElement)) {
    throw new Error(`本文の列（main）か本文（${prefix}-article）が見つからない`);
  }

  /** el から本文までの祖先のうち、横に送れるいちばん外の要素。なければ null。 */
  const scrollContainer = (el: Element): Element | null => {
    let found: Element | null = null;
    for (let p = el.parentElement; p !== null && p !== article; p = p.parentElement) {
      if (scrolls(p)) found = p;
    }
    return found;
  };

  // 本文の列の中の要素が、列の横幅に収まっているか。横に送れる要素の中身は、送れる要素そのものを確かめる。
  const outsideColumn: string[] = [];
  const within = (el: Element, container: Element): void => {
    const r = el.getBoundingClientRect();
    const c = container.getBoundingClientRect();
    if (r.left < c.left - TOLERANCE || r.right > c.right + TOLERANCE) {
      outsideColumn.push(`${describe(el)} が ${describe(container)} の横幅（${box(container)}）からはみ出す`);
    }
  };
  const viewportRight = window.innerWidth;
  const m = main.getBoundingClientRect();
  if (m.left < -TOLERANCE || m.right > viewportRight + TOLERANCE) {
    outsideColumn.push(`${describe(main)} が画面の横幅（0〜${String(viewportRight)}）からはみ出す`);
  }
  for (const child of main.children) {
    if (isRendered(child)) within(child, main);
  }
  const blocks = new Set<Element>();
  for (const el of article.querySelectorAll('p, h2, h3, h4, figure, .equation, table, li, section > *')) {
    if (el.closest('.katex') !== null || !isRendered(el)) continue;
    blocks.add(scrollContainer(el) ?? el);
  }
  for (const el of blocks) within(el, article);

  // 箱は列に収まっていても、中身（切れない長い語、インライン数式）が箱の右へはみ出していないか。
  const contentOverflow: string[] = [];
  for (const el of article.querySelectorAll<HTMLElement>('p, h2, h3, h4, li, figcaption, .equation')) {
    if (el.closest('.katex') !== null || !isRendered(el) || scrollContainer(el) !== null || scrolls(el)) continue;
    if (el.scrollWidth > el.clientWidth + TOLERANCE) {
      contentOverflow.push(`${describe(el)} の中身の幅 ${String(el.scrollWidth)} px が箱の幅 ${String(el.clientWidth)} px を超える`);
    }
  }

  // 縦に積む兄弟のブロックが重ならないか（DOM の順で隣り合う、流れの中のブロックどうし）。
  const overlaps: string[] = [];
  const flowParents = new Set(['block', 'flow-root', 'list-item']);
  const flowChildren = new Set(['block', 'flow-root', 'list-item', 'table', 'flex', 'grid']);
  const containers = [article, ...article.querySelectorAll('*')];
  for (const parent of containers) {
    if (parent.closest('.katex') !== null || !flowParents.has(getComputedStyle(parent).display)) continue;
    let prev: Element | null = null;
    for (const child of parent.children) {
      const s = getComputedStyle(child);
      if (!flowChildren.has(s.display) || (s.position !== 'static' && s.position !== 'relative') || s.float !== 'none') {
        continue;
      }
      if (child.getBoundingClientRect().height <= 0) continue;
      if (prev !== null && child.getBoundingClientRect().top < prev.getBoundingClientRect().bottom - TOLERANCE) {
        overlaps.push(`${describe(child)} が前の ${describe(prev)} に重なる`);
      }
      prev = child;
    }
  }

  const katexErrors = [...document.querySelectorAll('.katex-error')].map(describe);
  const unrenderedMath = [...article.querySelectorAll('[data-testid="viewer-math"]')]
    // reader は画像にした数式を、枠の中の img[data-reader-image] で出す（math-frame のクラスは付けない）。
    .filter(
      (el) =>
        el.querySelector('.katex') === null &&
        !el.classList.contains('math-frame') &&
        el.querySelector('img[data-reader-image]') === null,
    )
    .map(describe);
  const emptyFigures = [...article.querySelectorAll('[data-testid="viewer-figure"]')]
    .filter((el) => {
      const r = el.getBoundingClientRect();
      return !(r.width > 0 && r.height > 0);
    })
    .map(describe);
  const failedRegions = [...article.querySelectorAll('.is-failed')].map(describe);

  const text = (article.textContent ?? '').replace(/\s+/g, '');
  const replacementChars = [...text].filter((ch) => ch === '�').length;

  // 上部の題名は 1 行で、箱の縦にはみ出さない（省略記号で切る。viewer.css の .topbar-title）。
  const titleOverflow: string[] = [];
  const titleEl = document.querySelector(`[data-testid="${prefix}-title"]`);
  const title = titleEl?.textContent?.trim() ?? '';
  if (titleEl instanceof HTMLElement && isRendered(titleEl)) {
    const lineHeight = Number.parseFloat(getComputedStyle(titleEl).lineHeight);
    const height = titleEl.getBoundingClientRect().height;
    if (titleEl.scrollHeight > titleEl.clientHeight + TOLERANCE) {
      titleOverflow.push(`${describe(titleEl)} の中身の高さ ${String(titleEl.scrollHeight)} px が箱の高さ ${String(titleEl.clientHeight)} px を超える`);
    }
    if (Number.isFinite(lineHeight) && height > lineHeight * 1.5) {
      titleOverflow.push(`${describe(titleEl)} の高さ ${height.toFixed(1)} px が 1 行（${lineHeight.toFixed(1)} px）を超える`);
    }
  }

  return {
    pageOverflow: { scrollWidth: document.documentElement.scrollWidth, innerWidth: window.innerWidth },
    outsideColumn,
    contentOverflow,
    overlaps,
    katexErrors,
    unrenderedMath,
    emptyFigures,
    failedRegions,
    replacementChars,
    textLength: text.length,
    paragraphs: article.querySelectorAll('[data-testid="viewer-paragraph"]').length,
    headings: article.querySelectorAll('[data-testid="viewer-heading"]').length,
    title,
    titleOverflow,
  };
}

/** 読める形を数えた結果。実在の論文の確認（real/layout.real.ts）が、段落と見出しの数を確かめるのに使う。 */
export interface LayoutCounts {
  paragraphs: number;
  headings: number;
  title: string;
}

/**
 * 変換を終えた viewer の表示が崩れていないことを確かめる。崩れは expect.soft で 1 つずつ記録し、すべてを 1 回で報告する。
 * waitForConversion のあとに呼ぶ。本文を下まで送るので、呼んだあとの位置は本文の下端になる。
 */
export async function expectReadableLayout(page: Page, prefix: PagePrefix = 'viewer'): Promise<LayoutCounts> {
  await scrollThrough(page);
  await expect
    .poll(() => pendingRegions(page, prefix), {
      message: '図と画像にする数式のうち、描き終えていない枠が残った',
      timeout: REGIONS_TIMEOUT_MS,
    })
    .toBe(0);

  const r = await page.evaluate(collectLayout, prefix);
  expect
    .soft(r.pageOverflow.scrollWidth, `ページが横にはみ出す（画面の幅 ${String(r.pageOverflow.innerWidth)} px）`)
    .toBeLessThanOrEqual(r.pageOverflow.innerWidth);
  expect.soft(r.outsideColumn, '本文の列の横幅からはみ出す要素がある').toEqual([]);
  expect.soft(r.contentOverflow, '中身が箱の右へはみ出す要素がある').toEqual([]);
  expect.soft(r.overlaps, '縦に積むブロックが重なる').toEqual([]);
  expect.soft(r.katexErrors, 'KaTeX が描けなかった数式（.katex-error）がある').toEqual([]);
  expect.soft(r.unrenderedMath, 'KaTeX でも画像の枠でもない数式がある').toEqual([]);
  expect.soft(r.emptyFigures, '幅か高さが 0 の図の枠がある').toEqual([]);
  expect.soft(r.failedRegions, `描けなかった図か数式の枠（.is-failed）が ${String(r.failedRegions.length)} 個ある`).toEqual([]);
  expect
    .soft(r.replacementChars, `本文の ${String(r.textLength)} 文字のうち U+FFFD が 1% 以上ある`)
    .toBeLessThan(Math.max(1, r.textLength * 0.01));
  expect.soft(r.paragraphs, '本文の段落が 1 つもない').toBeGreaterThanOrEqual(1);
  expect.soft(r.titleOverflow, '上部の題名が 1 行に収まらない').toEqual([]);
  return { paragraphs: r.paragraphs, headings: r.headings, title: r.title };
}

/** スクリーンショットの枚数の上限。超えたら撮るのをやめ、その旨を添付に書く（黙って切らない）。 */
const MAX_TILES = 200;
/** 1 枚ごとに、描いている途中の枠（aria-busy="true"）がなくなるのを待つ上限。 */
const TILE_SETTLE_TIMEOUT_MS = 10_000;

/**
 * ページ全体を、画面の高さずつスクロールして撮ったスクリーンショットに分け、`<name>-<NN>.png` としてテストの結果に添える（記録のためで、画像の比較はしない）。
 * fullPage のスクリーンショットは、Chromium では高さがおよそ 16384 px を超えると先頭からの繰り返しになり、長い論文の後半が残らない（2026-12-04）。
 * そのため画面の大きさの画像を並べる。name の末尾の `.png` は除いてから番号を付ける。
 * 枚数の上限に達したときと、描き終わるのを待ちきれなかったときは、`<name>-notes.txt` に書いて添える。
 */
export async function attachFullPage(page: Page, testInfo: TestInfo, name: string): Promise<void> {
  const base = name.replace(/\.png$/u, '');
  const notes: string[] = [];
  let index = 0;
  for (;;) {
    if (index >= MAX_TILES) {
      notes.push(`スクリーンショットが ${String(MAX_TILES)} 枚に達したので、それより下は撮っていない`);
      break;
    }
    const target = await page.evaluate((i) => {
      window.scrollTo(0, i * window.innerHeight);
      return i * window.innerHeight;
    }, index);
    // スクロールで画面に入った図と数式を描き終えるまで待つ。待ちきれなくても、記録として撮って先へ進む。
    try {
      await page.waitForFunction(() => document.querySelector('[aria-busy="true"]') === null, undefined, {
        timeout: TILE_SETTLE_TIMEOUT_MS,
      });
    } catch {
      notes.push(`${String(index + 1)} 枚目（y=${String(target)}）は描いている途中の枠が残ったまま撮った`);
    }
    await testInfo.attach(`${base}-${String(index + 1).padStart(2, '0')}.png`, {
      body: await page.screenshot(),
      contentType: 'image/png',
    });
    index += 1;
    // 図を描くと高さが変わりうるので、毎回測り直す。
    const reachedEnd = await page.evaluate(
      () => window.scrollY + window.innerHeight >= document.documentElement.scrollHeight - 1,
    );
    if (reachedEnd) break;
  }
  if (notes.length > 0) {
    await testInfo.attach(`${base}-notes.txt`, { body: notes.join('\n'), contentType: 'text/plain' });
  }
}

/**
 * 本文の列より狭い図の枠が、列の中央（左右の余白の差が 2 px 以内）に置かれていることを確かめる（設計書 9 章「表示の状態」の図）。
 * 描けなかった枠（.is-failed）は列の幅いっぱいに文言を出すので除く。waitForConversion のあとに呼ぶ。
 */
export async function expectCenteredFigures(page: Page): Promise<void> {
  const offCenter = await page.evaluate(() => {
    const TOLERANCE = 2;
    const article = document.querySelector('[data-testid="viewer-article"]');
    if (!(article instanceof HTMLElement)) throw new Error('本文（viewer-article）が見つからない');
    const a = article.getBoundingClientRect();
    const style = getComputedStyle(article);
    const left = a.left + parseFloat(style.paddingLeft) + parseFloat(style.borderLeftWidth);
    const right = a.right - parseFloat(style.paddingRight) - parseFloat(style.borderRightWidth);
    const found: string[] = [];
    for (const frame of article.querySelectorAll('.figure-frame:not(.is-failed)')) {
      const r = frame.getBoundingClientRect();
      if (r.width === 0 || r.width >= right - left - TOLERANCE) continue;
      const gapLeft = r.left - left;
      const gapRight = right - r.right;
      if (Math.abs(gapLeft - gapRight) > TOLERANCE) {
        const id = frame.closest('figure')?.id ?? '';
        found.push(
          `図の枠${id === '' ? '' : ` #${id}`}（幅 ${r.width.toFixed(1)} px）の左の余白が ${gapLeft.toFixed(1)} px、右の余白が ${gapRight.toFixed(1)} px`,
        );
      }
    }
    return found;
  });
  expect.soft(offCenter, '本文の列より狭い図が列の中央にない').toEqual([]);
}

/** 文字の崩れを確かめた結果。各配列は、崩れていた箇所の説明（空なら崩れていない）。 */
interface TextReport {
  hyphenBreaks: string[];
  frontMatter: string[];
  emptyHeadings: string[];
  runningHeads: string[];
  fragments: string[];
  fragmentParagraphs: number;
}

/** ページの中で本文の文字列を読み、崩れていた箇所を集める。page.evaluate に渡すので、外の変数を使わない。 */
function collectText(prefix: PagePrefix): TextReport {
  // 行末のハイフンでつながらなかった語の断片（「win- dow」）。小文字 2 字以上で挟むのは、
  // 「x- y」のような記号や、行頭の大文字で始まる語（段の継ぎ目で次の文が始まったもの）を拾わないため。
  const HYPHEN_BREAK = /\p{Ll}{2,}- (\p{Ll}{2,})/gu;
  // 「pre- and post-processing」のように、語の前半を残して and と or でつなぐ書き方は英語で正しいので除く。
  const SUSPENDED_HYPHEN_NEXT = new Set(['and', 'or']);
  // 著者の欄の長さの上限。概要が 1 段落入ると 600 字を超えるので、その手前に置く。
  // 8 人の著者に所属とメールを並べると、300 字では足りない（authors-grid.pdf で 377 字。2026-12-07）。
  const MAX_AUTHORS_LENGTH = 500;
  // 概要が入り込んだとみなす文の語の数。所属（「University of London, United Kingdom」）は 8 語に届くこともあるが、
  // 大文字で始まる語が多いので、下の isSentenceLike で除く。
  const MIN_LEAKED_SENTENCE_WORDS = 8;
  // ヘッダーとフッターとみなす文字列の長さの下限（課題の決まり）。短いと、段落の書き出しの決まり文句と区別できない。
  const MIN_RUNNING_HEAD_LENGTH = 20;
  // 何個の段落に同じ文字列が出たらヘッダーとフッターとみなすか。2 個なら偶然に同じ書き出しの段落がありうる。
  const MIN_RUNNING_HEAD_REPEATS = 3;
  // 断片とみなす段落の長さの上限と、断片の割合の上限。本文の段落は 1 文（25 字以上）を含むのがふつうで、
  // 25 字未満で文の終わりの記号もない段落は、ページ番号、式の番号、別行数式の切れ端、段の継ぎ目の切れ端である。
  const MAX_FRAGMENT_LENGTH = 25;
  const MAX_FRAGMENT_RATIO = 0.15;
  // 断片が 2 個までなら割合を問わない。段落が数個の fixture では、1 個の断片で 15% を超え、散らばりを測れないため。
  const MIN_FRAGMENTS = 3;
  const MAX_REPORT = 10;
  const MATH = ' ⟨数式⟩ ';

  /** 数式を印に置き換え、空白を 1 つにまとめた文字列。KaTeX の文字列（MathML の注釈を含む）を数えないため。 */
  const textOf = (el: Element, drop = ''): string => {
    const clone = el.cloneNode(true);
    if (!(clone instanceof Element)) return '';
    for (const m of clone.querySelectorAll('.katex, .math-inline, .math-display, .math-frame')) m.replaceWith(MATH);
    if (drop !== '') for (const d of clone.querySelectorAll(drop)) d.remove();
    return (clone.textContent ?? '').replace(/\s+/g, ' ').trim();
  };
  const short = (s: string, n = 60): string => (s.length > n ? `${s.slice(0, n)}…` : s);
  /** 文字を含む語の過半が小文字で始まるか。英語の文は小文字の語が多く、ヘッダー、雑誌名、著者名、所属は大文字の語と数字が多い。 */
  const isSentenceLike = (s: string): boolean => {
    const words = s.split(/\s+/).filter((w) => /\p{L}/u.test(w));
    const lower = words.filter((w) => /^\p{Ll}/u.test(w)).length;
    return words.length > 0 && lower * 2 > words.length;
  };

  const article = document.querySelector(`[data-testid="${prefix}-article"]`);
  if (!(article instanceof HTMLElement)) throw new Error(`本文（${prefix}-article）が見つからない`);
  const paragraphs = [...article.querySelectorAll('[data-testid="viewer-paragraph"]')];

  // 1. 段落、キャプション、参考文献、概要の、つながらなかった行末のハイフン。
  const hyphenBreaks: string[] = [];
  const prose = [...paragraphs, ...article.querySelectorAll('figcaption, [data-testid="viewer-reference"]')];
  for (const el of prose) {
    const text = textOf(el);
    for (const m of text.matchAll(HYPHEN_BREAK)) {
      if (SUSPENDED_HYPHEN_NEXT.has(m[1] ?? '')) continue;
      const at = m.index;
      hyphenBreaks.push(`「${text.slice(Math.max(0, at - 15), at + m[0].length + 15)}」`);
    }
  }

  // 2. 上部と文書の頭の著者の欄に、概要や本文が入り込んでいないか。
  const frontMatter: string[] = [];
  for (const testId of [`${prefix}-authors`, `${prefix}-doc-authors`]) {
    const el = document.querySelector(`[data-testid="${testId}"]`);
    if (el === null) continue;
    const text = textOf(el);
    if (text.length > MAX_AUTHORS_LENGTH) {
      frontMatter.push(`${testId} が ${String(text.length)} 字（上限 ${String(MAX_AUTHORS_LENGTH)} 字）：「${short(text)}」`);
    }
    for (const m of text.matchAll(/[.!?]\s+(\p{Lu}[^.!?]*)/gu)) {
      const sentence = m[1] ?? '';
      const words = sentence.split(/\s+/).filter((w) => w !== '');
      if (words.length >= MIN_LEAKED_SENTENCE_WORDS && isSentenceLike(sentence)) {
        frontMatter.push(`${testId} に文が入り込んでいる：「${short(sentence)}」`);
      }
    }
  }

  // 3. 番号を除くと空か、数字と記号だけの見出しと目次の項目。
  const emptyHeadings: string[] = [];
  const meaningless = /^[\p{N}\p{P}\p{S}\s]*$/u;
  for (const h of article.querySelectorAll('[data-testid="viewer-heading"]')) {
    if (meaningless.test(textOf(h, '.heading-number'))) emptyHeadings.push(`見出し「${textOf(h)}」`);
  }
  for (const a of document.querySelectorAll(`[data-testid="${prefix}-toc"] .toc-link`)) {
    if (meaningless.test(textOf(a, '.toc-number'))) emptyHeadings.push(`目次「${textOf(a)}」`);
  }

  // 4. ヘッダーとフッターの入り込み。ページ番号が変わるので、数字を 0 に置き換えて比べる。
  // 文に見える文字列（isSentenceLike）は除く。fixture には同じ文の段落をわざと並べたもの（large、tables、twocol）があり、
  // ヘッダーとフッター（雑誌名、著者名、題名、ページ番号）は大文字で始まる語と数字が多いので、これで分けられる。
  const runningHeads: string[] = [];
  const texts = paragraphs.map((p) => textOf(p));
  const normalized = texts.map((t) => t.replace(/[0-9]/g, '0'));
  const wholeCounts = new Map<string, number>();
  for (const t of normalized) {
    if (t.length >= MIN_RUNNING_HEAD_LENGTH) wholeCounts.set(t, (wholeCounts.get(t) ?? 0) + 1);
  }
  for (const [t, n] of wholeCounts) {
    if (n >= MIN_RUNNING_HEAD_REPEATS && !isSentenceLike(t)) runningHeads.push(`段落の全体「${short(t)}」が ${String(n)} 回`);
  }
  /** 文字列の配列の、先頭から共通する部分を、語の切れ目までに縮めたもの。 */
  const commonPrefix = (items: string[]): string => {
    let n = Math.min(...items.map((s) => s.length));
    const first = items[0] ?? '';
    for (const s of items) {
      let i = 0;
      while (i < n && s[i] === first[i]) i += 1;
      n = i;
    }
    // 語の途中で切れたら、語の切れ目まで戻す（どれかの段落の全体なら、そのまま）。
    if (!items.some((s) => s.length === n) && items.some((s) => !/\s/.test(s[n] ?? ' '))) {
      n = first.lastIndexOf(' ', n);
    }
    return first.slice(0, Math.max(0, n)).trim();
  };
  const reverse = (s: string): string => [...s].reverse().join('');
  const seen = new Set<string>();
  for (const [side, keyed] of [
    ['書き出し', normalized],
    ['終わり', normalized.map(reverse)],
  ] as const) {
    const groups = new Map<string, string[]>();
    for (const t of keyed) {
      if (t.length < MIN_RUNNING_HEAD_LENGTH) continue;
      const key = t.slice(0, MIN_RUNNING_HEAD_LENGTH);
      groups.set(key, [...(groups.get(key) ?? []), t]);
    }
    for (const group of groups.values()) {
      if (group.length < MIN_RUNNING_HEAD_REPEATS) continue;
      const common = side === '書き出し' ? commonPrefix(group) : reverse(commonPrefix(group));
      if (common.length < MIN_RUNNING_HEAD_LENGTH || isSentenceLike(common) || seen.has(`${side}${common}`)) continue;
      seen.add(`${side}${common}`);
      runningHeads.push(`段落の${side}「${short(common)}」が ${String(group.length)} 個の段落`);
    }
  }

  // 5. 短い断片の段落の割合（項目、表、キャプションの中は除く）。
  const body = paragraphs.filter((p) => p.closest('li, table, figcaption, figure') === null);
  const fragments = body
    .map((p) => textOf(p))
    .filter((t) => t.length < MAX_FRAGMENT_LENGTH && !/[.!?:;。．！？：；]["'”’)\]）」]*$/u.test(t));
  const fragmented = fragments.length >= MIN_FRAGMENTS && fragments.length > body.length * MAX_FRAGMENT_RATIO;

  return {
    hyphenBreaks,
    frontMatter: frontMatter.slice(0, MAX_REPORT),
    emptyHeadings: emptyHeadings.slice(0, MAX_REPORT),
    runningHeads,
    fragments: fragmented ? fragments.map((f) => `「${f}」`) : [],
    fragmentParagraphs: body.length,
  };
}

/**
 * 変換を終えた viewer の本文の文字が崩れていないこと（行末のハイフン、著者の欄、見出し、ヘッダーとフッター、断片の段落）を確かめる。
 * 位置と大きさの検査（expectReadableLayout）が通っても、文字の並びが壊れていることがあるため。
 * 崩れは expect.soft で 1 つずつ記録し、各項目で先頭の 10 件を報告に出す。waitForConversion のあとに呼ぶ。
 */
export async function expectReadableText(page: Page, prefix: PagePrefix = 'viewer'): Promise<void> {
  const r = await page.evaluate(collectText, prefix);
  const top = (items: string[]): string[] => items.slice(0, 10);
  expect
    .soft(top(r.hyphenBreaks), `行末のハイフンでつながらなかった語が ${String(r.hyphenBreaks.length)} 個ある（先頭の 10 個）`)
    .toEqual([]);
  expect.soft(r.frontMatter, '著者の欄が長すぎるか、概要や本文の文が入り込んでいる').toEqual([]);
  expect.soft(r.emptyHeadings, '番号を除くと空か、数字と記号だけの見出しか目次の項目がある').toEqual([]);
  expect
    .soft(top(r.runningHeads), `ヘッダーかフッターとみられる文字列が本文の段落に ${String(r.runningHeads.length)} 種類ある（先頭の 10 種類）`)
    .toEqual([]);
  expect
    .soft(
      top(r.fragments),
      `段落 ${String(r.fragmentParagraphs)} 個のうち ${String(r.fragments.length)} 個が 25 字未満で文の終わりの記号のない断片で、15% を超える（先頭の 10 個）`,
    )
    .toEqual([]);
}
