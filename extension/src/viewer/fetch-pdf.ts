// PDF を取得する（設計書 7 章「ワンクリック変換」の 4、7、6 章「上限」）。
// バイト数を Content-Length と受け取った量の両方で確かめ、先頭の 1024 バイトに `%PDF-` がなければその場で取得をやめる。

import { MAX_PDF_BYTES, PDF_HEADER_SEARCH_BYTES } from '../shared/limits.ts';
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
  signal?: AbortSignal;
  maxBytes?: number;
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

/** src の PDF を取得する。失敗したら FetchError を投げる。 */
export async function fetchPdf(src: URL, options: FetchPdfOptions): Promise<Uint8Array> {
  const maxBytes = options.maxBytes ?? MAX_PDF_BYTES;
  const init: RequestInit = { referrerPolicy: 'no-referrer' };
  if (options.signal !== undefined) init.signal = options.signal;
  let response: Response;
  try {
    response = await options.fetch(src.href, init);
  } catch {
    throw new FetchError('network');
  }
  // リダイレクトのあとの URL も src と同じ検査にかけ、https から http に変わったら取得をやめる（提案）。
  if (response.url !== '') {
    const final = parseSrc(response.url);
    if (final === null) throw new FetchError('invalid-redirect');
    if (src.protocol === 'https:' && final.protocol === 'http:') throw new FetchError('downgrade');
  }
  if (!response.ok) throw new FetchError('http', response.status);
  const length = response.headers.get('Content-Length');
  if (length !== null && /^\d+$/.test(length) && Number(length) > maxBytes) {
    throw new FetchError('too-large');
  }
  const body = response.body;
  if (body === null) throw new FetchError('not-pdf');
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
        if (!hasPdfHeader(concat(chunks, total).subarray(0, PDF_HEADER_SEARCH_BYTES))) {
          throw new FetchError('not-pdf');
        }
        headerChecked = true;
      }
    }
  } catch (e) {
    await reader.cancel().catch(() => undefined);
    throw e;
  }
  const bytes = concat(chunks, total);
  if (!headerChecked && !hasPdfHeader(bytes)) throw new FetchError('not-pdf');
  return bytes;
}
