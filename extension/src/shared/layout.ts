// `extracted` の並べ方の定数（設計書 6 章「`extracted` の並べ方」）。
// 同じ値を crates/pdf2html-wasm/src/layout.rs に書き、食い違いは extension/test/integration/layout.test.ts が見つける。

/** PageInfo の 1 ページぶんの整数の数。 */
export const PAGE_FIELDS = 12;

/** PageInfo の項目の位置。 */
export const PAGE = {
  INDEX: 0,
  WIDTH: 1,
  HEIGHT: 2,
  SKIPPED: 3,
  GLYPH_START: 4,
  GLYPH_COUNT: 5,
  RULE_START: 6,
  RULE_COUNT: 7,
  PATH_START: 8,
  PATH_COUNT: 9,
  IMAGE_START: 10,
  IMAGE_COUNT: 11,
} as const;

/** Glyph の 1 つぶんの整数の数（x、y、w、h、depth、font_id、size）。 */
export const GLYPH_FIELDS = 7;
/** Rule の 1 つぶんの整数の数（x、y、w、h）。 */
export const RULE_FIELDS = 4;
/** PathBox の 1 つぶんの整数の数（x、y、w、h）。 */
export const PATH_FIELDS = 4;
/** ImageRef の 1 つぶんの整数の数（id、x、y、w、h、pixel_width、pixel_height）。 */
export const IMAGE_FIELDS = 7;
/** Font の 1 つぶんの整数の数（id、flags、math_class）。 */
export const FONT_FIELDS = 3;

/** Font の flags の斜体のビット。 */
export const FONT_ITALIC = 1;
/** Font の flags の太字のビット。 */
export const FONT_BOLD = 2;

/** Font の math_class（0 から順に、設計書 6 章「`extracted` の並べ方」）。 */
export const MathClass = {
  None: 0,
  MathItalic: 1,
  Symbol: 2,
  LargeSymbol: 3,
  Blackboard: 4,
  AmsSymbol: 5,
  Script: 6,
  Fraktur: 7,
} as const;
export type MathClass = (typeof MathClass)[keyof typeof MathClass];

/**
 * 抽出 Worker が viewer に渡す受け渡しの型（設計書 6 章「viewer と抽出 Worker」の `extracted`）。
 * 文字列のバイト列には、全ページの Glyph の text を Glyph の順に、そのあとに Font の name を Font の順に並べる。
 * offsets は「文字列の数 + 1」個で、最初が 0、最後がバイト列の長さ。
 */
export interface Extracted {
  pages: Int32Array;
  glyphs: Int32Array;
  rules: Int32Array;
  paths: Int32Array;
  images: Int32Array;
  fonts: Int32Array;
  strings: Uint8Array;
  offsets: Int32Array;
}
