// viewer と GitHub Pages の reader の間のメッセージの検査（ADR-0008「渡し方」「reader での検査」）。

import { describe, expect, it } from 'vitest';
import {
  MAX_READER_AUTHOR_NODES,
  MAX_READER_HTML_BYTES,
  MAX_READER_IMAGE_BYTES,
  MAX_READER_IMAGE_WIDTH,
  MAX_READER_META_BYTES,
  MAX_READER_TOTAL_BYTES,
  READER_URL,
  buildReaderUrl,
  isExtensionId,
  parseDocumentShownMessage,
  parseGetDocumentRequest,
  parseReaderDocumentResponse,
  parseReaderFragment,
  parseReaderToViewerMessage,
  type ReaderDocument,
} from '../src/shared/reader-messages.ts';
import type { PaperSizes } from '../src/shared/paper-sizes.ts';

const EXT = 'abcdefghijklmnopabcdefghijklmnop';
const KEY = '0123456789abcdef0123456789abcdef';

function b64(bytes: number[]): string {
  return Buffer.from(bytes).toString('base64');
}

const PNG = b64([0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a, 0, 0, 0, 13, 0x49, 0x48]);
/** PNG の先頭の形を持ち、base64 の文字数が chars（4 の倍数）の値。 */
function pngOfChars(chars: number): string {
  const head = PNG.slice(0, 12);
  return head + 'A'.repeat(chars - head.length);
}
const WEBP = b64([0x52, 0x49, 0x46, 0x46, 0, 0, 0, 0, 0x57, 0x45, 0x42, 0x50, 0x56, 0x50]);

function doc(overrides: Partial<ReaderDocument> = {}): ReaderDocument {
  return {
    title: 'A Paper',
    authors: 'Alice',
    authorRows: [{ cells: [{ lines: [{ bold: true, italic: false, mono: false, parts: [{ text: 'Alice', mark: false }, { text: '∗', mark: true }] }] }] }],
    lang: 'en',
    toc: [{ id: 'sec-1', level: 1, number: '1', text: 'Intro' }],
    html: '<p>text</p>',
    sizes: { body: 16.6, caption: 0.9, table: 0.8 },
    images: [
      { id: 'img-0', type: 'image/png', data: PNG, width: 300 },
      { id: 'img-1', type: 'image/webp', data: WEBP, width: 12.5 },
    ],
    ...overrides,
  };
}

describe('parseGetDocumentRequest', () => {
  it('小文字の 16 進 32 文字の鍵だけを通す', () => {
    expect(parseGetDocumentRequest({ type: 'getDocument', key: KEY })).toEqual({ type: 'getDocument', key: KEY });
    expect(parseGetDocumentRequest({ type: 'getDocument', key: KEY.toUpperCase() })).toBeNull();
    expect(parseGetDocumentRequest({ type: 'getDocument', key: KEY.slice(1) })).toBeNull();
    expect(parseGetDocumentRequest({ type: 'getDocument', key: 1 })).toBeNull();
  });

  it('型の違うメッセージ、余分なキー、配列、null を拒む', () => {
    expect(parseGetDocumentRequest({ type: 'other', key: KEY })).toBeNull();
    expect(parseGetDocumentRequest({ type: 'getDocument', key: KEY, extra: 1 })).toBeNull();
    expect(parseGetDocumentRequest([KEY])).toBeNull();
    expect(parseGetDocumentRequest(null)).toBeNull();
  });

  it('プロトタイプにある値をキーとみなさない', () => {
    const proto = { type: 'getDocument', key: KEY };
    expect(parseGetDocumentRequest(Object.create(proto) as unknown)).toBeNull();
  });
});

describe('parseDocumentShownMessage と parseReaderToViewerMessage（ADR-0010）', () => {
  it('type が documentShown で、鍵が小文字の 16 進 32 文字のときだけ通す', () => {
    expect(parseDocumentShownMessage({ type: 'documentShown', key: KEY })).toEqual({ type: 'documentShown', key: KEY });
    expect(parseDocumentShownMessage({ type: 'documentShown', key: KEY.toUpperCase() })).toBeNull();
    expect(parseDocumentShownMessage({ type: 'documentShown', key: KEY.slice(1) })).toBeNull();
    expect(parseDocumentShownMessage({ type: 'documentShown' })).toBeNull();
    expect(parseDocumentShownMessage({ type: 'getDocument', key: KEY })).toBeNull();
  });

  it('ほかのキーがあるか、オブジェクトでなければ null', () => {
    expect(parseDocumentShownMessage({ type: 'documentShown', key: KEY, extra: 1 })).toBeNull();
    expect(parseDocumentShownMessage('documentShown')).toBeNull();
    expect(parseDocumentShownMessage(null)).toBeNull();
  });

  it('getDocument と documentShown を見分け、どちらでもなければ null', () => {
    expect(parseReaderToViewerMessage({ type: 'getDocument', key: KEY })).toEqual({ type: 'getDocument', key: KEY });
    expect(parseReaderToViewerMessage({ type: 'documentShown', key: KEY })).toEqual({ type: 'documentShown', key: KEY });
    expect(parseReaderToViewerMessage({ type: 'document', key: KEY })).toBeNull();
  });
});

describe('parseReaderDocumentResponse', () => {
  it('形の合う中身と unavailable を通す', () => {
    expect(parseReaderDocumentResponse({ type: 'document', doc: doc() })).toEqual({ type: 'document', doc: doc() });
    expect(parseReaderDocumentResponse({ type: 'unavailable' })).toEqual({ type: 'unavailable' });
  });

  it('undefined と、型の違う応答を拒む', () => {
    expect(parseReaderDocumentResponse(undefined)).toBeNull();
    expect(parseReaderDocumentResponse({ type: 'unavailable', doc: doc() })).toBeNull();
    expect(parseReaderDocumentResponse({ type: 'document' })).toBeNull();
  });

  it('画像の id の形が違うか重なれば拒む', () => {
    for (const id of ['img-', 'img-12345', 'image-0', 'img-0 ']) {
      expect(parseReaderDocumentResponse({ type: 'document', doc: doc({ images: [{ id, type: 'image/png', data: PNG, width: 1 }] }) })).toBeNull();
    }
    const dup = [
      { id: 'img-0', type: 'image/png' as const, data: PNG, width: 1 },
      { id: 'img-0', type: 'image/png' as const, data: PNG, width: 1 },
    ];
    expect(parseReaderDocumentResponse({ type: 'document', doc: doc({ images: dup }) })).toBeNull();
  });

  it('許さない画像の型、base64 でない値、宣言した型と先頭のバイト列の合わない画像を拒む', () => {
    const bad = [
      { id: 'img-0', type: 'image/svg+xml', data: PNG, width: 1 },
      { id: 'img-0', type: 'image/png', data: 'not base64!', width: 1 },
      { id: 'img-0', type: 'image/png', data: WEBP, width: 1 },
      { id: 'img-0', type: 'image/webp', data: PNG, width: 1 },
    ];
    for (const image of bad) {
      expect(parseReaderDocumentResponse({ type: 'document', doc: { ...doc(), images: [image] } })).toBeNull();
    }
  });

  it('画像の表示の幅は、0 より大きく上限（4096 CSS px）以下の有限の数だけを通す', () => {
    const withWidth = (width: unknown): unknown => ({
      type: 'document',
      doc: { ...doc(), images: [{ id: 'img-0', type: 'image/png', data: PNG, width }] },
    });
    expect(parseReaderDocumentResponse(withWidth(MAX_READER_IMAGE_WIDTH))).not.toBeNull();
    expect(parseReaderDocumentResponse(withWidth(0.5))).not.toBeNull();
    for (const width of [0, -1, MAX_READER_IMAGE_WIDTH + 0.5, Number.NaN, Number.POSITIVE_INFINITY, '300', null]) {
      expect(parseReaderDocumentResponse(withWidth(width)), String(width)).toBeNull();
    }
    const noWidth = { id: 'img-0', type: 'image/png', data: PNG };
    expect(parseReaderDocumentResponse({ type: 'document', doc: { ...doc(), images: [noWidth] } })).toBeNull();
  });

  it('字の大きさ（sizes）が範囲の外なら拒む（設計書 9 章「字と図の大きさ」）', () => {
    expect(parseReaderDocumentResponse({ type: 'document', doc: doc({ sizes: { body: 30, caption: 0.9, table: 0.8 } }) })).toBeNull();
    expect(parseReaderDocumentResponse({ type: 'document', doc: doc({ sizes: null as unknown as PaperSizes }) })).toBeNull();
  });

  it('sizes を送らない前の版の拡張からの中身は、これまでの字の大きさ（16 px と 0.9375 と 0.875）で受け取る', () => {
    const { sizes: _, ...withoutSizes } = doc();
    expect(parseReaderDocumentResponse({ type: 'document', doc: withoutSizes })).toEqual({
      type: 'document',
      doc: { ...withoutSizes, sizes: { body: 16, caption: 0.9375, table: 0.875 } },
    });
  });

  it('言語の形が違えば拒む', () => {
    for (const lang of ['', 'EN', 'en_US', 'en-US', 'e', '"><script>']) {
      expect(parseReaderDocumentResponse({ type: 'document', doc: doc({ lang }) })).toBeNull();
    }
    expect(parseReaderDocumentResponse({ type: 'document', doc: doc({ lang: 'ja' }) })).not.toBeNull();
  });

  it('目次の ID の形と深さが違えば拒む', () => {
    expect(parseReaderDocumentResponse({ type: 'document', doc: doc({ toc: [{ id: 'fig-1', level: 1, number: '', text: '' }] }) })).toBeNull();
    expect(parseReaderDocumentResponse({ type: 'document', doc: doc({ toc: [{ id: 'sec-1', level: 0, number: '', text: '' }] }) })).toBeNull();
    expect(parseReaderDocumentResponse({ type: 'document', doc: doc({ toc: [{ id: 'sec-1', level: 1.5, number: '', text: '' }] }) })).toBeNull();
  });

  it('上限の内で最大の大きさの画像は通す', () => {
    const data = pngOfChars(Math.floor(MAX_READER_IMAGE_BYTES / 3) * 4);
    expect(parseReaderDocumentResponse({ type: 'document', doc: doc({ images: [{ id: 'img-0', type: 'image/png', data, width: 1 }] }) })).not.toBeNull();
  });

  it('HTML、画像 1 枚、合計の上限を超えれば拒む', () => {
    expect(parseReaderDocumentResponse({ type: 'document', doc: doc({ html: 'a'.repeat(MAX_READER_HTML_BYTES + 1) }) })).toBeNull();
    // 1 文字 3 バイトの文字は、文字数が上限の内でもバイト数で超える。
    expect(
      parseReaderDocumentResponse({ type: 'document', doc: doc({ html: 'あ'.repeat(MAX_READER_HTML_BYTES / 3 + 1) }) }),
    ).toBeNull();
    const big = pngOfChars(Math.ceil((MAX_READER_IMAGE_BYTES + 1) / 3) * 4);
    expect(parseReaderDocumentResponse({ type: 'document', doc: doc({ images: [{ id: 'img-0', type: 'image/png', data: big, width: 1 }] }) })).toBeNull();
    // 1 枚は上限の内でも、base64 の文字数の和が合計の上限を超える。
    const part = pngOfChars(Math.floor(MAX_READER_IMAGE_BYTES / 3) * 4);
    const count = Math.ceil(MAX_READER_TOTAL_BYTES / part.length);
    const images = Array.from({ length: count }, (_, i) => ({ id: `img-${String(i)}`, type: 'image/png' as const, data: part, width: 1 }));
    expect(parseReaderDocumentResponse({ type: 'document', doc: doc({ images: images.slice(0, count - 1) }) })).not.toBeNull();
    expect(parseReaderDocumentResponse({ type: 'document', doc: doc({ images }) })).toBeNull();
  });

  it('題名、著者、目次の文字列の合計が上限を超えれば拒む', () => {
    const half = 'a'.repeat(MAX_READER_META_BYTES / 2);
    expect(parseReaderDocumentResponse({ type: 'document', doc: doc({ title: half, authors: half, toc: [], authorRows: [] }) })).not.toBeNull();
    // 題名と著者は上限の内でも、目次の文字列を足すと超える。
    expect(parseReaderDocumentResponse({ type: 'document', doc: doc({ title: half, authors: half, authorRows: [] }) })).toBeNull();
  });
});

describe('parseReaderDocumentResponse の著者の欄の格子（authorRows）', () => {
  type Line = ReaderDocument['authorRows'][number]['cells'][number]['lines'][number];
  const line = (over: Record<string, unknown> = {}): Line =>
    ({ bold: false, italic: false, mono: false, parts: [{ text: 'a', mark: false }], ...over }) as Line;
  const withLines = (lines: Line[]) => doc({ authorRows: [{ cells: [{ lines }] }] });
  const ok = (d: ReaderDocument) => parseReaderDocumentResponse({ type: 'document', doc: d }) !== null;

  it('段、セル、行、部分の形が合えば、そのままの形で受け取る', () => {
    const d = doc();
    expect(parseReaderDocumentResponse({ type: 'document', doc: d })).toEqual({ type: 'document', doc: d });
  });

  it('余分なキー、真偽値でない書体と記号、文字列でない text を拒む', () => {
    expect(ok(withLines([line({ extra: 1 })]))).toBe(false);
    expect(ok(withLines([line({ bold: 1 })]))).toBe(false);
    expect(ok(withLines([line({ mono: 'yes' })]))).toBe(false);
    expect(ok(withLines([line({ parts: [{ text: 1, mark: false }] })]))).toBe(false);
    expect(ok(withLines([line({ parts: [{ text: 'a', mark: 'no' }] })]))).toBe(false);
    expect(ok(withLines([line({ parts: [{ text: 'a', mark: false, x: 1 }] })]))).toBe(false);
    expect(ok(doc({ authorRows: [{ cells: [{ lines: [], x: 1 }] }] as unknown as ReaderDocument['authorRows'] }))).toBe(false);
    expect(ok(doc({ authorRows: [{ cells: 'a' }] as unknown as ReaderDocument['authorRows'] }))).toBe(false);
    expect(ok(doc({ authorRows: {} as unknown as ReaderDocument['authorRows'] }))).toBe(false);
  });

  it('段、セル、行、部分の数の合計が上限を超えれば拒む', () => {
    // 段 1、セル 1、行 n、部分 n：合計 2 + 2n。
    const n = (MAX_READER_AUTHOR_NODES - 2) / 2;
    expect(ok(withLines(Array.from({ length: n }, () => line())))).toBe(true);
    expect(ok(withLines(Array.from({ length: n + 1 }, () => line())))).toBe(false);
  });

  it('部分の文字列を、題名、著者、目次と合わせた文字列の上限に数える', () => {
    const half = 'a'.repeat(MAX_READER_META_BYTES / 2);
    expect(ok(doc({ title: half, authors: '', toc: [], authorRows: [] }))).toBe(true);
    const rows = (text: string) => [{ cells: [{ lines: [line({ parts: [{ text, mark: false }] })] }] }];
    expect(ok(doc({ title: half, authors: '', toc: [], authorRows: rows(half) }))).toBe(true);
    expect(ok(doc({ title: half, authors: '', toc: [], authorRows: rows(`${half}a`) }))).toBe(false);
  });

  it('authorRows を送らない前の版の拡張からの中身は、空の格子として受け取る', () => {
    const { authorRows: _, ...without } = doc();
    expect(parseReaderDocumentResponse({ type: 'document', doc: without })).toEqual({
      type: 'document',
      doc: { ...without, authorRows: [] },
    });
  });
});

describe('parseReaderFragment と buildReaderUrl', () => {
  it('作った URL のフラグメントを読み戻せる', () => {
    const url = new URL(buildReaderUrl(EXT, KEY));
    expect(url.href.startsWith(READER_URL)).toBe(true);
    expect(parseReaderFragment(url.hash)).toEqual({ ext: EXT, key: KEY });
  });

  it('余分な項目、重なった項目、形の違う ID と鍵を拒む', () => {
    expect(parseReaderFragment(`#ext=${EXT}&key=${KEY}&x=1`)).toBeNull();
    expect(parseReaderFragment(`#ext=${EXT}&key=${KEY}&key=${KEY}`)).toBeNull();
    expect(parseReaderFragment(`#ext=${EXT.toUpperCase()}&key=${KEY}`)).toBeNull();
    expect(parseReaderFragment(`#ext=${EXT}&key=${KEY}0`)).toBeNull();
    expect(parseReaderFragment('')).toBeNull();
  });

  it('拡張の ID は a〜p の 32 文字だけ', () => {
    expect(isExtensionId(EXT)).toBe(true);
    expect(isExtensionId('q'.repeat(32))).toBe(false);
    expect(isExtensionId('a'.repeat(31))).toBe(false);
  });

  it('形の違う ID か鍵では URL を作らない', () => {
    expect(() => buildReaderUrl('x', KEY)).toThrow();
    expect(() => buildReaderUrl(EXT, 'x')).toThrow();
  });
});
