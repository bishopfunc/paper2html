// viewer と抽出 Worker の間のメッセージの型と、受け取る側の検査（設計書 6 章「viewer と抽出 Worker」）。
// 受け取る側は type を許可リストで確かめ、リストにない type と、形の違うメッセージを捨てる（null を返す）。
// メッセージを足したら、型と、parseWorkerRequest か parseWorkerResponse の許可リストと上限を直す（AGENTS.md「コード」）。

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
import {
  MAX_FONTS,
  MAX_GLYPHS,
  MAX_IMAGES,
  MAX_PAGES,
  MAX_PATHS,
  MAX_PDF_BYTES,
  MAX_REGIONS_PER_RENDER,
  MAX_RENDER_PX,
  MAX_RENDERED_BLOB_BYTES,
  MAX_RULES,
} from './limits.ts';

/** pdf.js の資源の URL（設計書 5 章「pdf.js の設定」）。ディレクトリの URL は末尾が `/`。 */
export interface PdfjsResources {
  cMapUrl: string;
  standardFontDataUrl: string;
  wasmUrl: string;
  workerSrc: string;
}

/** 1/64 pt の矩形。 */
export interface RectUnits {
  x: number;
  y: number;
  w: number;
  h: number;
}

/** 描く対象の種類。 */
export type RegionKind = 'figure' | 'math';

/** viewer → Worker：PDF を開いて抽出する。 */
export interface ExtractRequest {
  type: 'extract';
  pdf: ArrayBuffer;
  resources: PdfjsResources;
}

/** viewer → Worker：作り直した Worker に PDF を開かせる（抽出はしない）。 */
export interface OpenRequest {
  type: 'open';
  pdf: ArrayBuffer;
  resources: PdfjsResources;
}

/** viewer → Worker：PDF を開き、ページの数を返す（ページごとの抽出の並列。設計書 6 章、ADR-0011）。 */
export interface LoadRequest {
  type: 'load';
  pdf: ArrayBuffer;
  resources: PdfjsResources;
}

/** viewer → Worker：load で開いた文書の、ページの番号（0 から数える）が start 以上 end 未満のページを抽出する。 */
export interface ExtractPagesRequest {
  type: 'extractPages';
  requestId: number;
  start: number;
  end: number;
}

/**
 * viewer → Worker：処理中の extractPages（requestId）の終わりを end まで縮める（設計書 6 章「ページごとの抽出の並列」、ADR-0022）。
 * 手の空いた Worker に、残りのページを引き取らせるために送る。Worker は、始めたページまでは縮めず、実際の終わりを pagesLimited で返す。
 */
export interface LimitPagesRequest {
  type: 'limitPages';
  requestId: number;
  end: number;
}

/** 描く範囲（1/64 pt）と、描く幅と高さ（px）。 */
export interface RegionSpec {
  rect: RectUnits;
  width: number;
  height: number;
}

/**
 * viewer → Worker：同じページの範囲を、まとめて描く（設計書 7 章「描き方」、ADR-0024）。
 * Worker は、範囲を合わせた矩形を 1 回描いてから範囲ごとに切り分け、regionsRendered で regions と同じ順に返す。
 */
export interface RenderRegionsRequest {
  type: 'renderRegions';
  requestId: number;
  page: number;
  regions: RegionSpec[];
}

export type WorkerRequest =
  | ExtractRequest
  | OpenRequest
  | LoadRequest
  | ExtractPagesRequest
  | LimitPagesRequest
  | RenderRegionsRequest;

/** Worker → viewer：抽出の結果。 */
export interface ExtractedResponse {
  type: 'extracted';
  data: Extracted;
}

/** Worker → viewer：load で開いた文書のページの数。 */
export interface LoadedResponse {
  type: 'loaded';
  numPages: number;
}

/** Worker → viewer：extractPages の結果。そのかたまりだけで閉じた受け渡しの型（設計書 6 章「ページごとの抽出の並列」）。 */
export interface PagesExtractedResponse {
  type: 'pagesExtracted';
  requestId: number;
  data: Extracted;
}

/** Worker → viewer：limitPages で縮めた後の、処理中の extractPages の終わり（ADR-0022）。 */
export interface PagesLimitedResponse {
  type: 'pagesLimited';
  requestId: number;
  end: number;
}

/** Worker → viewer：描いた画像。blobs は renderRegions の regions と同じ順で、描けなかった範囲は null。 */
export interface RegionsRenderedResponse {
  type: 'regionsRendered';
  requestId: number;
  blobs: (Blob | null)[];
}

/**
 * 失敗の種類（設計書 13 章の行に対応する）。
 * - parse：pdf.js の解析の失敗
 * - password：パスワードの要る PDF
 * - limit：6 章「上限」で「変換しない」とした項目が上限を超えた
 * - render：図の描画の失敗
 */
export type FailureKind = 'parse' | 'password' | 'limit' | 'render';

/** Worker → viewer：失敗。 */
export interface FailedResponse {
  type: 'failed';
  kind: FailureKind;
  /** renderRegions の失敗では必ず入れ、extractPages の失敗（parse か limit）でも入れる。extract、open、load の失敗では入れない。 */
  requestId?: number;
  /** limit のとき、超えた項目（convert.ts の LIMIT_LABELS のキー）。 */
  limitItem?: string;
  /** limit のとき、上限の値。 */
  limit?: number;
}

/** Worker → viewer：抽出の途中経過。done は処理し終えたページの数、total は文書のページの数（extract の間だけ送る）。 */
export interface ProgressResponse {
  type: 'progress';
  done: number;
  total: number;
}

export type WorkerResponse =
  | ExtractedResponse
  | LoadedResponse
  | PagesExtractedResponse
  | PagesLimitedResponse
  | RegionsRenderedResponse
  | FailedResponse
  | ProgressResponse;

/** extractPages で頼んだページの範囲（ページの番号は 0 から数え、start 以上 end 未満）。 */
export interface PageRange {
  start: number;
  end: number;
}

const FAILURE_KINDS: readonly string[] = ['parse', 'password', 'limit', 'render'];

function isRecord(v: unknown): v is Record<string, unknown> {
  return typeof v === 'object' && v !== null && !Array.isArray(v);
}

function isIndex(v: unknown): v is number {
  return typeof v === 'number' && Number.isSafeInteger(v) && v >= 0;
}

function isInt32(v: unknown): v is number {
  return typeof v === 'number' && Number.isInteger(v) && v >= -(2 ** 31) && v < 2 ** 31;
}

/** 資源の URL が、同じオリジンの URL か（設計書 6 章：Worker は自分のオリジンと違う URL を捨てる）。 */
function parseResources(v: unknown, origin: string): PdfjsResources | null {
  if (!isRecord(v)) return null;
  const keys = ['cMapUrl', 'standardFontDataUrl', 'wasmUrl', 'workerSrc'] as const;
  const out: Partial<Record<(typeof keys)[number], string>> = {};
  for (const key of keys) {
    const raw = v[key];
    if (typeof raw !== 'string') return null;
    let url: URL;
    try {
      url = new URL(raw);
    } catch {
      return null;
    }
    // chrome-extension: の URL の origin は実行環境によって "null" になるので、スキームとホストから比べる。
    if (`${url.protocol}//${url.host}` !== origin) return null;
    // 空のクエリ（末尾の ?）と空のフラグメント（末尾の #）は search と hash が空になるので、href でも確かめる。
    if (url.username !== '' || url.password !== '' || url.href.includes('?') || url.href.includes('#')) {
      return null;
    }
    out[key] = url.href;
  }
  const { cMapUrl, standardFontDataUrl, wasmUrl, workerSrc } = out;
  if (
    cMapUrl === undefined ||
    standardFontDataUrl === undefined ||
    wasmUrl === undefined ||
    workerSrc === undefined
  ) {
    return null;
  }
  if (!cMapUrl.endsWith('/') || !standardFontDataUrl.endsWith('/') || !wasmUrl.endsWith('/')) {
    return null;
  }
  return { cMapUrl, standardFontDataUrl, wasmUrl, workerSrc };
}

function parseRect(v: unknown): RectUnits | null {
  if (!isRecord(v)) return null;
  const { x, y, w, h } = v;
  if (!isInt32(x) || !isInt32(y) || !isInt32(w) || !isInt32(h) || w < 0 || h < 0) return null;
  return { x, y, w, h };
}

function parseRegionSpec(v: unknown): RegionSpec | null {
  if (!isRecord(v)) return null;
  const { width, height } = v;
  const rect = parseRect(v['rect']);
  if (
    rect === null ||
    !isIndex(width) ||
    !isIndex(height) ||
    width < 1 ||
    height < 1 ||
    width > MAX_RENDER_PX ||
    height > MAX_RENDER_PX
  ) {
    return null;
  }
  return { rect, width, height };
}

/**
 * Worker が受け取るメッセージを確かめる。
 * @param origin Worker のオリジン（self.location.origin）。資源の URL はこのオリジンに限る。
 */
export function parseWorkerRequest(data: unknown, origin: string): WorkerRequest | null {
  if (!isRecord(data)) return null;
  switch (data['type']) {
    case 'extract':
    case 'open':
    case 'load': {
      const pdf = data['pdf'];
      if (!(pdf instanceof ArrayBuffer) || pdf.byteLength === 0 || pdf.byteLength > MAX_PDF_BYTES) {
        return null;
      }
      const resources = parseResources(data['resources'], origin);
      if (resources === null) return null;
      return { type: data['type'], pdf, resources };
    }
    case 'extractPages': {
      const { requestId, start, end } = data;
      if (!isIndex(requestId) || !isIndex(start) || !isIndex(end) || start >= end || end > MAX_PAGES) return null;
      return { type: 'extractPages', requestId, start, end };
    }
    case 'limitPages': {
      const { requestId, end } = data;
      if (!isIndex(requestId) || !isIndex(end) || end < 1 || end > MAX_PAGES) return null;
      return { type: 'limitPages', requestId, end };
    }
    case 'renderRegions': {
      const { requestId, page, regions } = data;
      if (
        !isIndex(requestId) ||
        !isIndex(page) ||
        page >= MAX_PAGES ||
        !Array.isArray(regions) ||
        regions.length < 1 ||
        regions.length > MAX_REGIONS_PER_RENDER
      ) {
        return null;
      }
      const specs: RegionSpec[] = [];
      for (const region of regions as unknown[]) {
        const spec = parseRegionSpec(region);
        if (spec === null) return null;
        specs.push(spec);
      }
      return { type: 'renderRegions', requestId, page, regions: specs };
    }
    default:
      return null;
  }
}

function int32Records(v: unknown, fields: number, max: number): v is Int32Array {
  return v instanceof Int32Array && v.length % fields === 0 && v.length / fields <= max;
}

/** extracted の中身の形と大きさを確かめる。中身の範囲は pdf2html-wasm とコアが確かめ直す（設計書 6 章「viewer とコア」）。 */
export function isExtracted(v: unknown): v is Extracted {
  if (!isRecord(v)) return false;
  const { pages, glyphs, rules, paths, images, fonts, strings, offsets } = v;
  if (
    !int32Records(pages, PAGE_FIELDS, MAX_PAGES) ||
    !int32Records(glyphs, GLYPH_FIELDS, MAX_GLYPHS) ||
    !int32Records(rules, RULE_FIELDS, MAX_RULES) ||
    !int32Records(paths, PATH_FIELDS, MAX_PATHS) ||
    !int32Records(images, IMAGE_FIELDS, MAX_IMAGES) ||
    !int32Records(fonts, FONT_FIELDS, MAX_FONTS) ||
    !(strings instanceof Uint8Array) ||
    !(offsets instanceof Int32Array)
  ) {
    return false;
  }
  return offsets.length === glyphs.length / GLYPH_FIELDS + fonts.length / FONT_FIELDS + 1;
}

/**
 * pagesExtracted のかたまりが、頼んだ範囲のページを、かたまりの中で閉じた形で持つか（設計書 6 章「ページごとの抽出の並列」）。
 * viewer がかたまりをつなぐとき（shared/merge-extracted.ts）に頼る次の前提を確かめる。
 * - PageInfo の数が範囲のページの数で、index が start から 1 ずつ増える。
 * - 各列の始まりの位置が、かたまりの中の 0 から隙間なく続き、数の和が列の長さと合う。
 * - ImageRef の id がかたまりの中の 0 からの通し番号で、Glyph の font_id がかたまりの Font の数より小さい。
 * - 文字列の区切りが 0 から減らずに続き、最後がバイト列の長さである。
 */
export function isExtractedChunk(v: unknown, range: PageRange): v is Extracted {
  if (!isExtracted(v)) return false;
  const { pages, glyphs, images, fonts, strings, offsets } = v;
  const pageCount = pages.length / PAGE_FIELDS;
  if (pageCount !== range.end - range.start) return false;
  const columns = [
    [PAGE.GLYPH_START, PAGE.GLYPH_COUNT, glyphs.length / GLYPH_FIELDS],
    [PAGE.RULE_START, PAGE.RULE_COUNT, v.rules.length / RULE_FIELDS],
    [PAGE.PATH_START, PAGE.PATH_COUNT, v.paths.length / PATH_FIELDS],
    [PAGE.IMAGE_START, PAGE.IMAGE_COUNT, images.length / IMAGE_FIELDS],
  ] as const;
  const next = [0, 0, 0, 0];
  for (let i = 0; i < pageCount; i += 1) {
    const base = i * PAGE_FIELDS;
    if (pages[base + PAGE.INDEX] !== range.start + i) return false;
    for (let c = 0; c < columns.length; c += 1) {
      const [startField, countField] = columns[c] ?? [0, 0];
      const at = pages[base + startField] ?? -1;
      const count = pages[base + countField] ?? -1;
      if (at !== next[c] || count < 0) return false;
      next[c] = at + count;
    }
  }
  if (columns.some(([, , total], c) => next[c] !== total)) return false;
  for (let i = 0; i < images.length / IMAGE_FIELDS; i += 1) {
    if (images[i * IMAGE_FIELDS] !== i) return false;
  }
  const fontCount = fonts.length / FONT_FIELDS;
  for (let i = 5; i < glyphs.length; i += GLYPH_FIELDS) {
    const id = glyphs[i] ?? -1;
    if (id < 0 || id >= fontCount) return false;
  }
  if (offsets[0] !== 0 || offsets[offsets.length - 1] !== strings.length) return false;
  for (let i = 1; i < offsets.length; i += 1) {
    if ((offsets[i] ?? -1) < (offsets[i - 1] ?? 0)) return false;
  }
  return true;
}

/**
 * viewer が受け取るメッセージを確かめる。許可リストは extracted、loaded、pagesExtracted、pagesLimited、regionsRendered、failed、progress。
 * progress は、type、done、total のほかのキーがなく、ページの数が 1 以上 MAX_PAGES 以下で、
 * 処理し終えた数がページの数以下のときだけ受け取る。
 * @param pending 送った renderRegions の要求の ID と、頼んだ範囲の数。regionsRendered と、render の failed は、この中の ID のときだけ受け取り、
 *   regionsRendered の blobs は頼んだ範囲の数と同じ長さのときだけ受け取る。
 * @param pagesPending 送った extractPages の要求の ID と範囲。pagesExtracted、pagesLimited と、要求の ID のある parse と limit の failed は、
 *   この中の ID のときだけ受け取る。
 */
export function parseWorkerResponse(
  data: unknown,
  pending: ReadonlyMap<number, number>,
  pagesPending: ReadonlyMap<number, PageRange> = new Map(),
): WorkerResponse | null {
  if (!isRecord(data)) return null;
  switch (data['type']) {
    case 'extracted': {
      const extracted = data['data'];
      return isExtracted(extracted) ? { type: 'extracted', data: extracted } : null;
    }
    case 'loaded': {
      const { numPages } = data;
      // 0 ページの文書は、逐次の抽出と同じく空の受け渡しの型にする（コアが 13 章の失敗にする）。
      if (!isIndex(numPages) || numPages > MAX_PAGES) return null;
      return { type: 'loaded', numPages };
    }
    case 'pagesExtracted': {
      const { requestId } = data;
      if (!isIndex(requestId)) return null;
      const range = pagesPending.get(requestId);
      const extracted = data['data'];
      if (range === undefined || !isExtractedChunk(extracted, range)) return null;
      return { type: 'pagesExtracted', requestId, data: extracted };
    }
    case 'pagesLimited': {
      // 縮めた終わりは、頼んだ範囲の中で、少なくとも 1 ページを残す（Worker は始めたページまでは縮めない）。
      const { requestId, end } = data;
      if (!isIndex(requestId) || !isIndex(end)) return null;
      const range = pagesPending.get(requestId);
      if (range === undefined || end <= range.start || end > range.end) return null;
      return { type: 'pagesLimited', requestId, end };
    }
    case 'regionsRendered': {
      const { requestId, blobs } = data;
      if (!isIndex(requestId) || !Array.isArray(blobs) || blobs.length !== pending.get(requestId)) return null;
      const out: (Blob | null)[] = [];
      for (const blob of blobs as unknown[]) {
        if (blob === null) {
          out.push(null);
          continue;
        }
        if (
          !(blob instanceof Blob) ||
          (blob.type !== 'image/webp' && blob.type !== 'image/png') ||
          blob.size > MAX_RENDERED_BLOB_BYTES
        ) {
          return null;
        }
        out.push(blob);
      }
      return { type: 'regionsRendered', requestId, blobs: out };
    }
    case 'failed': {
      const { kind, requestId, limitItem, limit } = data;
      if (typeof kind !== 'string' || !FAILURE_KINDS.includes(kind)) return null;
      const out: FailedResponse = { type: 'failed', kind: kind as FailureKind };
      // 描画の失敗は要求の ID を必ず持つ。extractPages の失敗（parse か limit）は持ち、extract、open、load の失敗は持たない。
      if (kind === 'render') {
        if (!isIndex(requestId) || !pending.has(requestId)) return null;
        out.requestId = requestId;
      } else if (requestId !== undefined) {
        if (kind === 'password' || !isIndex(requestId) || !pagesPending.has(requestId)) return null;
        out.requestId = requestId;
      }
      if (kind === 'limit') {
        if (typeof limitItem !== 'string' || !isIndex(limit)) return null;
        out.limitItem = limitItem;
        out.limit = limit;
      }
      return out;
    }
    case 'progress': {
      const { done, total } = data;
      // 途中経過は回数が多く、中身を使わないので、決めた 3 つのほかのキーを持つものは捨てる。
      if (Object.keys(data).length !== 3) return null;
      if (!isIndex(done) || !isIndex(total) || total < 1 || total > MAX_PAGES || done > total) return null;
      return { type: 'progress', done, total };
    }
    default:
      return null;
  }
}
