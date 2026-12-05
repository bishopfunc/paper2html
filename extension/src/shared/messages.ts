// viewer と抽出 Worker の間のメッセージの型と、受け取る側の検査（設計書 6 章「viewer と抽出 Worker」）。
// 受け取る側は type を許可リストで確かめ、リストにない type と、形の違うメッセージを捨てる（null を返す）。
// メッセージを足したら、型と、parseWorkerRequest か parseWorkerResponse の許可リストと上限を直す（AGENTS.md「コード」）。

import {
  FONT_FIELDS,
  GLYPH_FIELDS,
  IMAGE_FIELDS,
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

/** viewer → Worker：ページの一部を描く。 */
export interface RenderRegionRequest {
  type: 'renderRegion';
  requestId: number;
  kind: RegionKind;
  index: number;
  page: number;
  rect: RectUnits;
  width: number;
  height: number;
}

export type WorkerRequest = ExtractRequest | OpenRequest | RenderRegionRequest;

/** Worker → viewer：抽出の結果。 */
export interface ExtractedResponse {
  type: 'extracted';
  data: Extracted;
}

/** Worker → viewer：描いた画像。 */
export interface RegionRenderedResponse {
  type: 'regionRendered';
  requestId: number;
  kind: RegionKind;
  index: number;
  blob: Blob;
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
  /** renderRegion の失敗のときだけ入れる。 */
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

export type WorkerResponse = ExtractedResponse | RegionRenderedResponse | FailedResponse | ProgressResponse;

const FAILURE_KINDS: readonly string[] = ['parse', 'password', 'limit', 'render'];
const REGION_KINDS: readonly string[] = ['figure', 'math'];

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

/**
 * Worker が受け取るメッセージを確かめる。
 * @param origin Worker のオリジン（self.location.origin）。資源の URL はこのオリジンに限る。
 */
export function parseWorkerRequest(data: unknown, origin: string): WorkerRequest | null {
  if (!isRecord(data)) return null;
  switch (data['type']) {
    case 'extract':
    case 'open': {
      const pdf = data['pdf'];
      if (!(pdf instanceof ArrayBuffer) || pdf.byteLength === 0 || pdf.byteLength > MAX_PDF_BYTES) {
        return null;
      }
      const resources = parseResources(data['resources'], origin);
      if (resources === null) return null;
      return { type: data['type'], pdf, resources };
    }
    case 'renderRegion': {
      const { requestId, kind, index, page, width, height } = data;
      const rect = parseRect(data['rect']);
      if (
        !isIndex(requestId) ||
        typeof kind !== 'string' ||
        !REGION_KINDS.includes(kind) ||
        !isIndex(index) ||
        !isIndex(page) ||
        page >= MAX_PAGES ||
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
      return {
        type: 'renderRegion',
        requestId,
        kind: kind as RegionKind,
        index,
        page,
        rect,
        width,
        height,
      };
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
 * viewer が受け取るメッセージを確かめる。許可リストは extracted、regionRendered、failed、progress。
 * progress は、type、done、total のほかのキーがなく、ページの数が 1 以上 MAX_PAGES 以下で、
 * 処理し終えた数がページの数以下のときだけ受け取る。
 * @param pending 送った renderRegion の要求の ID。regionRendered と、要求の ID のある failed は、この中の ID のときだけ受け取る。
 */
export function parseWorkerResponse(
  data: unknown,
  pending: ReadonlySet<number>,
): WorkerResponse | null {
  if (!isRecord(data)) return null;
  switch (data['type']) {
    case 'extracted': {
      const extracted = data['data'];
      return isExtracted(extracted) ? { type: 'extracted', data: extracted } : null;
    }
    case 'regionRendered': {
      const { requestId, kind, index, blob } = data;
      if (
        !isIndex(requestId) ||
        !pending.has(requestId) ||
        typeof kind !== 'string' ||
        !REGION_KINDS.includes(kind) ||
        !isIndex(index) ||
        !(blob instanceof Blob) ||
        (blob.type !== 'image/webp' && blob.type !== 'image/png') ||
        blob.size > MAX_RENDERED_BLOB_BYTES
      ) {
        return null;
      }
      return { type: 'regionRendered', requestId, kind: kind as RegionKind, index, blob };
    }
    case 'failed': {
      const { kind, requestId, limitItem, limit } = data;
      if (typeof kind !== 'string' || !FAILURE_KINDS.includes(kind)) return null;
      const out: FailedResponse = { type: 'failed', kind: kind as FailureKind };
      // 描画の失敗だけが要求の ID を持ち、ほかの失敗（extract と open）は持たない。
      if (kind === 'render') {
        if (!isIndex(requestId) || !pending.has(requestId)) return null;
        out.requestId = requestId;
      } else if (requestId !== undefined) {
        return null;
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
