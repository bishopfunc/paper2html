// ページごとに並列に抽出してつないだ結果が、逐次の抽出と同じになることを、fixtures の全 PDF で確かめる
// （設計書 6 章「ページごとの抽出の並列」、14 章「速さ」、ADR-0011）。
// 抽出 Worker ごとに文書を開き直すので、ここでも Worker の数だけ文書を開き、かたまりを順に Worker に割り振る。
// Worker ごとに pdf.js の内部のフォント名と、前のページで見た画像の画素数（imageSizes）が分かれる状況を再現するためである。

import { readdirSync, readFileSync } from 'node:fs';
import { join } from 'node:path';
import * as pdfjs from 'pdfjs-dist/legacy/build/pdf.mjs';
import { beforeAll, describe, expect, it } from 'vitest';
import { convert } from '../../pkg/pdf2html_wasm.js';
import { extractDocument, extractPages, newExtractCache, type DocumentLike } from '../../src/extract/extract.ts';
import type { ConvertOutput } from '../../src/shared/convert.ts';
import { FONT_FIELDS, GLYPH_FIELDS, type Extracted } from '../../src/shared/layout.ts';
import { mergeExtracted } from '../../src/shared/merge-extracted.ts';
import { isExtractedChunk } from '../../src/shared/messages.ts';
import { loadWasm } from './wasm.ts';

beforeAll(() => {
  loadWasm();
});

const root = join(import.meta.dirname, '..', '..', '..');
const dist = join(root, 'node_modules', 'pdfjs-dist');
const pdfDir = join(root, 'fixtures', 'pdf');

async function open(name: string): Promise<DocumentLike> {
  return pdfjs.getDocument({
    data: new Uint8Array(readFileSync(join(pdfDir, name))),
    fontExtraProperties: true,
    standardFontDataUrl: `${dist}/standard_fonts/`,
    cMapUrl: `${dist}/cmaps/`,
    cMapPacked: true,
    verbosity: 0,
  }).promise;
}

/** workers 個の文書を開き、chunkPages ページずつのかたまりを、Worker に順に割り振って抽出し、つなぐ。 */
async function extractSplit(name: string, workers: number, chunkPages: number): Promise<Extracted> {
  const docs = await Promise.all(Array.from({ length: workers }, () => open(name)));
  const caches = docs.map(() => newExtractCache());
  const numPages = docs[0]?.numPages ?? 0;
  const chunks: Extracted[] = [];
  for (let start = 0, k = 0; start < numPages; start += chunkPages, k += 1) {
    const w = k % workers;
    const doc = docs[w];
    const cache = caches[w];
    if (doc === undefined || cache === undefined) throw new Error('Worker がない');
    const end = Math.min(numPages, start + chunkPages);
    const chunk = await extractPages(doc, start, end, cache);
    // viewer が pagesExtracted で確かめる形を満たす。
    expect(isExtractedChunk(chunk, { start, end })).toBe(true);
    chunks.push(chunk);
  }
  return mergeExtracted(chunks);
}

function run(e: Extracted): ConvertOutput {
  return convert(e.pages, e.glyphs, e.rules, e.paths, e.images, e.fonts, e.strings, e.offsets) as ConvertOutput;
}

const decoder = new TextDecoder();

/** 字形ごとに引いた Font の (name, flags, mathClass)。 */
function glyphFonts(e: Extracted): string[] {
  const glyphs = e.glyphs.length / GLYPH_FIELDS;
  const out: string[] = [];
  for (let g = 0; g < glyphs; g += 1) {
    const f = e.glyphs[g * GLYPH_FIELDS + 5] ?? -1;
    const name = decoder.decode(e.strings.subarray(e.offsets[glyphs + f], e.offsets[glyphs + f + 1]));
    out.push(`${name}/${String(e.fonts[f * FONT_FIELDS + 1])}/${String(e.fonts[f * FONT_FIELDS + 2])}`);
  }
  return out;
}

function withoutFontId(glyphs: Int32Array): Int32Array {
  const copy = glyphs.slice();
  for (let i = 5; i < copy.length; i += GLYPH_FIELDS) copy[i] = 0;
  return copy;
}

const names = readdirSync(pdfDir)
  .filter((f) => f.endsWith('.pdf'))
  .sort();

describe('ページごとの抽出の並列', () => {
  for (const name of names) {
    it(`${name} を 3 つの Worker で 4 ページずつ抽出してつなぐと、Font の id のほかは逐次の抽出とバイト単位で同じで、変換の出力も同じになる`, async () => {
      const sequential = await extractDocument(await open(name));
      const merged = await extractSplit(name, 3, 4);
      expect(merged.pages).toEqual(sequential.pages);
      expect(withoutFontId(merged.glyphs)).toEqual(withoutFontId(sequential.glyphs));
      expect(merged.rules).toEqual(sequential.rules);
      expect(merged.paths).toEqual(sequential.paths);
      expect(merged.images).toEqual(sequential.images);
      const glyphs = sequential.glyphs.length / GLYPH_FIELDS;
      expect(merged.strings.subarray(0, merged.offsets[glyphs])).toEqual(
        sequential.strings.subarray(0, sequential.offsets[glyphs]),
      );
      expect(merged.offsets.subarray(0, glyphs + 1)).toEqual(sequential.offsets.subarray(0, glyphs + 1));
      expect(glyphFonts(merged)).toEqual(glyphFonts(sequential));
      expect(run(merged)).toEqual(run(sequential));
    }, 60_000);
  }

  it('1 ページずつ 2 つの Worker に交互に割り振っても、long.pdf の変換の出力は逐次と同じになる', async () => {
    const sequential = await extractDocument(await open('long.pdf'));
    const merged = await extractSplit('long.pdf', 2, 1);
    expect(withoutFontId(merged.glyphs)).toEqual(withoutFontId(sequential.glyphs));
    expect(merged.images).toEqual(sequential.images);
    expect(run(merged)).toEqual(run(sequential));
  }, 60_000);

  it('全ページを 1 つのかたまりにすると、逐次の抽出とバイト単位で同じになる', async () => {
    const doc = await open('large.pdf');
    const sequential = await extractDocument(await open('large.pdf'));
    expect(await extractPages(doc, 0, doc.numPages, newExtractCache())).toEqual(sequential);
  });

  it('範囲が文書のページの数を超えたら例外にする', async () => {
    const doc = await open('basic.pdf');
    await expect(extractPages(doc, 0, doc.numPages + 1, newExtractCache())).rejects.toThrow();
  });
});
