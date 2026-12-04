// pdf.js の TextItem の文字列を、1 文字ずつの字形に分ける（設計書 5 章「受け渡しの型の作り方」の「Glyph の分け方」「空白」）。
// 分けるのは Unicode のコードポイントの単位で、結合文字は直前の文字と同じ字形に入れる。
// JavaScript の文字列の長さ（UTF-16 の単位）で分けると、サロゲートペアの文字が 2 つに割れるため。

import { MAX_GLYPH_TEXT_CODEPOINTS } from '../shared/limits.ts';

/** 1 つの字形の文字列と、TextItem の中の何文字目か（幅を等分するときの位置）。 */
export interface GlyphPiece {
  text: string;
  /** 文字の位置（結合文字は数えず、空白は数える）。 */
  position: number;
}

/** 分けた結果。 */
export interface SplitResult {
  pieces: GlyphPiece[];
  /** 幅を等分する文字の数（空白を含む）。 */
  units: number;
}

const COMBINING = /^\p{M}$/u;
const SPACE = /^\s$/u;

/** コードポイントで maxCodepoints 個までに切り詰める。 */
function truncateCodepoints(s: string, maxCodepoints: number): string {
  let out = '';
  let n = 0;
  for (const ch of s) {
    if (n >= maxCodepoints) break;
    out += ch;
    n += 1;
  }
  return out;
}

/**
 * TextItem の文字列を字形に分ける。
 * 空白の文字は字形にせず、その文字の分の位置だけ進める。
 * 先頭が結合文字なら、その結合文字だけで 1 つの字形にする。
 * 字形の文字列がコードポイント 8 個を超えたら、先頭の 8 個に切り詰める（設計書 6 章「上限」）。
 */
export function splitText(str: string): SplitResult {
  const pieces: GlyphPiece[] = [];
  let units = 0;
  let current: GlyphPiece | null = null;
  for (const ch of str) {
    if (COMBINING.test(ch) && current !== null) {
      current.text += ch;
      continue;
    }
    if (current !== null) pieces.push(current);
    current = null;
    if (SPACE.test(ch)) {
      units += 1;
      continue;
    }
    current = { text: ch, position: units };
    units += 1;
  }
  if (current !== null) pieces.push(current);
  for (const p of pieces) p.text = truncateCodepoints(p.text, MAX_GLYPH_TEXT_CODEPOINTS);
  return { pieces, units };
}
