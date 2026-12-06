// viewer と抽出 Worker の間のメッセージの検査（設計書 6 章「viewer と抽出 Worker」、14 章「安全性」）。

import { describe, expect, it } from 'vitest';
import { ExtractBuilder } from '../src/extract/pack.ts';
import { MathClass } from '../src/shared/layout.ts';
import { isExtractedChunk, parseWorkerRequest, parseWorkerResponse } from '../src/shared/messages.ts';

const ORIGIN = 'chrome-extension://abc';
const RESOURCES = {
  cMapUrl: `${ORIGIN}/pdfjs/cmaps/`,
  standardFontDataUrl: `${ORIGIN}/pdfjs/standard_fonts/`,
  wasmUrl: `${ORIGIN}/pdfjs/wasm/`,
  workerSrc: `${ORIGIN}/pdfjs/pdf.worker.mjs`,
};

function extracted() {
  const b = new ExtractBuilder();
  const font = b.addFont('CMR10', 0, MathClass.None);
  b.beginPage(0, 38080, 53888);
  b.addGlyph({ text: 'a', x: 0, y: 0, w: 320, h: 448, depth: 128, fontId: font, size: 640 });
  b.endPage();
  return b.build();
}

describe('parseWorkerRequest（セキュリティ）', () => {
  it('extract を受け取る', () => {
    const pdf = new ArrayBuffer(8);
    expect(parseWorkerRequest({ type: 'extract', pdf, resources: RESOURCES }, ORIGIN)).toEqual({
      type: 'extract',
      pdf,
      resources: RESOURCES,
    });
  });

  it('資源の URL のオリジンが自分と違う extract を捨てる', () => {
    const resources = { ...RESOURCES, workerSrc: 'https://evil.example/pdf.worker.mjs' };
    expect(parseWorkerRequest({ type: 'extract', pdf: new ArrayBuffer(8), resources }, ORIGIN)).toBeNull();
  });

  it('資源の URL に認証情報、クエリ文字列、フラグメントがある extract を捨てる', () => {
    for (const cMapUrl of [
      'chrome-extension://u:p@abc/pdfjs/cmaps/',
      `${ORIGIN}/pdfjs/cmaps/?x=/`,
      `${ORIGIN}/pdfjs/cmaps/#/`,
      `${ORIGIN}/pdfjs/cmaps/?`,
      `${ORIGIN}/pdfjs/cmaps/#`,
    ]) {
      const resources = { ...RESOURCES, cMapUrl };
      expect(parseWorkerRequest({ type: 'extract', pdf: new ArrayBuffer(8), resources }, ORIGIN)).toBeNull();
    }
  });

  it('許可リストにない type を捨てる', () => {
    expect(parseWorkerRequest({ type: 'eval', code: '1' }, ORIGIN)).toBeNull();
    expect(parseWorkerRequest('extract', ORIGIN)).toBeNull();
  });

  it('描く画素数が上限の 4096 px を超える renderRegion を捨てる', () => {
    const base = {
      type: 'renderRegion',
      requestId: 1,
      kind: 'figure',
      index: 0,
      page: 0,
      rect: { x: 0, y: 0, w: 64, h: 64 },
      width: 4096,
      height: 10,
    };
    expect(parseWorkerRequest(base, ORIGIN)).not.toBeNull();
    expect(parseWorkerRequest({ ...base, width: 4097 }, ORIGIN)).toBeNull();
  });
});

describe('parseWorkerResponse（セキュリティ）', () => {
  it('形の正しい extracted を受け取る', () => {
    const data = extracted();
    expect(parseWorkerResponse({ type: 'extracted', data }, new Set())).toEqual({ type: 'extracted', data });
  });

  it('区切りの数が文字列の数と合わない extracted を捨てる', () => {
    const data = { ...extracted(), offsets: new Int32Array([0, 1]) };
    expect(parseWorkerResponse({ type: 'extracted', data }, new Set())).toBeNull();
  });

  it('送っていない要求の ID を持つ regionRendered を捨てる', () => {
    const blob = new Blob([new Uint8Array(4)], { type: 'image/webp' });
    const message = { type: 'regionRendered', requestId: 7, kind: 'figure', index: 0, blob };
    expect(parseWorkerResponse(message, new Set([7]))).not.toBeNull();
    expect(parseWorkerResponse(message, new Set([8]))).toBeNull();
  });

  it('type が image/webp でも image/png でもない Blob の regionRendered を捨てる', () => {
    for (const type of ['image/svg+xml', 'text/html', '']) {
      const blob = new Blob(['<svg/>'], { type });
      expect(
        parseWorkerResponse({ type: 'regionRendered', requestId: 1, kind: 'figure', index: 0, blob }, new Set([1])),
      ).toBeNull();
    }
  });

  it('render の failed は送った renderRegion の要求の ID を持つときだけ受け取り、ほかの failed は renderRegion の要求の ID を持てない', () => {
    expect(parseWorkerResponse({ type: 'failed', kind: 'render', requestId: 3 }, new Set([3]))).toEqual({
      type: 'failed',
      kind: 'render',
      requestId: 3,
    });
    expect(parseWorkerResponse({ type: 'failed', kind: 'render' }, new Set([3]))).toBeNull();
    expect(parseWorkerResponse({ type: 'failed', kind: 'parse', requestId: 3 }, new Set([3]))).toBeNull();
  });

  it('上限の項目と値のない limit の failed を捨てる', () => {
    expect(parseWorkerResponse({ type: 'failed', kind: 'limit' }, new Set())).toBeNull();
    expect(
      parseWorkerResponse({ type: 'failed', kind: 'limit', limitItem: 'pages', limit: 500 }, new Set()),
    ).toEqual({ type: 'failed', kind: 'limit', limitItem: 'pages', limit: 500 });
  });
});

describe('parseWorkerResponse の progress（セキュリティ）', () => {
  it('処理し終えたページの数とページの数を持つ progress を受け取る', () => {
    expect(parseWorkerResponse({ type: 'progress', done: 0, total: 1 }, new Set())).toEqual({
      type: 'progress',
      done: 0,
      total: 1,
    });
    expect(parseWorkerResponse({ type: 'progress', done: 500, total: 500 }, new Set())).toEqual({
      type: 'progress',
      done: 500,
      total: 500,
    });
  });

  it('done か total が 0 以上の安全な整数でない progress を捨てる', () => {
    for (const [done, total] of [
      [1.5, 3],
      [1, 2.5],
      [-1, 3],
      ['1', 3],
      [1, '3'],
      [Number.NaN, 3],
      [1, Number.POSITIVE_INFINITY],
      [undefined, 3],
    ]) {
      expect(parseWorkerResponse({ type: 'progress', done, total }, new Set())).toBeNull();
    }
  });

  it('done が total を超える progress を捨てる', () => {
    expect(parseWorkerResponse({ type: 'progress', done: 4, total: 3 }, new Set())).toBeNull();
  });

  it('total が 0 か、ページの数の上限の 500 を超える progress を捨てる', () => {
    expect(parseWorkerResponse({ type: 'progress', done: 0, total: 0 }, new Set())).toBeNull();
    expect(parseWorkerResponse({ type: 'progress', done: 1, total: 501 }, new Set())).toBeNull();
  });

  it('type、done、total のほかのキーを持つ progress を捨てる', () => {
    expect(parseWorkerResponse({ type: 'progress', done: 1, total: 3, html: '<img>' }, new Set())).toBeNull();
  });
});

/** ページの番号 start から pages ページぶんの、かたまりの中で閉じた受け渡しの型（ページごとに字形 1 つと画像 1 つ）。 */
function chunk(start: number, pages: number) {
  const b = new ExtractBuilder();
  const font = b.addFont('CMR10', 0, MathClass.None);
  for (let p = start; p < start + pages; p += 1) {
    b.beginPage(p, 38080, 53888);
    b.addGlyph({ text: 'a', x: 0, y: 0, w: 320, h: 448, depth: 128, fontId: font, size: 640 });
    b.addImage({ id: b.imageCount(), x: 0, y: 0, w: 64, h: 64, pixelWidth: 10, pixelHeight: 10 });
    b.endPage();
  }
  return b.build();
}

describe('ページごとの抽出のメッセージ（セキュリティ）', () => {
  it('load は extract と同じく PDF と同じオリジンの資源の URL を持つときだけ受け取る', () => {
    const pdf = new ArrayBuffer(8);
    expect(parseWorkerRequest({ type: 'load', pdf, resources: RESOURCES }, ORIGIN)).toEqual({
      type: 'load',
      pdf,
      resources: RESOURCES,
    });
    const resources = { ...RESOURCES, workerSrc: 'https://evil.example/pdf.worker.mjs' };
    expect(parseWorkerRequest({ type: 'load', pdf, resources }, ORIGIN)).toBeNull();
    expect(parseWorkerRequest({ type: 'load', pdf: new ArrayBuffer(0), resources: RESOURCES }, ORIGIN)).toBeNull();
  });

  it('extractPages は整数で 0 ≤ start < end ≤ ページ数の上限のときだけ受け取る', () => {
    expect(parseWorkerRequest({ type: 'extractPages', requestId: 1, start: 0, end: 4 }, ORIGIN)).toEqual({
      type: 'extractPages',
      requestId: 1,
      start: 0,
      end: 4,
    });
    for (const [start, end] of [
      [4, 4],
      [5, 4],
      [-1, 4],
      [0.5, 4],
      [0, 501],
      [0, '4'],
    ]) {
      expect(parseWorkerRequest({ type: 'extractPages', requestId: 1, start, end }, ORIGIN)).toBeNull();
    }
    expect(parseWorkerRequest({ type: 'extractPages', requestId: -1, start: 0, end: 1 }, ORIGIN)).toBeNull();
  });

  it('limitPages は要求の ID が整数で、終わりが 1 以上ページ数の上限以下のときだけ受け取る（ADR-0022）', () => {
    expect(parseWorkerRequest({ type: 'limitPages', requestId: 3, end: 7 }, ORIGIN)).toEqual({
      type: 'limitPages',
      requestId: 3,
      end: 7,
    });
    for (const end of [0, -1, 1.5, 501, '7', undefined]) {
      expect(parseWorkerRequest({ type: 'limitPages', requestId: 3, end }, ORIGIN)).toBeNull();
    }
    expect(parseWorkerRequest({ type: 'limitPages', requestId: -1, end: 7 }, ORIGIN)).toBeNull();
  });

  it('pagesLimited は送った extractPages の要求の ID で、縮めた終わりが範囲の始まりより後で終わり以下のときだけ受け取る（ADR-0022）', () => {
    const pending = new Map([[7, { start: 4, end: 12 }]]);
    expect(parseWorkerResponse({ type: 'pagesLimited', requestId: 7, end: 8 }, new Set(), pending)).toEqual({
      type: 'pagesLimited',
      requestId: 7,
      end: 8,
    });
    expect(parseWorkerResponse({ type: 'pagesLimited', requestId: 7, end: 12 }, new Set(), pending)).not.toBeNull();
    expect(parseWorkerResponse({ type: 'pagesLimited', requestId: 7, end: 5 }, new Set(), pending)).not.toBeNull();
    // 範囲の外、ページを残さない、ID が違う、renderRegion の要求の ID である、整数でない
    for (const end of [13, 4, 3, 8.5, '8']) {
      expect(parseWorkerResponse({ type: 'pagesLimited', requestId: 7, end }, new Set(), pending)).toBeNull();
    }
    expect(parseWorkerResponse({ type: 'pagesLimited', requestId: 8, end: 8 }, new Set(), pending)).toBeNull();
    expect(parseWorkerResponse({ type: 'pagesLimited', requestId: 7, end: 8 }, new Set([7]))).toBeNull();
  });

  it('loaded はページの数が 0 以上でページ数の上限以下のときだけ受け取る', () => {
    expect(parseWorkerResponse({ type: 'loaded', numPages: 57 }, new Set())).toEqual({ type: 'loaded', numPages: 57 });
    expect(parseWorkerResponse({ type: 'loaded', numPages: 0 }, new Set())).toEqual({ type: 'loaded', numPages: 0 });
    for (const numPages of [501, -1, 1.5, '3', undefined]) {
      expect(parseWorkerResponse({ type: 'loaded', numPages }, new Set())).toBeNull();
    }
  });

  it('pagesExtracted は送った extractPages の要求の ID と範囲に合うかたまりだけを受け取る', () => {
    const pending = new Map([[7, { start: 4, end: 6 }]]);
    const data = chunk(4, 2);
    expect(parseWorkerResponse({ type: 'pagesExtracted', requestId: 7, data }, new Set(), pending)).toEqual({
      type: 'pagesExtracted',
      requestId: 7,
      data,
    });
    // 要求の ID が違う、renderRegion の要求の ID である、範囲が違う
    expect(parseWorkerResponse({ type: 'pagesExtracted', requestId: 8, data }, new Set(), pending)).toBeNull();
    expect(parseWorkerResponse({ type: 'pagesExtracted', requestId: 7, data }, new Set([7]))).toBeNull();
    expect(
      parseWorkerResponse({ type: 'pagesExtracted', requestId: 7, data: chunk(4, 3) }, new Set(), pending),
    ).toBeNull();
    expect(
      parseWorkerResponse({ type: 'pagesExtracted', requestId: 7, data: chunk(5, 2) }, new Set(), pending),
    ).toBeNull();
  });

  it('始まりの位置、ImageRef の id、Font の id、文字列の区切りがかたまりの中で閉じていないかたまりを捨てる', () => {
    const range = { start: 0, end: 2 };
    expect(isExtractedChunk(chunk(0, 2), range)).toBe(true);
    const shiftedStart = chunk(0, 2);
    shiftedStart.pages[12 + 4] = 2; // 2 ページ目の GLYPH_START を、全体の通し位置のようにずらす
    expect(isExtractedChunk(shiftedStart, range)).toBe(false);
    const imageId = chunk(0, 2);
    imageId.images[7] = 5; // 2 つ目の ImageRef の id
    expect(isExtractedChunk(imageId, range)).toBe(false);
    const fontId = chunk(0, 2);
    fontId.glyphs[5] = 1; // Font は 1 つだけ
    expect(isExtractedChunk(fontId, range)).toBe(false);
    const offsets = chunk(0, 2);
    offsets.offsets[1] = 100;
    expect(isExtractedChunk(offsets, range)).toBe(false);
  });

  it('extractPages の failed（parse と limit）は送った extractPages の要求の ID を持つときだけ受け取り、password は持てない', () => {
    const pending = new Map([[7, { start: 0, end: 4 }]]);
    expect(parseWorkerResponse({ type: 'failed', kind: 'parse', requestId: 7 }, new Set(), pending)).toEqual({
      type: 'failed',
      kind: 'parse',
      requestId: 7,
    });
    expect(
      parseWorkerResponse(
        { type: 'failed', kind: 'limit', limitItem: 'operators', limit: 1_000_000, requestId: 7 },
        new Set(),
        pending,
      ),
    ).toEqual({ type: 'failed', kind: 'limit', limitItem: 'operators', limit: 1_000_000, requestId: 7 });
    expect(parseWorkerResponse({ type: 'failed', kind: 'parse', requestId: 8 }, new Set(), pending)).toBeNull();
    expect(parseWorkerResponse({ type: 'failed', kind: 'password', requestId: 7 }, new Set(), pending)).toBeNull();
    expect(parseWorkerResponse({ type: 'failed', kind: 'render', requestId: 7 }, new Set(), pending)).toBeNull();
  });
});
