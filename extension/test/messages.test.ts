// viewer と抽出 Worker の間のメッセージの検査（設計書 6 章「viewer と抽出 Worker」、14 章「安全性」）。

import { describe, expect, it } from 'vitest';
import { ExtractBuilder } from '../src/extract/pack.ts';
import { MathClass } from '../src/shared/layout.ts';
import { parseWorkerRequest, parseWorkerResponse } from '../src/shared/messages.ts';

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

  it('render の failed は送った要求の ID を持つときだけ受け取り、ほかの failed は要求の ID を持てない', () => {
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
