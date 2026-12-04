// フォント名から、斜体と太字のビットと数式のフォントの種類を決める
// （設計書 5 章「受け渡しの型の作り方」の「斜体と太字」、7 章「数式の字形の見分け方」の表）。

import { FONT_BOLD, FONT_ITALIC, MathClass } from '../shared/layout.ts';
import { MAX_FONT_NAME_BYTES } from '../shared/limits.ts';

/** サブセットの接頭辞（`ABCDEF+`）を除く。 */
export function stripSubsetPrefix(name: string): string {
  return name.replace(/^[A-Z]{6}\+/, '');
}

const encoder = new TextEncoder();

/** UTF-8 で maxBytes 以下になるように、コードポイントの境で切り詰める。 */
export function truncateUtf8(s: string, maxBytes: number): string {
  if (encoder.encode(s).length <= maxBytes) return s;
  let out = '';
  let bytes = 0;
  for (const ch of s) {
    const n = encoder.encode(ch).length;
    if (bytes + n > maxBytes) break;
    out += ch;
    bytes += n;
  }
  return out;
}

const ITALIC_WORDS = ['Italic', 'Ital', 'Oblique', 'Slant'];
const ITALIC_PREFIXES = ['CMTI', 'CMSL', 'CMBXTI', 'CMBXSL'];
const BOLD_WORDS = ['Bold', 'Medi', 'Demi', 'Semibold', 'Black', 'Heavy'];
const BOLD_PREFIXES = ['CMBX', 'CMB'];

/** 7 章「数式の字形の見分け方」の表。前から順に、名前の先頭と比べる。 */
const MATH_PREFIXES: readonly (readonly [string, MathClass])[] = [
  ['CMMI', MathClass.MathItalic],
  ['LMMathItalic', MathClass.MathItalic],
  ['lmmi', MathClass.MathItalic],
  ['CMBSY', MathClass.Symbol],
  ['CMSY', MathClass.Symbol],
  ['LMMathSymbols', MathClass.Symbol],
  ['lmsy', MathClass.Symbol],
  ['StandardSymL', MathClass.Symbol],
  ['Symbol', MathClass.Symbol],
  ['CMEX', MathClass.LargeSymbol],
  ['LMMathExtension', MathClass.LargeSymbol],
  ['lmex', MathClass.LargeSymbol],
  ['MSBM', MathClass.Blackboard],
  ['MSAM', MathClass.AmsSymbol],
  ['RSFS', MathClass.Script],
  ['EUSM', MathClass.Script],
  ['EUFM', MathClass.Fraktur],
];

/** フォントの flags と math_class。 */
export interface FontClass {
  flags: number;
  mathClass: MathClass;
}

/** サブセットの接頭辞を除いたフォント名から、flags と math_class を決める。名前が空なら、どちらも 0。 */
export function classifyFont(name: string): FontClass {
  let flags = 0;
  if (ITALIC_WORDS.some((w) => name.includes(w)) || ITALIC_PREFIXES.some((p) => name.startsWith(p))) {
    flags |= FONT_ITALIC;
  }
  if (BOLD_WORDS.some((w) => name.includes(w)) || BOLD_PREFIXES.some((p) => name.startsWith(p))) {
    flags |= FONT_BOLD;
  }
  const hit = MATH_PREFIXES.find(([prefix]) => name.startsWith(prefix));
  return { flags, mathClass: hit === undefined ? MathClass.None : hit[1] };
}

/** pdf.js のフォントの BaseFont の名前を、受け渡しの Font の name にする。 */
export function fontName(baseFont: string): string {
  return truncateUtf8(stripSubsetPrefix(baseFont), MAX_FONT_NAME_BYTES);
}
