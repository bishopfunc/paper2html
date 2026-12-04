// pdf.js の結果から受け渡しの型を作る（設計書 5 章「受け渡しの型の作り方」、ADR-0002）。
//
// 今は字形と Font だけを取り出す。
// Rule、PathBox、ImageRef（getOperatorList の constructPath と paintImageXObject から作るもの）は、
// 設計書 5 章「受け渡しの型の作り方」の「Rule」「PathBox」「ImageRef」で実装する（仮の実装では取り出さない）。

import type { PDFDocumentProxy, PDFPageProxy } from 'pdfjs-dist';
import type { TextItem, TextStyle } from 'pdfjs-dist/types/src/display/api';
import type { Extracted } from '../shared/layout.ts';
import { MAX_OPERATORS_PER_PAGE, MAX_PAGES } from '../shared/limits.ts';
import { classifyFont, fontName } from './fonts.ts';
import { ExtractBuilder, LimitError } from './pack.ts';
import { asMatrix, multiply, toUnits, type Matrix } from './round.ts';
import { splitText } from './text.ts';

/** styles にアセントとディセンダがないときの値（設計書 5 章、提案。値は fixtures で見直す）。 */
const DEFAULT_ASCENT = 0.75;
const DEFAULT_DESCENT = -0.25;
/** 水平とみなす、行列の回転の成分の許容（文字の大きさに対する比）。 */
const HORIZONTAL_TOLERANCE = 1e-3;

/** 1 つの TextItem から字形を作るための情報。 */
export interface TextItemInput {
  str: string;
  transform: readonly unknown[];
  width: number;
  fontId: number;
  style: Pick<TextStyle, 'ascent' | 'descent'> | undefined;
}

/**
 * 1 つの TextItem を字形に分けて builder に足す。
 * 水平でない文字、値が有限でない字形、幅と高さとフォントサイズが範囲外の字形は Glyph にせず、skipped に数える。
 * @param viewport ページの viewport（scale 1）の transform。
 */
export function addTextItem(builder: ExtractBuilder, item: TextItemInput, viewport: Matrix): void {
  const { pieces, units } = splitText(item.str);
  if (pieces.length === 0) return;
  const tm = asMatrix(item.transform);
  if (tm === null) {
    builder.skip(pieces.length);
    return;
  }
  const [a, b, c, d, e, f] = multiply(viewport, tm);
  const size = Math.hypot(c, d);
  // 水平の判定は、viewport で写したあとの行列で行う（設計書 5 章「水平でない文字」）。
  const horizontal =
    a > 0 && Math.abs(b) <= HORIZONTAL_TOLERANCE * size && Math.abs(c) <= HORIZONTAL_TOLERANCE * size;
  if (!horizontal) {
    builder.skip(pieces.length);
    return;
  }
  let ascent = item.style?.ascent ?? DEFAULT_ASCENT;
  let descent = item.style?.descent ?? DEFAULT_DESCENT;
  // アセントが負か、ディセンダが正のフォントでは、高さか深さが負になって字形がすべて捨てられるので、既定の値にする。
  if (
    !Number.isFinite(ascent) ||
    !Number.isFinite(descent) ||
    ascent < 0 ||
    descent > 0 ||
    ascent - descent <= 0
  ) {
    ascent = DEFAULT_ASCENT;
    descent = DEFAULT_DESCENT;
  }
  // 連なりの幅を文字数で割って各文字の幅にする（初期の方法。設計書 5 章「Glyph の分け方」）。
  const unitWidth = units > 0 ? item.width / units : 0;
  for (const piece of pieces) {
    const x = toUnits(e + piece.position * unitWidth);
    const y = toUnits(f);
    const w = toUnits(unitWidth);
    const h = toUnits(ascent * size);
    const depth = toUnits(-descent * size);
    const sz = toUnits(size);
    if (
      x === null ||
      y === null ||
      w === null ||
      h === null ||
      depth === null ||
      sz === null ||
      w < 0 ||
      h < 0 ||
      depth < 0 ||
      h + depth <= 0 ||
      sz <= 0
    ) {
      builder.skip();
      continue;
    }
    builder.addGlyph({ text: piece.text, x, y, w, h, depth, fontId: item.fontId, size: sz });
  }
}

function isTextItem(v: unknown): v is TextItem {
  return typeof v === 'object' && v !== null && 'str' in v && 'transform' in v;
}

/** pdf.js のフォントの BaseFont の名前。引けなければ空（設計書 5 章「フォント名」）。 */
function baseFontName(page: PDFPageProxy, loadedName: string): string {
  if (!page.commonObjs.has(loadedName)) return '';
  const font: unknown = page.commonObjs.get(loadedName);
  if (typeof font !== 'object' || font === null) return '';
  const name: unknown = Reflect.get(font, 'name');
  return typeof name === 'string' ? name : '';
}

/** 文書の全ページから受け渡しの型を作る。上限を超えたら LimitError を投げる。 */
export async function extractDocument(doc: PDFDocumentProxy): Promise<Extracted> {
  if (doc.numPages > MAX_PAGES) throw new LimitError('pages', MAX_PAGES);
  const builder = new ExtractBuilder();
  // pdf.js の内部のフォント名（loadedName）から Font の番号へ。
  const fontIds = new Map<string, number>();
  for (let p = 1; p <= doc.numPages; p += 1) {
    const page = await doc.getPage(p);
    const viewport = page.getViewport({ scale: 1 });
    // フォント名を commonObjs から引く前に getOperatorList を呼ぶ（設計書 5 章「フォント名」）。
    const ops = await page.getOperatorList();
    if (ops.fnArray.length > MAX_OPERATORS_PER_PAGE) {
      throw new LimitError('operators', MAX_OPERATORS_PER_PAGE);
    }
    const content = await page.getTextContent();
    const width = toUnits(viewport.width);
    const height = toUnits(viewport.height);
    if (width === null || height === null || width <= 0 || height <= 0) {
      throw new Error('ページの大きさが範囲外');
    }
    builder.beginPage(p - 1, width, height);
    const vt = asMatrix(viewport.transform);
    if (vt === null) throw new Error('viewport の行列が不正');
    for (const item of content.items) {
      if (!isTextItem(item)) continue;
      let fontId = fontIds.get(item.fontName);
      if (fontId === undefined) {
        const name = fontName(baseFontName(page, item.fontName));
        const cls = classifyFont(name);
        fontId = builder.addFont(name, cls.flags, cls.mathClass);
        fontIds.set(item.fontName, fontId);
      }
      addTextItem(
        builder,
        {
          str: item.str,
          transform: item.transform,
          width: item.width,
          fontId,
          style: Object.hasOwn(content.styles, item.fontName) ? content.styles[item.fontName] : undefined,
        },
        vt,
      );
    }
    builder.endPage();
    // 復号した画像などのページの資源を Worker に残さない（設計書 5 章「ページの後始末」）。
    page.cleanup();
  }
  return builder.build();
}
