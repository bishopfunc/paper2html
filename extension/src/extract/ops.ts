// pdf.js の getOperatorList の命令の番号と、constructPath の描き方の番号（pdfjs-dist 6.5.438 の OPS と DrawOPS）。
// 抽出 Worker の解釈を、pdf.js を読み込まずに Node でテストできるよう、使う番号だけをここに写す。
// 値が pdf.js と食い違わないことは extension/test/extract-pdfjs.test.ts が pdfjs-dist の OPS と比べて確かめる。

export const OP = {
  setLineWidth: 2,
  setGState: 9,
  save: 10,
  restore: 11,
  transform: 12,
  stroke: 20,
  closeStroke: 21,
  fill: 22,
  eoFill: 23,
  fillStroke: 24,
  eoFillStroke: 25,
  closeFillStroke: 26,
  closeEOFillStroke: 27,
  endPath: 28,
  clip: 29,
  eoClip: 30,
  beginText: 31,
  endText: 32,
  setCharSpacing: 33,
  setWordSpacing: 34,
  setHScale: 35,
  setLeading: 36,
  setFont: 37,
  setTextRise: 39,
  moveText: 40,
  setLeadingMoveText: 41,
  setTextMatrix: 42,
  nextLine: 43,
  showText: 44,
  setFillColorN: 55,
  setFillRGBColor: 59,
  paintFormXObjectBegin: 74,
  paintFormXObjectEnd: 75,
  paintImageMaskXObject: 83,
  paintImageXObject: 85,
  paintInlineImageXObject: 86,
  paintImageXObjectRepeat: 88,
  constructPath: 91,
  setFillTransparent: 93,
} as const;

/** constructPath の経路の命令（pdf.js の DrawOPS）。 */
export const DRAW = {
  moveTo: 0,
  lineTo: 1,
  curveTo: 2,
  quadraticCurveTo: 3,
  closePath: 4,
} as const;

/** 注釈を描かない（pdf.js の AnnotationMode.DISABLE）。 */
export const ANNOTATION_MODE_DISABLE = 0;
