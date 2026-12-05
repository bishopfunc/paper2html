// ページごとに抽出したかたまりをつなぐ処理の単体テスト（設計書 6 章「ページごとの抽出の並列」、14 章「速さ」、ADR-0011）。
// ExtractBuilder で、同じページの列を、全ページで 1 つのかたまり（逐次の抽出）と、いろいろな切り方のかたまりの両方に詰め、
// つないだ結果が逐次の結果と同じ不変条件を満たすことを確かめる。

import { describe, expect, it } from 'vitest';
import { ExtractBuilder } from '../src/extract/pack.ts';
import { FONT_FIELDS, GLYPH_FIELDS, MathClass, PAGE, PAGE_FIELDS, type Extracted } from '../src/shared/layout.ts';
import { LimitError } from '../src/shared/limit-error.ts';
import { MAX_FONTS, MAX_GLYPHS } from '../src/shared/limits.ts';
import { mergeExtracted } from '../src/shared/merge-extracted.ts';
import { isExtractedChunk } from '../src/shared/messages.ts';

/** 1 ページの中身。fonts の要素は pdf.js の内部のフォント名（loadedName）のつもりで、同じ名前の組を別の名前で持てる。 */
interface PageSpec {
  glyphs: { text: string; font: string }[];
  rules: number;
  paths: number;
  images: number;
}

/** loadedName から (name, flags, mathClass)。f1 と f1b は同じ組（サブセットの違う同名のフォント）にする。 */
const FONTS: Record<string, [string, number, MathClass]> = {
  f1: ['CMR10', 0, MathClass.None],
  f1b: ['CMR10', 0, MathClass.None],
  f2: ['CMMI10', 1, MathClass.MathItalic],
  f3: ['CMSY10', 0, MathClass.Symbol],
  f4: ['Tätig-Bold', 2, MathClass.None],
};

function spec(n: number): PageSpec[] {
  const names = Object.keys(FONTS);
  return Array.from({ length: n }, (_, p) => ({
    glyphs: Array.from({ length: (p % 3) + 1 }, (_, g) => ({
      text: g === 0 ? 'é' : String.fromCharCode(97 + ((p + g) % 26)),
      font: names[(p * 2 + g) % names.length] ?? 'f1',
    })),
    rules: p % 2,
    paths: (p + 1) % 3,
    images: p % 4 === 0 ? 2 : 0,
  }));
}

/** ページ start 以上 end 未満を、extract.ts の extractPages と同じ規則（Font はかたまりの中で初めて使ったときに足す）で詰める。 */
function build(pages: PageSpec[], start: number, end: number): Extracted {
  const b = new ExtractBuilder();
  const ids = new Map<string, number>();
  for (let p = start; p < end; p += 1) {
    const page = pages[p];
    if (page === undefined) throw new Error('範囲外');
    b.beginPage(p, 38080 + p, 53888);
    page.glyphs.forEach((g, i) => {
      let id = ids.get(g.font);
      if (id === undefined) {
        const [name, flags, mathClass] = FONTS[g.font] ?? ['', 0, MathClass.None];
        id = b.addFont(name, flags, mathClass);
        ids.set(g.font, id);
      }
      b.addGlyph({ text: g.text, x: p * 100 + i, y: i, w: 320, h: 448, depth: 128, fontId: id, size: 640 });
    });
    for (let i = 0; i < page.rules; i += 1) b.addRule({ x: p, y: i, w: 100, h: 2 });
    for (let i = 0; i < page.paths; i += 1) b.addPath({ x: p, y: i, w: 50, h: 50 });
    for (let i = 0; i < page.images; i += 1) {
      b.addImage({ id: b.imageCount(), x: p, y: i, w: 64, h: 64, pixelWidth: 10 + p, pixelHeight: 10 });
    }
    b.endPage();
  }
  return b.build();
}

function split(pages: PageSpec[], sizes: number[]): Extracted[] {
  const out: Extracted[] = [];
  let at = 0;
  for (const size of sizes) {
    out.push(build(pages, at, at + size));
    at += size;
  }
  return out;
}

const decoder = new TextDecoder();

function stringAt(e: Extracted, i: number): string {
  return decoder.decode(e.strings.subarray(e.offsets[i], e.offsets[i + 1]));
}

/** 字形ごとに引いた Font の (name, flags, mathClass)。 */
function glyphFonts(e: Extracted): string[] {
  const glyphs = e.glyphs.length / GLYPH_FIELDS;
  const out: string[] = [];
  for (let g = 0; g < glyphs; g += 1) {
    const f = e.glyphs[g * GLYPH_FIELDS + 5] ?? -1;
    out.push(`${stringAt(e, glyphs + f)}/${String(e.fonts[f * FONT_FIELDS + 1])}/${String(e.fonts[f * FONT_FIELDS + 2])}`);
  }
  return out;
}

/** font_id を 0 にした Glyph の列。 */
function withoutFontId(glyphs: Int32Array): Int32Array {
  const copy = glyphs.slice();
  for (let i = 5; i < copy.length; i += GLYPH_FIELDS) copy[i] = 0;
  return copy;
}

/** つないだ結果が逐次の結果と同じことを、設計書 6 章「ページごとの抽出の並列」の不変条件で確かめる。 */
function expectSameAsSequential(merged: Extracted, sequential: Extracted): void {
  expect(merged.pages).toEqual(sequential.pages);
  expect(withoutFontId(merged.glyphs)).toEqual(withoutFontId(sequential.glyphs));
  expect(merged.rules).toEqual(sequential.rules);
  expect(merged.paths).toEqual(sequential.paths);
  expect(merged.images).toEqual(sequential.images);
  const glyphs = merged.glyphs.length / GLYPH_FIELDS;
  const fonts = merged.fonts.length / FONT_FIELDS;
  expect(merged.strings.subarray(0, merged.offsets[glyphs])).toEqual(
    sequential.strings.subarray(0, sequential.offsets[glyphs]),
  );
  expect(merged.offsets.subarray(0, glyphs + 1)).toEqual(sequential.offsets.subarray(0, glyphs + 1));
  expect(glyphFonts(merged)).toEqual(glyphFonts(sequential));
  expect(merged.offsets.length).toBe(glyphs + fonts + 1);
  expect(merged.offsets[0]).toBe(0);
  expect(merged.offsets[merged.offsets.length - 1]).toBe(merged.strings.length);
  // Font の id は表の中の位置で、(name, flags, mathClass) の組は重ならない。
  const keys = Array.from({ length: fonts }, (_, f) => {
    expect(merged.fonts[f * FONT_FIELDS]).toBe(f);
    return `${stringAt(merged, glyphs + f)}/${String(merged.fonts[f * FONT_FIELDS + 1])}`;
  });
  expect(new Set(keys).size).toBe(fonts);
  expect(fonts).toBeLessThanOrEqual(sequential.fonts.length / FONT_FIELDS);
  // PAGE.INDEX は 0 から n − 1 で、つないだ結果も 1 つのかたまりとして閉じている。
  expect(isExtractedChunk(merged, { start: 0, end: merged.pages.length / PAGE_FIELDS })).toBe(true);
}

describe('mergeExtracted', () => {
  const pages = spec(13);
  const sequential = build(pages, 0, pages.length);

  it('1 ページずつのかたまりをつなぐと、Font の id のほかは逐次の抽出と同じになる', () => {
    expectSameAsSequential(mergeExtracted(split(pages, Array<number>(13).fill(1))), sequential);
  });

  it('大きさのそろわないかたまりをつないでも、逐次の抽出と同じになる', () => {
    for (const sizes of [
      [4, 4, 4, 1],
      [1, 12],
      [12, 1],
      [2, 5, 3, 3],
      [6, 7],
    ]) {
      expectSameAsSequential(mergeExtracted(split(pages, sizes)), sequential);
    }
  });

  it('全ページで 1 つのかたまりも、同じ組の Font を 1 つにまとめるほかは変えない', () => {
    const merged = mergeExtracted([sequential]);
    expectSameAsSequential(merged, sequential);
    // f1 と f1b が 1 つになる。
    expect(merged.fonts.length / FONT_FIELDS).toBe(sequential.fonts.length / FONT_FIELDS - 1);
  });

  it('かたまりが 0 個なら、ページのない受け渡しの型を返す', () => {
    const merged = mergeExtracted([]);
    expect(merged.pages.length).toBe(0);
    expect(merged.offsets).toEqual(Int32Array.from([0]));
    expect(merged.strings.length).toBe(0);
  });

  it('重複を除いた Font の数が上限を超えたら、fonts の LimitError を投げる', () => {
    const many = (prefix: string, start: number): Extracted => {
      const b = new ExtractBuilder();
      b.beginPage(start, 100, 100);
      for (let i = 0; i < MAX_FONTS / 2 + 1; i += 1) {
        const id = b.addFont(`${prefix}${String(i)}`, 0, MathClass.None);
        b.addGlyph({ text: 'a', x: 0, y: 0, w: 1, h: 1, depth: 0, fontId: id, size: 1 });
      }
      b.endPage();
      return b.build();
    };
    expect(() => mergeExtracted([many('A', 0), many('B', 1)])).toThrow(LimitError);
    try {
      mergeExtracted([many('A', 0), many('B', 1)]);
    } catch (e) {
      expect(e).toMatchObject({ item: 'fonts', limit: MAX_FONTS });
    }
    // 同じ名前の組なら、合わせて上限を超えない。
    expect(() => mergeExtracted([many('A', 0), many('A', 1)])).not.toThrow();
  });

  it('字形の数の合計が上限を超えたら、超えたページで glyphs の LimitError を投げる', () => {
    // 数えるのは PageInfo の数なので、列の中身のない形で確かめる。
    const fake = (index: number, glyphs: number): Extracted => {
      const p = new Int32Array(PAGE_FIELDS);
      p[PAGE.INDEX] = index;
      p[PAGE.GLYPH_COUNT] = glyphs;
      return {
        pages: p,
        glyphs: new Int32Array(0),
        rules: new Int32Array(0),
        paths: new Int32Array(0),
        images: new Int32Array(0),
        fonts: new Int32Array(0),
        strings: new Uint8Array(0),
        offsets: Int32Array.from([0]),
      };
    };
    expect(() => mergeExtracted([fake(0, MAX_GLYPHS), fake(1, 1)])).toThrow(
      expect.objectContaining({ item: 'glyphs', limit: MAX_GLYPHS }),
    );
    expect(() => mergeExtracted([fake(0, MAX_GLYPHS - 1), fake(1, 1)])).not.toThrow();
  });
});
