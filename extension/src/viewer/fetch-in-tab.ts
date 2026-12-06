// アイコンを押したタブの中で PDF を取得する（ADR-0021、設計書 7 章「ワンクリック変換」の 4、15 章 U20）。
// 拡張のページはタブが取得した PDF を HTTP のキャッシュから使えないので、タブに関数を入れてタブの中で読み、base64 で受け取る。
// 使えないときは null を返し、viewer はこれまでの fetch に戻る。

import { MAX_PDF_BYTES } from '../shared/limits.ts';
import { hasPdfHeader } from './fetch-pdf.ts';

/** タブの中の関数が返す値。ok でなければ、viewer はこれまでの取得に戻る。 */
export type TabFetchResult = { ok: true; b64: string } | { ok: false; reason: string };

/** タブの中での取得に使う Chrome の API（テストでは偽物を渡す）。 */
export interface TabFetchDeps {
  /** viewer のタブを開いたタブの ID（chrome.tabs.getCurrent() の openerTabId）。 */
  openerTabId: () => Promise<number | undefined>;
  /** タブの今の URL。読めなければ undefined。 */
  tabUrl: (tabId: number) => Promise<string | undefined>;
  /** タブの中で readPdfInTab を動かし、その戻り値を返す（chrome.scripting.executeScript）。 */
  runInTab: (tabId: number, src: string, maxBytes: number) => Promise<unknown>;
}

/**
 * タブの中で動かす関数。chrome.scripting.executeScript がこの関数のソースだけをタブに送るので、外の変数を使わない。
 * キャッシュにあればネットワークに出ずに読む（cache: 'force-cache'）。
 */
export async function readPdfInTab(src: string, maxBytes: number): Promise<TabFetchResult> {
  try {
    const response = await fetch(src, { cache: 'force-cache' });
    if (!response.ok) return { ok: false, reason: `http ${String(response.status)}` };
    const length = response.headers.get('Content-Length');
    if (length !== null && /^\d+$/.test(length) && Number(length) > maxBytes) return { ok: false, reason: 'too-large' };
    const bytes = new Uint8Array(await response.arrayBuffer());
    if (bytes.length > maxBytes) return { ok: false, reason: 'too-large' };
    // 結果は JSON にして渡されるので、バイト列を base64 の文字列にする。大きな配列を一度に String.fromCharCode に渡すと
    // 引数の数の上限を超えるので、32 KiB ずつ文字にする。
    let binary = '';
    for (let i = 0; i < bytes.length; i += 0x8000) {
      binary += String.fromCharCode(...bytes.subarray(i, i + 0x8000));
    }
    return { ok: true, b64: btoa(binary) };
  } catch (e) {
    return { ok: false, reason: e instanceof Error ? e.name : 'error' };
  }
}

/** base64 の文字列をバイト列にする。形が違えば null。 */
export function decodeBase64(b64: string): Uint8Array | null {
  let binary: string;
  try {
    binary = atob(b64);
  } catch {
    return null;
  }
  const out = new Uint8Array(binary.length);
  for (let i = 0; i < binary.length; i += 1) out[i] = binary.charCodeAt(i);
  return out;
}

/** フラグメント（#page=3 など）を除いた URL。タブの URL と src が同じ文書を指すかを比べるのに使う。 */
function withoutHash(url: string): string | null {
  try {
    const u = new URL(url);
    u.hash = '';
    return u.href;
  } catch {
    return null;
  }
}

/**
 * src の PDF を、viewer を開いたタブの中で取得する。使えなければ null（理由は reason に入れる）。
 * 返すバイト列には、これまでの取得と同じ大きさと `%PDF-` の検査をかける（タブの中の結果は外から来る値として扱う）。
 */
export async function fetchFromOpenerTab(
  src: URL,
  deps: TabFetchDeps,
  maxBytes: number = MAX_PDF_BYTES,
): Promise<{ bytes: Uint8Array } | { bytes: null; reason: string }> {
  if (src.protocol !== 'https:' && src.protocol !== 'http:') return { bytes: null, reason: 'scheme' };
  try {
    const tabId = await deps.openerTabId();
    if (tabId === undefined) return { bytes: null, reason: 'no-opener' };
    // タブが別のページへ移っていたら、そのページの中で src を読むことになるので使わない。
    const url = await deps.tabUrl(tabId);
    if (url === undefined || withoutHash(url) !== withoutHash(src.href)) return { bytes: null, reason: 'navigated' };
    const result: unknown = await deps.runInTab(tabId, src.href, maxBytes);
    if (typeof result !== 'object' || result === null) return { bytes: null, reason: 'no-result' };
    const r = result as Record<string, unknown>;
    if (r['ok'] !== true) return { bytes: null, reason: typeof r['reason'] === 'string' ? r['reason'].slice(0, 40) : 'failed' };
    const b64 = r['b64'];
    // base64 は元の 4/3 倍なので、上限から求めた長さを超える文字列は、読む前に断る。
    if (typeof b64 !== 'string' || b64.length > Math.ceil(maxBytes / 3) * 4) return { bytes: null, reason: 'too-large' };
    const bytes = decodeBase64(b64);
    if (bytes === null) return { bytes: null, reason: 'bad-base64' };
    if (bytes.length > maxBytes) return { bytes: null, reason: 'too-large' };
    if (!hasPdfHeader(bytes)) return { bytes: null, reason: 'not-pdf' };
    return { bytes };
  } catch {
    // activeTab の許可が切れた（タブを移った、閉じた）、file: で入れられない、など。
    return { bytes: null, reason: 'inject-failed' };
  }
}

/** Chrome の本物の API で TabFetchDeps を作る。 */
export function chromeTabFetchDeps(): TabFetchDeps {
  return {
    openerTabId: async () => (await chrome.tabs.getCurrent())?.openerTabId,
    tabUrl: async (tabId) => (await chrome.tabs.get(tabId)).url,
    runInTab: async (tabId, src, maxBytes) => {
      const [first] = await chrome.scripting.executeScript({ target: { tabId }, func: readPdfInTab, args: [src, maxBytes] });
      return first?.result;
    },
  };
}
