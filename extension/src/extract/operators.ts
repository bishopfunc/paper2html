// 1 ページの getOperatorList の命令を順に解釈し、Glyph、Rule、まとめる前の PathBox、ImageRef を作る
// （設計書 5 章「受け渡しの型の作り方」「座標の決まり」、15 章 U3 の続きの結果）。
//
// 字形の位置は showText の引数の字形ごとの幅から求める。getTextContent の連なりの幅を文字数で割ると、
// `i` と `m` の幅の差の分だけ位置がずれ、数式の組み立てのしきい値（1 pt 前後）を超えうるため（15 章 U3）。
// 文字の位置の進め方は PDF の決まり（tx = ((w0 − Tj/1000) × Tfs + Tc + Tw) × Th）で、
// pdf.js の canvas.js の showText と同じ式にする。

import { MAX_COORD_ABS, MAX_RAW_PATHS_PER_PAGE, MAX_SAVE_DEPTH } from '../shared/limits.ts';
import { OP } from './ops.ts';
import { LimitError, type ExtractBuilder, type GlyphUnits } from './pack.ts';
import { classifyPath, type PageSize } from './paths.ts';
import { apply, asMatrix, multiply, rectUnits, toUnits, type Matrix, type UnitRect } from './round.ts';
import { glyphTextKind, truncateGlyphText } from './text.ts';

/** 水平とみなす、行列の回転の成分の許容（文字の大きさに対する比）。 */
const HORIZONTAL_TOLERANCE = 1e-3;
const IDENTITY: Matrix = [1, 0, 0, 1, 0, 0];
/** Int32Array に入る最大の整数。 */
const INT32_MAX = 2 ** 31 - 1;
/** 1 pt あたりの座標の単位（1/64 pt。round.ts の toUnits と同じ）。 */
const UNITS_PER_PT = 64;

/** 字形の位置と大きさを求めるのに要る、フォントの情報。 */
export interface FontInfo {
  /** Font の番号（列の中の位置）。 */
  id: number;
  /** フォントの行列の横の倍率（字形の幅の単位から em への換算。多くのフォントで 0.001）。 */
  widthScale: number;
  /** アセント（フォントサイズを 1 とした値、0 以上）。 */
  ascent: number;
  /** ディセンダ（フォントサイズを 1 とした値、0 以下）。 */
  descent: number;
  /** 縦書きのフォントか。 */
  vertical: boolean;
}

/** 1 ページの解釈に渡すもの。 */
export interface PageOperators {
  fnArray: ArrayLike<number>;
  argsArray: ArrayLike<unknown>;
  /** page.getViewport({ scale: 1 }) の transform。 */
  viewport: Matrix;
  /** ページの幅と高さ（pt）。 */
  size: PageSize;
  /** pdf.js の内部のフォント名から、フォントの情報を引く。 */
  font: (loadedName: string) => FontInfo;
  /**
   * paintImageXObject で見た画像の元の画素数（文書の全ページで共有し、解釈が書き足す）。
   * paintImageXObjectRepeat の引数には画素数がないので、ここから引く。
   */
  imageSizes: Map<string, readonly [number, number]>;
  /** imageSizes になかった画像の元の画素数を引く（解決済みの page.objs から）。引けなければ null。 */
  imageSize: (objId: string) => readonly [number, number] | null;
}

/** 描画の状態（save と restore、Form XObject で退避して戻すもの）。 */
interface GraphicsState {
  ctm: Matrix;
  lineWidth: number;
  fillVisible: boolean;
  font: FontInfo | null;
  fontSize: number;
  charSpacing: number;
  wordSpacing: number;
  hScale: number;
  leading: number;
  rise: number;
  textMatrix: Matrix;
  x: number;
  y: number;
  lineX: number;
  lineY: number;
  /**
   * クリップの範囲を含む矩形（viewport の座標、pt。[左, 上, 右, 下]）。クリップがなければ null。
   * Form XObject の BBox と、クリップのパスの外接矩形を重ねた範囲にする。パスの外接矩形はクリップの形を含むので、
   * この矩形の外にある字形は描かれない。
   */
  clip: readonly [number, number, number, number] | null;
}

function initialState(): GraphicsState {
  return {
    ctm: IDENTITY,
    // PDF の線幅の既定値は 1。
    lineWidth: 1,
    // PDF の塗りの色の既定値は黒。
    fillVisible: true,
    font: null,
    fontSize: 0,
    charSpacing: 0,
    wordSpacing: 0,
    hScale: 1,
    leading: 0,
    rise: 0,
    textMatrix: IDENTITY,
    x: 0,
    y: 0,
    lineX: 0,
    lineY: 0,
    clip: null,
  };
}

function num(v: unknown, fallback = 0): number {
  return typeof v === 'number' && Number.isFinite(v) ? v : fallback;
}

/** 線幅。PDF の線幅は 0 以上なので、負か有限でない値なら今の線幅のままにする。 */
function lineWidth(v: unknown, current: number): number {
  return typeof v === 'number' && Number.isFinite(v) && v >= 0 ? v : current;
}

function list(v: unknown): readonly unknown[] {
  return Array.isArray(v) ? v : [];
}

function isNumberList(v: unknown): v is ArrayLike<number> {
  return Array.isArray(v) || (ArrayBuffer.isView(v) && !(v instanceof DataView));
}

/** setFillRGBColor の引数（`#rrggbb`）が白か。 */
function isWhite(v: unknown): boolean {
  if (typeof v === 'string') return v.toLowerCase() === '#ffffff';
  if (isNumberList(v) && v.length === 3) return v[0] === 255 && v[1] === 255 && v[2] === 255;
  return false;
}

/** 正の整数で、Int32Array に入るもの（2^31 − 1 以下）。外れれば null。 */
function positiveInt(v: unknown): number | null {
  return typeof v === 'number' && Number.isInteger(v) && v > 0 && v <= INT32_MAX ? v : null;
}

function field(o: unknown, key: string): unknown {
  return typeof o === 'object' && o !== null ? Reflect.get(o, key) : undefined;
}

/**
 * 1 ページの命令を解釈し、Glyph、Rule、ImageRef を builder に足し、まとめる前の PathBox を返す。
 * builder のページは呼び出し側が始めて終える。
 * 水平でない文字、値が有限でない字形、幅と高さとフォントサイズが範囲外の字形、文字の対応がない字形は、
 * Glyph にせず skipped に数える。
 */
export function interpretPage(builder: ExtractBuilder, page: PageOperators): UnitRect[] {
  const boxes: UnitRect[] = [];
  const stack: GraphicsState[] = [];
  let s = initialState();
  const push = (): void => {
    if (stack.length >= MAX_SAVE_DEPTH) {
      // 6 章「上限」：pdf.js の解析の失敗として扱う。文言に PDF の中身を入れない。
      throw new Error('描画の状態の入れ子が上限を超えた');
    }
    stack.push({ ...s });
  };
  const pop = (): void => {
    const prev = stack.pop();
    // 釣り合わない restore は無視する（pdf.js の canvas.js と同じ）。
    if (prev !== undefined) s = prev;
  };
  // clip と eoClip の命令は、次の constructPath の経路をクリップにする（pdf.js は経路の前に clip の命令を置く）。
  let pendingClip = false;
  /** 1/64 pt の矩形を、クリップの範囲で切る。範囲と重ならなければ null。クリップがなければそのまま返す。 */
  const clipUnits = (r: UnitRect): UnitRect | null => {
    const c = s.clip;
    if (c === null) return r;
    const x0 = Math.max(r.x / UNITS_PER_PT, c[0]);
    const y0 = Math.max(r.y / UNITS_PER_PT, c[1]);
    const x1 = Math.min((r.x + r.w) / UNITS_PER_PT, c[2]);
    const y1 = Math.min((r.y + r.h) / UNITS_PER_PT, c[3]);
    // rectUnits は左右と上下を入れ替えて正の幅にするので、重ならないことは先に確かめる。
    if (x0 > x1 || y0 > y1) return null;
    return rectUnits(x0, y0, x1, y1);
  };
  /** 今の CTM で写した矩形 [x0, y0, x1, y1] を、クリップの範囲に重ねる。値が有限でなければ何もしない。 */
  const clipTo = (b: ArrayLike<number>): void => {
    const [x0, y0, x1, y1] = [b[0], b[1], b[2], b[3]];
    if (
      x0 === undefined ||
      y0 === undefined ||
      x1 === undefined ||
      y1 === undefined ||
      ![x0, y0, x1, y1].every((v) => Number.isFinite(v))
    ) {
      return;
    }
    const t = multiply(page.viewport, s.ctm);
    const corners = [apply(t, x0, y0), apply(t, x1, y0), apply(t, x0, y1), apply(t, x1, y1)];
    const xs = corners.map((c) => c[0]);
    const ys = corners.map((c) => c[1]);
    const r: [number, number, number, number] = [Math.min(...xs), Math.min(...ys), Math.max(...xs), Math.max(...ys)];
    const c = s.clip;
    s.clip = c === null ? r : [Math.max(c[0], r[0]), Math.max(c[1], r[1]), Math.min(c[2], r[2]), Math.min(c[3], r[3])];
  };
  const moveText = (x: number, y: number): void => {
    s.lineX += x;
    s.lineY += y;
    s.x = s.lineX;
    s.y = s.lineY;
  };
  const setFont = (name: unknown, size: unknown): void => {
    s.font = typeof name === 'string' ? page.font(name) : null;
    s.fontSize = num(size);
  };
  const addImage = (t: Matrix, pixelWidth: unknown, pixelHeight: unknown): void => {
    let pw = positiveInt(pixelWidth);
    let ph = positiveInt(pixelHeight);
    if (pw === null || ph === null) return;
    // 画像は単位正方形を CTM で写した範囲に描かれる。
    const corners = [apply(t, 0, 0), apply(t, 1, 0), apply(t, 0, 1), apply(t, 1, 1)];
    const xs = corners.map((p) => p[0]);
    const ys = corners.map((p) => p[1]);
    const r = rectUnits(Math.min(...xs), Math.min(...ys), Math.max(...xs), Math.max(...ys));
    if (r === null) return;
    // 画像の横の向きが写した後に縦になる（90 度か 270 度回っている）なら、画素数の縦と横を入れ替える。
    if (Math.abs(t[1]) > Math.abs(t[0])) [pw, ph] = [ph, pw];
    builder.addImage({ id: builder.imageCount(), ...r, pixelWidth: pw, pixelHeight: ph });
  };

  const showText = (glyphs: readonly unknown[]): void => {
    const font = s.font;
    const fs = s.fontSize;
    const th = s.hScale;
    const m = multiply(page.viewport, multiply(s.ctm, s.textMatrix));
    let adv = 0;
    let pending: GlyphUnits | null = null;
    const flush = (): void => {
      if (pending !== null) builder.addGlyph(pending);
      pending = null;
    };
    // Glyph にしない字形を挟んだら、直前の Glyph を確定させる。挟んだ後の結合文字を、離れた字形に足さないため。
    const skip = (): void => {
      flush();
      builder.skip();
    };
    for (const g of glyphs) {
      if (typeof g === 'number') {
        // TJ の数は、1000 分の 1 em の単位で左へ戻す量。
        if (Number.isFinite(g) && font !== null && !font.vertical) adv -= (g / 1000) * fs * th;
        continue;
      }
      const width = field(g, 'width');
      const unicode = field(g, 'unicode');
      const isSpace = field(g, 'isSpace') === true;
      if (font === null || typeof width !== 'number' || !Number.isFinite(width) || typeof unicode !== 'string') {
        skip();
        continue;
      }
      if (font.vertical) {
        // 縦書きは水平でない文字として扱う。
        if (glyphTextKind(unicode) === 'space') flush();
        else skip();
        continue;
      }
      const spacing = (isSpace ? s.wordSpacing : 0) + s.charSpacing;
      const glyphMatrix: Matrix = [fs * th, 0, 0, fs, s.x + adv, s.y + s.rise];
      adv += (width * font.widthScale * fs + spacing) * th;
      const kind = glyphTextKind(unicode);
      if (kind === 'space') {
        flush();
        continue;
      }
      if (kind === 'empty') {
        skip();
        continue;
      }
      const [a, b, c, d, e, f] = multiply(m, glyphMatrix);
      const size = Math.hypot(c, d);
      // クリップの外にある字形（中心がクリップの範囲の外）は描かれないので、Glyph にしない。
      // Attention Is All You Need（arXiv 1706.03762v7）の 13 ページ目の図では、Form XObject の BBox の外にある
      // 描かれない題の文字（`Input-Input Layer5`）が上の見出しと同じ高さに返り、見出しが図の範囲に入った（2026-12-07）。
      if (s.clip !== null) {
        const cx = e + (a * width * font.widthScale) / 2;
        const cy = f - ((font.ascent + font.descent) * size) / 2;
        const [l, t, r, btm] = s.clip;
        if (!(cx >= l && cx <= r && cy >= t && cy <= btm)) {
          skip();
          continue;
        }
      }
      // 水平の判定は viewport で写した後の行列で行う。y は下向きなので、上下が正しい文字では d が負になる。
      const horizontal =
        size > 0 &&
        a > 0 &&
        d < 0 &&
        Math.abs(b) <= HORIZONTAL_TOLERANCE * size &&
        Math.abs(c) <= HORIZONTAL_TOLERANCE * size;
      if (!horizontal) {
        skip();
        continue;
      }
      const x = toUnits(e);
      const y = toUnits(f);
      const w = toUnits(a * width * font.widthScale);
      const h = toUnits(font.ascent * size);
      const depth = toUnits(-font.descent * size);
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
        skip();
        continue;
      }
      const current: GlyphUnits | null = pending;
      if (kind === 'combining' && current !== null) {
        // 結合文字は直前の字形の text に足し、幅はその字形の右端まで広げる（2^24 を上限にする。round.ts の rectUnits と同じ理由）。
        current.text = truncateGlyphText(current.text + unicode);
        current.w = Math.min(MAX_COORD_ABS, Math.max(current.x + current.w, x + w) - current.x);
        continue;
      }
      flush();
      pending = { text: truncateGlyphText(unicode), x, y, w, h, depth, fontId: font.id, size: sz };
    }
    flush();
    s.x += adv;
  };

  const n = page.fnArray.length;
  for (let i = 0; i < n; i += 1) {
    const fn = page.fnArray[i];
    const args = list(page.argsArray[i]);
    switch (fn) {
      case OP.save:
        push();
        break;
      case OP.restore:
        pop();
        break;
      case OP.transform: {
        const t = asMatrix(args);
        if (t !== null) s.ctm = multiply(s.ctm, t);
        break;
      }
      case OP.paintFormXObjectBegin: {
        // PDF は Form XObject を描く前後で描画の状態を保存して戻す。
        push();
        const t = asMatrix(args[0]);
        if (t !== null) s.ctm = multiply(s.ctm, t);
        // Form XObject は BBox で切って描かれる（PDF 32000-1 の 8.10.1）。
        const bbox = args[1];
        if (isNumberList(bbox) && bbox.length === 4) clipTo(bbox);
        break;
      }
      case OP.clip:
      case OP.eoClip:
        pendingClip = true;
        break;
      case OP.paintFormXObjectEnd:
        pop();
        break;
      case OP.setLineWidth:
        s.lineWidth = lineWidth(args[0], s.lineWidth);
        break;
      case OP.setGState:
        for (const entry of args[0] === undefined ? [] : list(args[0])) {
          const [key, value] = list(entry);
          if (key === 'LW') s.lineWidth = lineWidth(value, s.lineWidth);
          if (key === 'Font') {
            const [name, size] = list(value);
            setFont(name, size);
          }
        }
        break;
      case OP.setFillRGBColor:
        s.fillVisible = !isWhite(args.length === 1 ? args[0] : args);
        break;
      case OP.setFillTransparent:
        s.fillVisible = false;
        break;
      case OP.setFillColorN:
        // パターンでの塗り。白かどうかを決められないので、見えるものとして扱う。
        s.fillVisible = true;
        break;
      case OP.beginText:
        s.textMatrix = IDENTITY;
        s.x = s.y = s.lineX = s.lineY = 0;
        break;
      case OP.setTextMatrix: {
        const t = asMatrix(args.length === 6 ? args : args[0]);
        if (t !== null) {
          s.textMatrix = t;
          s.x = s.y = s.lineX = s.lineY = 0;
        }
        break;
      }
      case OP.moveText:
        moveText(num(args[0]), num(args[1]));
        break;
      case OP.setLeadingMoveText:
        s.leading = num(args[1]);
        moveText(num(args[0]), num(args[1]));
        break;
      case OP.setLeading:
        s.leading = -num(args[0]);
        break;
      case OP.nextLine:
        moveText(0, s.leading);
        break;
      case OP.setCharSpacing:
        s.charSpacing = num(args[0]);
        break;
      case OP.setWordSpacing:
        s.wordSpacing = num(args[0]);
        break;
      case OP.setHScale:
        s.hScale = num(args[0], 100) / 100;
        break;
      case OP.setTextRise:
        s.rise = num(args[0]);
        break;
      case OP.setFont:
        setFont(args[0], args[1]);
        break;
      case OP.showText:
        showText(list(args[0]));
        break;
      case OP.constructPath: {
        // clip か eoClip の直後の経路の外接矩形（pdf.js が引数の 3 つ目に入れる [x0, y0, x1, y1]）。
        // 形の違う経路でも、次の経路に持ち越さないよう、ここで受け取る。
        const clipBox = pendingClip ? args[2] : null;
        pendingClip = false;
        const data = list(args[1])[0];
        if (typeof args[0] !== 'number' || !isNumberList(data)) break;
        const t = multiply(page.viewport, s.ctm);
        const r = classifyPath(args[0], data, { t, lineWidth: s.lineWidth, fillVisible: s.fillVisible }, page.size);
        // Rule と PathBox は、クリップの範囲で切る。範囲の外は描かれないので、外に出た部分を図や表の範囲に入れないため
        // （Attention Is All You Need の 13 ページ目の図で、BBox の外の凡例の四角が PathBox を見出しまで広げた、2026-12-07）。
        for (const rule of r.rules) {
          const c = clipUnits(rule);
          if (c !== null) builder.addRule(c);
        }
        for (const box of r.boxes) {
          const c = clipUnits(box);
          if (c === null) continue;
          if (boxes.length >= MAX_RAW_PATHS_PER_PAGE) throw new LimitError('paths', MAX_RAW_PATHS_PER_PAGE);
          boxes.push(c);
        }
        // `W S` のように同じ経路で描いてからクリップする PDF では、新しいクリップはその経路を描いた後に効くので、
        // 描く Rule と PathBox を作ってから狭める（PDF 32000-1 の 8.5.4。Codex のレビュー、PR #82）。
        if (isNumberList(clipBox) && clipBox.length === 4) clipTo(clipBox);
        break;
      }
      case OP.paintImageXObject: {
        // 画素数は命令の引数から取り、page.objs の解決を待たない（設計書 5 章「ImageRef」）。
        const [objId, pw, ph] = args;
        const w = positiveInt(pw);
        const h = positiveInt(ph);
        if (typeof objId === 'string' && w !== null && h !== null) page.imageSizes.set(objId, [w, h]);
        addImage(multiply(page.viewport, s.ctm), pw, ph);
        break;
      }
      case OP.paintInlineImageXObject:
      case OP.paintImageMaskXObject:
        addImage(multiply(page.viewport, s.ctm), field(args[0], 'width'), field(args[0], 'height'));
        break;
      case OP.paintImageXObjectRepeat: {
        // pdf.js が、同じ画像を同じ大きさで 3 回以上続けて描く命令をまとめたもの。
        const [objId, sx, sy, positions] = args;
        const dims = typeof objId === 'string' ? (page.imageSizes.get(objId) ?? page.imageSize(objId)) : null;
        if (dims === null || !isNumberList(positions)) break;
        for (let k = 0; k + 1 < positions.length; k += 2) {
          // 値が有限でない位置と倍率の画像は捨てる（5 章「座標の決まり」）。
          const local = asMatrix([sx, 0, 0, sy, positions[k], positions[k + 1]]);
          if (local === null) continue;
          addImage(multiply(page.viewport, multiply(s.ctm, local)), dims[0], dims[1]);
        }
        break;
      }
      default:
        break;
    }
  }
  return boxes;
}
