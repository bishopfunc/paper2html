// pdf.js の showText の字形の Unicode を、Glyph の text にする（設計書 5 章「受け渡しの型の作り方」の「Glyph の分け方」「空白」）。
// 1 つの字形（PDF の文字コード 1 つ）を 1 つの Glyph にし、ToUnicode が複数の文字に対応させた合字（ﬁ → fi）も分けない。
// 長さは Unicode のコードポイントで数える。JavaScript の文字列の長さ（UTF-16 の単位）で数えると、
// サロゲートペアの文字が 2 つに数えられるため。

import { MAX_GLYPH_TEXT_CODEPOINTS } from '../shared/limits.ts';

const COMBINING_START = /^\p{M}/u;
// 空白に数えるのは、制御文字（U+0009〜U+000D のタブと改行など）を除いた空白だけにする。
// ToUnicode のない CMEX のフォントでは、pdf.js が文字コードをそのまま文字にして返し、
// cmex10 の 0x09（`\bigr\}`）、0x0A と 0x0B（`\bigl\langle` と `\bigr\rangle`）、0x0C と 0x0D（縦線）が
// タブや改行の文字になる（DPO の論文 arXiv 2305.18290v3 で実測、2026-12-07）。空白とみなすと、区切りが消えるため。
const SPACE_ONLY = /^[^\S\t\n\v\f\r]+$/u;

/** 字形の Unicode の分け方。 */
export type GlyphTextKind =
  /** 空白だけ。Glyph にせず、幅の分だけ位置を進める。 */
  | 'space'
  /** 空（文字の対応がない）。Glyph にせず、PageInfo の skipped に数える。 */
  | 'empty'
  /** 結合文字で始まる。直前の Glyph があればその text に足す。 */
  | 'combining'
  /** ほかの文字。新しい Glyph にする。 */
  | 'base';

/** 字形の Unicode の種類を決める。 */
export function glyphTextKind(unicode: string): GlyphTextKind {
  if (unicode === '') return 'empty';
  if (SPACE_ONLY.test(unicode)) return 'space';
  if (COMBINING_START.test(unicode)) return 'combining';
  return 'base';
}

/** コードポイントで 8 個までに切り詰める（設計書 6 章「上限」の Glyph の text の長さ）。 */
export function truncateGlyphText(s: string): string {
  let out = '';
  let n = 0;
  for (const ch of s) {
    if (n >= MAX_GLYPH_TEXT_CODEPOINTS) break;
    out += ch;
    n += 1;
  }
  return out;
}
