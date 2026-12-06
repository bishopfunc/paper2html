// @vitest-environment jsdom
// 「Web ページとして開く」で reader に渡す中身の組み立て（ADR-0008、渡す形は shared/reader-messages.ts の先頭）。

import { describe, expect, it, vi } from 'vitest';
import { buildReaderDocument, detectLang, toBase64 } from '../src/viewer/export-reader.ts';
import type { RenderedRegion } from '../src/viewer/regions.ts';
import {
  MAX_READER_IMAGE_BYTES,
  MAX_READER_IMAGE_WIDTH,
  MAX_READER_IMAGES,
  MAX_READER_TOTAL_BYTES,
  parseReaderDocumentResponse,
} from '../src/shared/reader-messages.ts';
import { buildReaderView } from '../../site/reader/render.ts';
import { fakeMath, fakeOutput } from './viewer-fake-output.ts';

const PNG_BYTES = [0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a, 0, 0, 0, 13, 0x49, 0x48, 0x44, 0x52];
const WEBP_BYTES = [0x52, 0x49, 0x46, 0x46, 8, 0, 0, 0, 0x57, 0x45, 0x42, 0x50, 0x56, 0x50, 0x38, 0x20];

function png(): Blob {
  return new Blob([new Uint8Array(PNG_BYTES)], { type: 'image/png' });
}
function webp(): Blob {
  return new Blob([new Uint8Array(WEBP_BYTES)], { type: 'image/webp' });
}

const REGIONS: RenderedRegion[] = [
  { kind: 'figure', index: 0, blob: png(), displayWidth: 600 },
  { kind: 'figure', index: 1, blob: null, displayWidth: 300 },
  { kind: 'math', index: 1, blob: webp(), displayWidth: 42.5 },
];

/**
 * size バイトとして振る舞う PNG の Blob の偽物。上限の近くの大きさを、実際にそのバイト数を確保せずに試すため。
 * 読み込んだときは PNG の先頭だけを返し、arrayBuffer が呼ばれたかを確かめられるようにする。
 */
function sizedPng(size: number): Blob & { arrayBuffer: ReturnType<typeof vi.fn> } {
  const arrayBuffer = vi.fn(() => Promise.resolve(new Uint8Array(PNG_BYTES).buffer));
  return { size, type: 'image/png', arrayBuffer } as unknown as Blob & { arrayBuffer: ReturnType<typeof vi.fn> };
}

function parse(html: string): HTMLElement {
  const box = document.createElement('div');
  box.innerHTML = html;
  return box;
}

describe('buildReaderDocument', () => {
  it('KaTeX で描けた数式には data-tex を足し、子を持たせない', async () => {
    const result = await buildReaderDocument(fakeOutput(), REGIONS, document);
    if (!result.ok) throw new Error(result.reason);
    const box = parse(result.doc.html);
    const inline = box.querySelector('[data-math="0"]');
    const display = box.querySelector('[data-math="2"]');
    expect(inline?.getAttribute('data-tex')).toBe('x = 1');
    expect(inline?.childNodes.length).toBe(0);
    expect(display?.getAttribute('data-tex')).toBe('a^2 + b^2 \\ge 2ab');
    expect(box.querySelector('.katex')).toBeNull();
    expect(box.querySelector('button')).toBeNull();
  });

  it('描いた図と画像にした数式は、src のない <img data-reader-image alt> にし、画像を base64 で渡す', async () => {
    const result = await buildReaderDocument(fakeOutput(), REGIONS, document);
    if (!result.ok) throw new Error(result.reason);
    const box = parse(result.doc.html);
    const math = box.querySelector('[data-math="1"] > img');
    const figure = box.querySelector('[data-figure="0"] > img');
    expect(math?.getAttribute('data-reader-image')).toBe('img-0');
    expect(math?.getAttribute('alt')).toBe('数式');
    expect(figure?.getAttribute('data-reader-image')).toBe('img-1');
    expect(figure?.getAttribute('alt')).toBe('Figure 1: caption');
    for (const img of box.querySelectorAll('img')) {
      expect([...img.attributes].map((a) => a.name).sort()).toEqual(['alt', 'data-reader-image']);
    }
    expect(box.querySelector('[data-math="1"]')?.hasAttribute('data-tex')).toBe(false);
    expect(result.doc.images).toEqual([
      { id: 'img-0', type: 'image/webp', data: toBase64(new Uint8Array(WEBP_BYTES)), width: 42.5 },
      { id: 'img-1', type: 'image/png', data: toBase64(new Uint8Array(PNG_BYTES)), width: 600 },
    ]);
  });

  it('画像の表示の幅は、描いたときの表示の幅にし、上限（4096 CSS px）を超えれば上限に縮める', async () => {
    const regions: RenderedRegion[] = [
      { kind: 'figure', index: 0, blob: png(), displayWidth: MAX_READER_IMAGE_WIDTH + 100 },
      { kind: 'math', index: 1, blob: webp(), displayWidth: 42.5 },
    ];
    const result = await buildReaderDocument(fakeOutput(), regions, document);
    if (!result.ok) throw new Error(result.reason);
    expect(result.doc.images.map((i) => i.width)).toEqual([42.5, MAX_READER_IMAGE_WIDTH]);
  });

  it('表示の幅の分からない画像は渡さず、失敗の文言にする', async () => {
    const regions: RenderedRegion[] = [{ kind: 'figure', index: 0, blob: png(), displayWidth: null }];
    const result = await buildReaderDocument(fakeOutput(), regions, document);
    if (!result.ok) throw new Error(result.reason);
    expect(result.doc.images).toEqual([]);
    expect(parse(result.doc.html).querySelector('[data-figure="0"]')?.textContent).toBe('図を描けませんでした。');
  });

  it('描けなかった図の枠には、失敗の文言を文字だけで入れる', async () => {
    const result = await buildReaderDocument(fakeOutput(), REGIONS, document);
    if (!result.ok) throw new Error(result.reason);
    const frame = parse(result.doc.html).querySelector('[data-figure="1"]');
    expect(frame?.textContent).toBe('表を描けませんでした。');
    expect(frame?.children.length).toBe(0);
  });

  it('型が許されないか、宣言した型と中身が合わない画像は渡さない', async () => {
    const regions: RenderedRegion[] = [
      { kind: 'figure', index: 0, blob: new Blob([new Uint8Array(PNG_BYTES)], { type: 'image/svg+xml' }), displayWidth: 300 },
      { kind: 'figure', index: 1, blob: new Blob([new Uint8Array(WEBP_BYTES)], { type: 'image/png' }), displayWidth: 300 },
    ];
    const result = await buildReaderDocument(fakeOutput(), regions, document);
    if (!result.ok) throw new Error(result.reason);
    expect(result.doc.images).toEqual([]);
    expect(parse(result.doc.html).querySelector('[data-figure="0"]')?.textContent).toBe('図を描けませんでした。');
  });

  it('題名、著者、目次をそのまま渡し、目次の深さは 1〜3 にそろえ、ID の形の違う項目を除く', async () => {
    const authorRows = [{ cells: [{ lines: [{ bold: true, italic: false, mono: false, parts: [{ text: 'Alice', mark: false }] }] }] }];
    const output = fakeOutput({
      authorRows,
      toc: [
        { id: 'sec-1', level: 1, number: '1', text: 'Intro' },
        { id: 'sec-1-1-1-1', level: 5, number: '1.1.1.1', text: 'Deep' },
        { id: 'bad id', level: 1, number: '', text: 'x' },
      ],
    });
    const result = await buildReaderDocument(output, REGIONS, document);
    if (!result.ok) throw new Error(result.reason);
    expect(result.doc.title).toBe('A Fake Paper');
    expect(result.doc.authors).toBe('Alice Example, Bob Example');
    expect(result.doc.authorRows).toEqual(authorRows);
    expect(result.doc.toc).toEqual([
      { id: 'sec-1', level: 1, number: '1', text: 'Intro' },
      { id: 'sec-1-1-1-1', level: 3, number: '1.1.1.1', text: 'Deep' },
    ]);
  });

  it('コアの html が許可リストを通らなければ渡さない', async () => {
    const result = await buildReaderDocument(fakeOutput({ html: '<script>x</script>' }), [], document);
    expect(result).toEqual({ ok: false, reason: 'invalid-html' });
  });

  it('1 枚が上限（8 MB）を超える画像があれば、失敗の文言にせず too-large にし、読み込まない', async () => {
    const big = sizedPng(MAX_READER_IMAGE_BYTES + 1);
    const result = await buildReaderDocument(fakeOutput(), [{ kind: 'figure', index: 0, blob: big, displayWidth: 300 }], document);
    expect(result).toEqual({ ok: false, reason: 'too-large' });
    expect(big.arrayBuffer).not.toHaveBeenCalled();
  });

  it('画像の数が上限（1000 枚）を超えれば too-large', async () => {
    const count = MAX_READER_IMAGES + 1;
    const html = Array.from({ length: count }, (_, i) => `<p><span class="math-inline" data-math="${String(i)}"></span></p>`).join('');
    const output = fakeOutput({ html, math: Array.from({ length: count }, (_, i) => fakeMath(i, null, false)), figures: [] });
    const regions: RenderedRegion[] = Array.from({ length: count }, (_, i) => ({ kind: 'math', index: i, blob: png(), displayWidth: 40 }));
    expect(await buildReaderDocument(output, regions, document)).toEqual({ ok: false, reason: 'too-large' });
    // ちょうど上限の数なら渡す。
    const atLimit = await buildReaderDocument(output, regions.slice(0, MAX_READER_IMAGES), document);
    expect(atLimit.ok && atLimit.doc.images.length).toBe(MAX_READER_IMAGES);
  });

  it('画像の base64 の合計が上限（40 MB）を超えた時点で止め、残りの画像を読み込まずに too-large にする', async () => {
    // 1 枚は上限ちょうどの 8 MB。base64 にすると約 10.7 MB なので、4 枚目で合計の上限を超える。
    const blobs = Array.from({ length: 6 }, () => sizedPng(MAX_READER_IMAGE_BYTES));
    const perImage = Math.ceil(MAX_READER_IMAGE_BYTES / 3) * 4;
    const fits = Math.floor(MAX_READER_TOTAL_BYTES / perImage);
    expect(fits).toBe(3);
    const html = blobs.map((_, i) => `<p><span class="math-inline" data-math="${String(i)}"></span></p>`).join('');
    const output = fakeOutput({ html, math: blobs.map((_, i) => fakeMath(i, null, false)), figures: [] });
    const regions: RenderedRegion[] = blobs.map((blob, i) => ({ kind: 'math', index: i, blob, displayWidth: 40 }));
    expect(await buildReaderDocument(output, regions, document)).toEqual({ ok: false, reason: 'too-large' });
    for (const [i, blob] of blobs.entries()) {
      if (i < fits) expect(blob.arrayBuffer).toHaveBeenCalledTimes(1);
      else expect(blob.arrayBuffer).not.toHaveBeenCalled();
    }
  });

  it('大きすぎる中身は渡さない', async () => {
    const result = await buildReaderDocument(fakeOutput({ title: 'a'.repeat(1024 * 1024 + 1) }), [], document);
    expect(result).toEqual({ ok: false, reason: 'too-large' });
  });
});

describe('buildReaderDocument と reader の検査（設計書 14 章「reader」の結合）', () => {
  it('viewer が組み立てた中身は、reader の応答の検査と本文の組み立て（buildReaderView）を通る', async () => {
    const result = await buildReaderDocument(fakeOutput(), REGIONS, document);
    if (!result.ok) throw new Error(result.reason);
    const response = parseReaderDocumentResponse(JSON.parse(JSON.stringify({ type: 'document', doc: result.doc })));
    if (response?.type !== 'document') throw new Error('応答が検査を通らない');
    const view = buildReaderView(response.doc, document, () => undefined);
    expect(view).not.toBeNull();
    const box = document.createElement('div');
    if (view !== null) box.append(view.article);
    expect(box.querySelectorAll('.katex').length).toBe(2);
    expect(box.querySelectorAll('img[data-reader-image]').length).toBe(2);
    expect(view?.toc?.querySelectorAll('a').length).toBe(1);
  });

  it('描けなかった図の日本語の失敗の文言は、言語の推定に数えない', async () => {
    const output = fakeOutput({ title: 'Short' });
    const result = await buildReaderDocument(output, [{ kind: 'figure', index: 0, blob: null, displayWidth: null }], document);
    if (!result.ok) throw new Error(result.reason);
    expect(result.doc.html).toContain('図を描けませんでした。');
    expect(result.doc.lang).toBe('en');
  });
});

describe('detectLang', () => {
  it('ひらがな、カタカナ、漢字が文字の 1 割以上なら ja、そうでなければ en', () => {
    expect(detectLang('これは日本語の論文である。')).toBe('ja');
    expect(detectLang('This is an English paper.')).toBe('en');
    // 日本語の 1 字と英字の 9 字で、ちょうど 1 割。
    expect(detectLang('語abcdefghi')).toBe('ja');
    expect(detectLang('語abcdefghij')).toBe('en');
    expect(detectLang(`${'word '.repeat(1000)}の`)).toBe('en');
    expect(detectLang('')).toBe('en');
  });
});
