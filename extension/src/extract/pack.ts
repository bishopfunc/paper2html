// 受け渡しの型を、設計書 6 章「`extracted` の並べ方」の Int32Array と Uint8Array に詰める。
// 並べ方の定数は shared/layout.ts にあり、Rust の crates/pdf2html-wasm/src/layout.rs と同じ値にする。

import {
  FONT_FIELDS,
  GLYPH_FIELDS,
  IMAGE_FIELDS,
  PAGE,
  PAGE_FIELDS,
  PATH_FIELDS,
  RULE_FIELDS,
  type Extracted,
  type MathClass,
} from '../shared/layout.ts';
import {
  MAX_FONTS,
  MAX_GLYPHS,
  MAX_IMAGES,
  MAX_IMAGES_PER_PAGE,
  MAX_PAGES,
  MAX_PATHS,
  MAX_RULES,
} from '../shared/limits.ts';

/** 上限を超えた（抽出 Worker は failed の limit を返す）。 */
export class LimitError extends Error {
  readonly item: string;
  readonly limit: number;
  constructor(item: string, limit: number) {
    // 文言に PDF の中身を入れない（docs/dev/security.md「秘密情報」）。
    super(`上限を超えた: ${item}`);
    this.item = item;
    this.limit = limit;
  }
}

/** 1/64 pt の整数の字形（設計書 5 章「受け渡しの型」の Glyph）。 */
export interface GlyphUnits {
  text: string;
  x: number;
  y: number;
  w: number;
  h: number;
  depth: number;
  fontId: number;
  size: number;
}

/** 1/64 pt の整数の矩形。 */
export interface RectUnits {
  x: number;
  y: number;
  w: number;
  h: number;
}

/** 1/64 pt の整数の画像（設計書 5 章「受け渡しの型」の ImageRef）。 */
export interface ImageUnits extends RectUnits {
  id: number;
  pixelWidth: number;
  pixelHeight: number;
}

interface OpenPage {
  index: number;
  width: number;
  height: number;
  skipped: number;
  glyphStart: number;
  ruleStart: number;
  pathStart: number;
  imageStart: number;
}

/** 受け渡しの型をページの順に積み、最後に extracted の並べ方に詰める。 */
export class ExtractBuilder {
  private readonly pages: number[] = [];
  private readonly glyphs: number[] = [];
  private readonly rules: number[] = [];
  private readonly paths: number[] = [];
  private readonly images: number[] = [];
  private readonly fonts: number[] = [];
  private readonly glyphTexts: string[] = [];
  private readonly fontNames: string[] = [];
  private open: OpenPage | null = null;

  /** Font を足し、その番号（列の中の位置）を返す。 */
  addFont(name: string, flags: number, mathClass: MathClass): number {
    const id = this.fontNames.length;
    if (id >= MAX_FONTS) throw new LimitError('fonts', MAX_FONTS);
    this.fonts.push(id, flags, mathClass);
    this.fontNames.push(name);
    return id;
  }

  /** ページを始める。width と height は 1/64 pt で、0 より大きい。 */
  beginPage(index: number, width: number, height: number): void {
    if (this.pages.length / PAGE_FIELDS >= MAX_PAGES) throw new LimitError('pages', MAX_PAGES);
    this.open = {
      index,
      width,
      height,
      skipped: 0,
      glyphStart: this.glyphTexts.length,
      ruleStart: this.rules.length / RULE_FIELDS,
      pathStart: this.paths.length / PATH_FIELDS,
      imageStart: this.images.length / IMAGE_FIELDS,
    };
  }

  /** 抽出 Worker が Glyph にしなかった字形を数える（PageInfo の skipped）。 */
  skip(count = 1): void {
    if (this.open !== null) this.open.skipped += count;
  }

  addGlyph(g: GlyphUnits): void {
    if (this.glyphTexts.length >= MAX_GLYPHS) throw new LimitError('glyphs', MAX_GLYPHS);
    this.glyphs.push(g.x, g.y, g.w, g.h, g.depth, g.fontId, g.size);
    this.glyphTexts.push(g.text);
  }

  addRule(r: RectUnits): void {
    if (this.rules.length / RULE_FIELDS >= MAX_RULES) throw new LimitError('rules', MAX_RULES);
    this.rules.push(r.x, r.y, r.w, r.h);
  }

  addPath(r: RectUnits): void {
    if (this.paths.length / PATH_FIELDS >= MAX_PATHS) throw new LimitError('paths', MAX_PATHS);
    this.paths.push(r.x, r.y, r.w, r.h);
  }

  /** これまでに足した ImageRef の数（次の ImageRef の id にする）。 */
  imageCount(): number {
    return this.images.length / IMAGE_FIELDS;
  }

  addImage(i: ImageUnits): void {
    if (this.images.length / IMAGE_FIELDS >= MAX_IMAGES) throw new LimitError('images', MAX_IMAGES);
    if (this.open !== null && this.images.length / IMAGE_FIELDS - this.open.imageStart >= MAX_IMAGES_PER_PAGE) {
      throw new LimitError('images-per-page', MAX_IMAGES_PER_PAGE);
    }
    this.images.push(i.id, i.x, i.y, i.w, i.h, i.pixelWidth, i.pixelHeight);
  }

  /** ページを終える。 */
  endPage(): void {
    const p = this.open;
    if (p === null) return;
    const v: number[] = new Array<number>(PAGE_FIELDS).fill(0);
    v[PAGE.INDEX] = p.index;
    v[PAGE.WIDTH] = p.width;
    v[PAGE.HEIGHT] = p.height;
    v[PAGE.SKIPPED] = p.skipped;
    v[PAGE.GLYPH_START] = p.glyphStart;
    v[PAGE.GLYPH_COUNT] = this.glyphTexts.length - p.glyphStart;
    v[PAGE.RULE_START] = p.ruleStart;
    v[PAGE.RULE_COUNT] = this.rules.length / RULE_FIELDS - p.ruleStart;
    v[PAGE.PATH_START] = p.pathStart;
    v[PAGE.PATH_COUNT] = this.paths.length / PATH_FIELDS - p.pathStart;
    v[PAGE.IMAGE_START] = p.imageStart;
    v[PAGE.IMAGE_COUNT] = this.images.length / IMAGE_FIELDS - p.imageStart;
    this.pages.push(...v);
    this.open = null;
  }

  /** extracted の並べ方に詰める。文字列は UTF-8 にし、区切りの位置はバイトで数える（設計書 6 章）。 */
  build(): Extracted {
    const encoder = new TextEncoder();
    const strings = [...this.glyphTexts, ...this.fontNames];
    const encoded = strings.map((s) => encoder.encode(s));
    const total = encoded.reduce((n, e) => n + e.length, 0);
    const bytes = new Uint8Array(total);
    const offsets = new Int32Array(strings.length + 1);
    let at = 0;
    encoded.forEach((e, i) => {
      bytes.set(e, at);
      at += e.length;
      offsets[i + 1] = at;
    });
    return {
      pages: Int32Array.from(this.pages),
      glyphs: Int32Array.from(this.glyphs),
      rules: Int32Array.from(this.rules),
      paths: Int32Array.from(this.paths),
      images: Int32Array.from(this.images),
      fonts: Int32Array.from(this.fonts),
      strings: bytes,
      offsets,
    };
  }
}

/** extracted の Int32Array と Uint8Array の buffer の列（postMessage で transfer するもの）。 */
export function transferables(e: Extracted): ArrayBuffer[] {
  const buffers = [e.pages, e.glyphs, e.rules, e.paths, e.images, e.fonts, e.strings, e.offsets].map(
    (a) => a.buffer,
  );
  return buffers.filter((b): b is ArrayBuffer => b instanceof ArrayBuffer);
}

/** 字形の数（PAGE_FIELDS などと同じく、テストと bench で使う）。 */
export function glyphCount(e: Extracted): number {
  return e.glyphs.length / GLYPH_FIELDS;
}

/** Font の数。 */
export function fontCount(e: Extracted): number {
  return e.fonts.length / FONT_FIELDS;
}
