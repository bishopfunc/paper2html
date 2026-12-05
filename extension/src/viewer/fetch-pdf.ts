// PDF を取得する（設計書 7 章「ワンクリック変換」の 4、7、6 章「上限」）。
// バイト数を Content-Length と受け取った量の両方で確かめ、先頭の 1024 バイトに `%PDF-` がなければその場で取得をやめる。
// 取得の制限時間（60 秒）を過ぎたら AbortController で取得をやめ、ネットワークの失敗にする（13 章）。

import { FETCH_TIMEOUT_MS, MAX_PDF_BYTES, PDF_HEADER_SEARCH_BYTES } from '../shared/limits.ts';
import { parseSrc } from './src.ts';

/** 取得の失敗の種類（設計書 13 章の行）。 */
export type FetchFailureKind = 'network' | 'http' | 'too-large' | 'not-pdf' | 'downgrade' | 'invalid-redirect';

export class FetchError extends Error {
  readonly kind: FetchFailureKind;
  readonly status: number | undefined;
  constructor(kind: FetchFailureKind, status?: number) {
    // 文言に URL を入れない（docs/dev/security.md「秘密情報」）。
    super(`PDF の取得に失敗した: ${kind}`);
    this.kind = kind;
    this.status = status;
  }
}

export interface FetchPdfOptions {
  fetch: typeof fetch;
  maxBytes?: number;
  /** 取得の制限時間（ミリ秒）。応答の本体を読み終えるまでを含む。 */
  timeoutMs?: number;
  setTimeout?: (fn: () => void, ms: number) => unknown;
  clearTimeout?: (handle: unknown) => void;
  /**
   * チャンクを受け取るたびに、受け取ったバイト数と全体のバイト数で呼ぶ（viewer の進み具合の表示）。
   * 全体のバイト数は、Content-Encoding がなく、Content-Length が 1 以上でバイト数の上限以下の整数で、
   * 受け取ったバイト数がそれを超えていないときだけ渡し、ほかは null にする。
   */
  onProgress?: (received: number, total: number | null) => void;
}

const MAGIC = [0x25, 0x50, 0x44, 0x46, 0x2d]; // %PDF-

/** bytes の先頭 PDF_HEADER_SEARCH_BYTES バイトの中に `%PDF-` があるか。 */
export function hasPdfHeader(bytes: Uint8Array): boolean {
  const end = Math.min(bytes.length, PDF_HEADER_SEARCH_BYTES) - MAGIC.length;
  for (let i = 0; i <= end; i += 1) {
    if (MAGIC.every((m, k) => bytes[i + k] === m)) return true;
  }
  return false;
}

function concat(chunks: Uint8Array[], total: number): Uint8Array {
  const out = new Uint8Array(total);
  let at = 0;
  for (const c of chunks) {
    out.set(c, at);
    at += c.length;
  }
  return out;
}

/**
 * Content-Length を進み具合の全体のバイト数として使えるなら、その値。使えなければ null。
 * Content-Encoding のある応答（gzip など）では null にする。Content-Length は圧縮した大きさで、受け取る本体は展開したあとの大きさなので、
 * 割合が 1 を超えて、取得の途中から進捗バーが止まるため。
 */
function expectedLength(response: Response, maxBytes: number): number | null {
  const encoding = response.headers.get('Content-Encoding');
  if (encoding !== null && encoding.trim().toLowerCase() !== 'identity') return null;
  const length = response.headers.get('Content-Length');
  if (length === null || !/^\d+$/.test(length)) return null;
  const n = Number(length);
  return Number.isSafeInteger(n) && n >= 1 && n <= maxBytes ? n : null;
}

/** 本体を読む前に分かる失敗。なければ null。 */
function earlyFailure(src: URL, response: Response, maxBytes: number): FetchError | null {
  // リダイレクトのあとの URL も src と同じ検査にかけ、https から http に変わったら取得をやめる（提案）。
  if (response.url !== '') {
    const final = parseSrc(response.url);
    if (final === null) return new FetchError('invalid-redirect');
    if (src.protocol === 'https:' && final.protocol === 'http:') return new FetchError('downgrade');
  }
  if (!response.ok) return new FetchError('http', response.status);
  const length = response.headers.get('Content-Length');
  if (length !== null && /^\d+$/.test(length) && Number(length) > maxBytes) {
    return new FetchError('too-large');
  }
  return null;
}

/** chunks の先頭から最大 n バイトだけをつなぐ。 */
function prefix(chunks: readonly Uint8Array[], n: number): Uint8Array {
  const out = new Uint8Array(n);
  let at = 0;
  for (const c of chunks) {
    if (at >= n) break;
    const take = c.subarray(0, n - at);
    out.set(take, at);
    at += take.length;
  }
  return out.subarray(0, at);
}

/** src の PDF を取得する。失敗したら FetchError を投げる。 */
export async function fetchPdf(src: URL, options: FetchPdfOptions): Promise<Uint8Array> {
  const setTimer = options.setTimeout ?? ((fn: () => void, ms: number) => globalThis.setTimeout(fn, ms));
  const clearTimer =
    options.clearTimeout ??
    ((h: unknown) => {
      globalThis.clearTimeout(h as ReturnType<typeof globalThis.setTimeout>);
    });
  const abort = new AbortController();
  const timer = setTimer(() => {
    // 中断すると、待っている fetch か reader.read が拒否され、ネットワークの失敗になる。
    abort.abort();
  }, options.timeoutMs ?? FETCH_TIMEOUT_MS);
  try {
    return await fetchWithSignal(
      src,
      options.fetch,
      options.maxBytes ?? MAX_PDF_BYTES,
      abort.signal,
      options.onProgress,
    );
  } finally {
    clearTimer(timer);
  }
}

async function fetchWithSignal(
  src: URL,
  fetchFn: typeof fetch,
  maxBytes: number,
  signal: AbortSignal,
  onProgress: FetchPdfOptions['onProgress'],
): Promise<Uint8Array> {
  const init: RequestInit = { referrerPolicy: 'no-referrer', signal };
  let response: Response;
  try {
    response = await fetchFn(src.href, init);
  } catch {
    throw new FetchError('network');
  }
  const early = earlyFailure(src, response, maxBytes);
  if (early !== null) {
    // 本体を読まずにやめるときも、受信を続けないように本体を取り消す。
    await response.body?.cancel().catch(() => undefined);
    throw early;
  }
  const body = response.body;
  if (body === null) throw new FetchError('not-pdf');
  const expected = expectedLength(response, maxBytes);
  const reader = body.getReader();
  const chunks: Uint8Array[] = [];
  let total = 0;
  let headerChecked = false;
  try {
    for (;;) {
      let result: ReadableStreamReadResult<Uint8Array>;
      try {
        result = await reader.read();
      } catch {
        throw new FetchError('network');
      }
      if (result.done) break;
      chunks.push(result.value);
      total += result.value.length;
      if (total > maxBytes) throw new FetchError('too-large');
      if (!headerChecked && total >= PDF_HEADER_SEARCH_BYTES) {
        if (!hasPdfHeader(prefix(chunks, PDF_HEADER_SEARCH_BYTES))) {
          throw new FetchError('not-pdf');
        }
        headerChecked = true;
      }
      // 上限と先頭の検査を通ったチャンクだけを伝える。Content-Length を偽った応答では受け取った量が全体を超えうるので、
      // 超えたら全体のバイト数を分からない（null）として伝える。
      onProgress?.(total, expected !== null && total > expected ? null : expected);
    }
  } catch (e) {
    await reader.cancel().catch(() => undefined);
    throw e;
  }
  const bytes = concat(chunks, total);
  if (!headerChecked && !hasPdfHeader(bytes)) throw new FetchError('not-pdf');
  return bytes;
}
