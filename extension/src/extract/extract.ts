// pdf.js の文書から受け渡しの型を作る（設計書 5 章「受け渡しの型の作り方」、6 章「`extracted` の並べ方」、ADR-0002）。
//
// 字形、Rule、PathBox、ImageRef は、どれもページごとの getOperatorList の命令から作る（operators.ts）。
// getTextContent は呼ばない。showText の引数から字形ごとの幅と Unicode を取れることを確かめたため（15 章 U3 の続き）。
// pdf.js の実体（PDFDocumentProxy）に頼らず、使う形だけを型にする。抽出を Node の pdfjs-dist（legacy）で
// テストするとき、同じ関数に legacy の文書を渡せるようにするため。

import type { Extracted } from '../shared/layout.ts';
import { MAX_OPERATORS_PER_PAGE, MAX_PAGES } from '../shared/limits.ts';
import { classifyFont, fontName } from './fonts.ts';
import { mergeBoxes } from './merge.ts';
import { interpretPage, type FontInfo } from './operators.ts';
import { ANNOTATION_MODE_DISABLE } from './ops.ts';
import { ExtractBuilder, LimitError } from './pack.ts';
import { asMatrix, toUnits } from './round.ts';

/** フォントからアセントとディセンダを引けないときの値（設計書 5 章「Glyph の分け方」、初期値）。 */
export const DEFAULT_ASCENT = 0.75;
export const DEFAULT_DESCENT = -0.25;
/** フォントの行列がないか不正なときの、字形の幅の単位から em への換算（PDF の既定のフォントの行列）。 */
const DEFAULT_WIDTH_SCALE = 0.001;

/** pdf.js の PDFObjects のうち使う形。 */
export interface ObjectsLike {
  has(id: string): boolean;
  get(id: string): unknown;
}

/** pdf.js の PDFPageProxy のうち使う形。 */
export interface PageLike {
  getViewport(params: { scale: number }): { width: number; height: number; transform: unknown };
  getOperatorList(params: { annotationMode: number }): Promise<{
    fnArray: ArrayLike<number>;
    argsArray: ArrayLike<unknown>;
  }>;
  commonObjs: ObjectsLike;
  objs: ObjectsLike;
  cleanup(): unknown;
}

/** pdf.js の PDFDocumentProxy のうち使う形。 */
export interface DocumentLike {
  numPages: number;
  getPage(pageNumber: number): Promise<PageLike>;
}

function finiteOr(v: unknown, fallback: number): number {
  return typeof v === 'number' && Number.isFinite(v) ? v : fallback;
}

/** pdf.js のフォントのオブジェクトから、アセントとディセンダを決める。 */
export function fontMetrics(font: unknown): { ascent: number; descent: number } {
  const ascent: unknown = typeof font === 'object' && font !== null ? Reflect.get(font, 'ascent') : undefined;
  const descent: unknown = typeof font === 'object' && font !== null ? Reflect.get(font, 'descent') : undefined;
  // アセントが負か、ディセンダが正か、高さが 0 のフォントでは、字形の高さか深さが負か 0 になり字形がすべて捨てられるので、
  // 既定の値にする。
  if (
    typeof ascent !== 'number' ||
    typeof descent !== 'number' ||
    !Number.isFinite(ascent) ||
    !Number.isFinite(descent) ||
    ascent < 0 ||
    descent > 0 ||
    ascent - descent <= 0
  ) {
    return { ascent: DEFAULT_ASCENT, descent: DEFAULT_DESCENT };
  }
  return { ascent, descent };
}

/** objs から id のオブジェクトを引く。ないか、まだ解決されていなければ null（解決を待たず、例外にしない）。 */
function resolved(objs: ObjectsLike, id: string): unknown {
  try {
    return objs.has(id) ? objs.get(id) : null;
  } catch {
    // pdf.js の PDFObjects.get は、まだ解決されていないオブジェクトで例外を投げる。
    return null;
  }
}

/** 解決済みの page.objs の画像の画素数。まだ解決されていなければ null（解決を待たない）。 */
function resolvedImageSize(objs: ObjectsLike, objId: string): readonly [number, number] | null {
  const img = resolved(objs, objId);
  if (typeof img !== 'object' || img === null) return null;
  const w: unknown = Reflect.get(img, 'width');
  const h: unknown = Reflect.get(img, 'height');
  return typeof w === 'number' && typeof h === 'number' ? [w, h] : null;
}

/**
 * 文書の全ページから受け渡しの型を作る。上限を超えたら LimitError を投げる。
 * @param onPage 1 ページを処理し終えるたびに、処理し終えたページの数と文書のページの数で呼ぶ（viewer の進み具合の表示）。
 */
export async function extractDocument(
  doc: DocumentLike,
  onPage?: (done: number, total: number) => void,
): Promise<Extracted> {
  if (doc.numPages > MAX_PAGES) throw new LimitError('pages', MAX_PAGES);
  const builder = new ExtractBuilder();
  // pdf.js の内部のフォント名（loadedName）から、フォントの情報へ。フォントは文書で共有される（commonObjs）。
  const fonts = new Map<string, FontInfo>();
  const imageSizes = new Map<string, readonly [number, number]>();
  for (let p = 1; p <= doc.numPages; p += 1) {
    const page = await doc.getPage(p);
    try {
      const viewport = page.getViewport({ scale: 1 });
      const width = toUnits(viewport.width);
      const height = toUnits(viewport.height);
      const vt = asMatrix(viewport.transform);
      if (width === null || height === null || width <= 0 || height <= 0 || vt === null) {
        // 13 章「pdf.js の解析の失敗」。文言に PDF の中身を入れない。
        throw new Error('ページの大きさが範囲外');
      }
      // 注釈は描かない。注釈の見た目（フォームの文字など）は本文ではなく、図を描くときも描かないため（render.ts と同じ）。
      const ops = await page.getOperatorList({ annotationMode: ANNOTATION_MODE_DISABLE });
      if (ops.fnArray.length > MAX_OPERATORS_PER_PAGE) {
        throw new LimitError('operators', MAX_OPERATORS_PER_PAGE);
      }
      const font = (loadedName: string): FontInfo => {
        const known = fonts.get(loadedName);
        if (known !== undefined) return known;
        // フォントは getOperatorList の後に commonObjs から引く。引けなければ例外にせず、名前のないフォントにする。
        const obj = resolved(page.commonObjs, loadedName);
        const rawName: unknown = typeof obj === 'object' && obj !== null ? Reflect.get(obj, 'name') : undefined;
        const name = fontName(typeof rawName === 'string' ? rawName : '');
        const cls = classifyFont(name);
        const matrix: unknown = typeof obj === 'object' && obj !== null ? Reflect.get(obj, 'fontMatrix') : undefined;
        const m0 = Array.isArray(matrix) || ArrayBuffer.isView(matrix) ? (matrix as ArrayLike<unknown>)[0] : undefined;
        const widthScale = finiteOr(m0, DEFAULT_WIDTH_SCALE);
        const vertical = typeof obj === 'object' && obj !== null && Reflect.get(obj, 'vertical') === true;
        const info: FontInfo = {
          id: builder.addFont(name, cls.flags, cls.mathClass),
          widthScale: widthScale === 0 ? DEFAULT_WIDTH_SCALE : widthScale,
          ...fontMetrics(obj),
          vertical,
        };
        fonts.set(loadedName, info);
        return info;
      };
      builder.beginPage(p - 1, width, height);
      const raw = interpretPage(builder, {
        fnArray: ops.fnArray,
        argsArray: ops.argsArray,
        viewport: vt,
        size: { width: viewport.width, height: viewport.height },
        font,
        imageSizes,
        imageSize: (objId) => resolvedImageSize(page.objs, objId),
      });
      for (const box of mergeBoxes(raw)) builder.addPath(box);
      builder.endPage();
    } finally {
      // 復号した画像などのページの資源を Worker に残さない（設計書 5 章「ページの後始末」）。途中で上限を超えたときも解放する。
      page.cleanup();
    }
    onPage?.(p, doc.numPages);
  }
  return builder.build();
}
