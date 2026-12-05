// ページごとに並列に抽出したかたまりを、ページの順に 1 つの受け渡しの型につなぐ（設計書 6 章「ページごとの抽出の並列」、ADR-0011）。
// かたまりは shared/messages.ts の isExtractedChunk で確かめたもの（列の始まりの位置、ImageRef の id、Font の id がかたまりの中で 0 から）。
// Font の表は (name, flags, math_class) の組で重複を除く。Worker ごとに文書を開き直すと、pdf.js の内部のフォント名が
// Worker ごとに変わり、同じフォントかを名前の組でしか見分けられないため。コアは Font の id どうしを比べず、
// 字形ごとに引いた Font の name、flags、math_class だけを使うので、表の数と順が変わっても変換の出力は変わらない。

import {
  FONT_FIELDS,
  GLYPH_FIELDS,
  IMAGE_FIELDS,
  PAGE,
  PAGE_FIELDS,
  PATH_FIELDS,
  RULE_FIELDS,
  type Extracted,
} from './layout.ts';
import { LimitError } from './limit-error.ts';
import { MAX_FONTS, MAX_GLYPHS, MAX_IMAGES, MAX_PAGES, MAX_PATHS, MAX_RULES } from './limits.ts';

/** Glyph の中の font_id の位置。 */
const GLYPH_FONT_ID = 5;

/**
 * 全体の上限を、ページの順に数え直す。逐次の抽出と同じく、ページの番号の小さいほうで超えた項目を報告する。
 * 同じページで 2 つ以上の項目が超えたときは、ページ、字形、Rule、PathBox、画像の順で最初の項目にする。
 */
function checkTotals(chunks: readonly Extracted[]): void {
  let pages = 0;
  let glyphs = 0;
  let rules = 0;
  let paths = 0;
  let images = 0;
  for (const c of chunks) {
    for (let at = 0; at < c.pages.length; at += PAGE_FIELDS) {
      pages += 1;
      glyphs += c.pages[at + PAGE.GLYPH_COUNT] ?? 0;
      rules += c.pages[at + PAGE.RULE_COUNT] ?? 0;
      paths += c.pages[at + PAGE.PATH_COUNT] ?? 0;
      images += c.pages[at + PAGE.IMAGE_COUNT] ?? 0;
      if (pages > MAX_PAGES) throw new LimitError('pages', MAX_PAGES);
      if (glyphs > MAX_GLYPHS) throw new LimitError('glyphs', MAX_GLYPHS);
      if (rules > MAX_RULES) throw new LimitError('rules', MAX_RULES);
      if (paths > MAX_PATHS) throw new LimitError('paths', MAX_PATHS);
      if (images > MAX_IMAGES) throw new LimitError('images', MAX_IMAGES);
    }
  }
}

/** かたまりの数え上げ（ページ、字形、Rule、PathBox、画像）。 */
export interface ChunkTotals {
  pages: number;
  glyphs: number;
  rules: number;
  paths: number;
  images: number;
}

/**
 * これまでの合計 totals にかたまり c の数を足し、全体の上限を超えたら、その項目の LimitError を返す（超えなければ null）。
 * viewer がかたまりを受け取るたびに呼び、全ページがそろうのを待たずに止めるために使う
 * （かたまりを受け取った順に足すので、どの項目を報告するかは逐次の抽出と違いうるが、上限を超えた文書を拒むことは同じ。
 * Codex のレビュー、PR #29、2026-12-06）。
 */
export function addChunkTotals(totals: ChunkTotals, c: Extracted): LimitError | null {
  for (let at = 0; at < c.pages.length; at += PAGE_FIELDS) {
    totals.pages += 1;
    totals.glyphs += c.pages[at + PAGE.GLYPH_COUNT] ?? 0;
    totals.rules += c.pages[at + PAGE.RULE_COUNT] ?? 0;
    totals.paths += c.pages[at + PAGE.PATH_COUNT] ?? 0;
    totals.images += c.pages[at + PAGE.IMAGE_COUNT] ?? 0;
  }
  if (totals.pages > MAX_PAGES) return new LimitError('pages', MAX_PAGES);
  if (totals.glyphs > MAX_GLYPHS) return new LimitError('glyphs', MAX_GLYPHS);
  if (totals.rules > MAX_RULES) return new LimitError('rules', MAX_RULES);
  if (totals.paths > MAX_PATHS) return new LimitError('paths', MAX_PATHS);
  if (totals.images > MAX_IMAGES) return new LimitError('images', MAX_IMAGES);
  return null;
}

/** かたまりの i 番目の文字列のバイト列。 */
function stringAt(c: Extracted, i: number): Uint8Array {
  return c.strings.subarray(c.offsets[i] ?? 0, c.offsets[i + 1] ?? 0);
}

/**
 * かたまりをページの順につなぐ。chunks はページの順に並べ、隙間なく文書の全ページを覆う。
 * 全体の上限（ページ、字形、Rule、PathBox、画像、重複を除いた Font の数）を超えたら LimitError を投げる。
 * かたまりが 0 個なら、ページのない受け渡しの型を返す。
 */
export function mergeExtracted(chunks: readonly Extracted[]): Extracted {
  checkTotals(chunks);

  // Font の表を作り、かたまりごとに Font の id の付け替えの表を作る。
  const decoder = new TextDecoder();
  const fontIds = new Map<string, number>();
  const fontNames: Uint8Array[] = [];
  const fontValues: number[] = [];
  const remaps: Int32Array[] = [];
  for (const c of chunks) {
    const glyphCount = c.glyphs.length / GLYPH_FIELDS;
    const fontCount = c.fonts.length / FONT_FIELDS;
    const remap = new Int32Array(fontCount);
    for (let f = 0; f < fontCount; f += 1) {
      const name = stringAt(c, glyphCount + f);
      const flags = c.fonts[f * FONT_FIELDS + 1] ?? 0;
      const mathClass = c.fonts[f * FONT_FIELDS + 2] ?? 0;
      const key = `${String(flags)}:${String(mathClass)}:${decoder.decode(name)}`;
      let id = fontIds.get(key);
      if (id === undefined) {
        id = fontNames.length;
        if (id >= MAX_FONTS) throw new LimitError('fonts', MAX_FONTS);
        fontIds.set(key, id);
        fontNames.push(name);
        fontValues.push(id, flags, mathClass);
      }
      remap[f] = id;
    }
    remaps.push(remap);
  }

  const sum = (f: (c: Extracted) => number): number => chunks.reduce((n, c) => n + f(c), 0);
  const pages = new Int32Array(sum((c) => c.pages.length));
  const glyphs = new Int32Array(sum((c) => c.glyphs.length));
  const rules = new Int32Array(sum((c) => c.rules.length));
  const paths = new Int32Array(sum((c) => c.paths.length));
  const images = new Int32Array(sum((c) => c.images.length));
  const glyphTotal = glyphs.length / GLYPH_FIELDS;
  const glyphBytes = sum((c) => c.offsets[c.glyphs.length / GLYPH_FIELDS] ?? 0);
  const nameBytes = fontNames.reduce((n, b) => n + b.length, 0);
  const strings = new Uint8Array(glyphBytes + nameBytes);
  const offsets = new Int32Array(glyphTotal + fontNames.length + 1);

  // 各列のこれまでの値の数と、文字列のバイト数。
  let pageAt = 0;
  let glyphAt = 0;
  let ruleAt = 0;
  let pathAt = 0;
  let imageAt = 0;
  let byteAt = 0;
  chunks.forEach((c, k) => {
    const glyphBase = glyphAt / GLYPH_FIELDS;
    const ruleBase = ruleAt / RULE_FIELDS;
    const pathBase = pathAt / PATH_FIELDS;
    const imageBase = imageAt / IMAGE_FIELDS;
    pages.set(c.pages, pageAt);
    for (let at = pageAt; at < pageAt + c.pages.length; at += PAGE_FIELDS) {
      pages[at + PAGE.GLYPH_START] = (pages[at + PAGE.GLYPH_START] ?? 0) + glyphBase;
      pages[at + PAGE.RULE_START] = (pages[at + PAGE.RULE_START] ?? 0) + ruleBase;
      pages[at + PAGE.PATH_START] = (pages[at + PAGE.PATH_START] ?? 0) + pathBase;
      pages[at + PAGE.IMAGE_START] = (pages[at + PAGE.IMAGE_START] ?? 0) + imageBase;
    }
    pageAt += c.pages.length;

    const remap = remaps[k] ?? new Int32Array(0);
    glyphs.set(c.glyphs, glyphAt);
    for (let at = glyphAt + GLYPH_FONT_ID; at < glyphAt + c.glyphs.length; at += GLYPH_FIELDS) {
      glyphs[at] = remap[glyphs[at] ?? 0] ?? 0;
    }
    glyphAt += c.glyphs.length;

    rules.set(c.rules, ruleAt);
    ruleAt += c.rules.length;
    paths.set(c.paths, pathAt);
    pathAt += c.paths.length;

    images.set(c.images, imageAt);
    for (let at = imageAt; at < imageAt + c.images.length; at += IMAGE_FIELDS) {
      images[at] = (images[at] ?? 0) + imageBase;
    }
    imageAt += c.images.length;

    // 字形の text のバイト列をつなぎ、区切りの位置をずらす。
    const count = c.glyphs.length / GLYPH_FIELDS;
    strings.set(c.strings.subarray(0, c.offsets[count] ?? 0), byteAt);
    for (let i = 1; i <= count; i += 1) offsets[glyphBase + i] = (c.offsets[i] ?? 0) + byteAt;
    byteAt += c.offsets[count] ?? 0;
  });

  // 最後に、全体の Font の name をつなぐ。
  fontNames.forEach((name, f) => {
    strings.set(name, byteAt);
    byteAt += name.length;
    offsets[glyphTotal + f + 1] = byteAt;
  });

  return { pages, glyphs, rules, paths, images, fonts: Int32Array.from(fontValues), strings, offsets };
}
