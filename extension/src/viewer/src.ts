// viewer の URL の src を確かめる（設計書 6 章「service worker から viewer へ」、docs/dev/security.md「URL と外への通信」）。
// 禁止するスキームを文字列で探さず、URL として解析してから確かめる。

import { MAX_SRC_LENGTH } from '../shared/limits.ts';

const ALLOWED_SCHEMES: ReadonlySet<string> = new Set(['https:', 'http:', 'file:']);

/** src を確かめ、通れば URL を返す。外れたら null（設計書 13 章の最初の行のエラーにする）。 */
export function parseSrc(raw: string | null): URL | null {
  if (raw === null || raw.length === 0 || raw.length > MAX_SRC_LENGTH) return null;
  let url: URL;
  try {
    url = new URL(raw);
  } catch {
    return null;
  }
  if (!ALLOWED_SCHEMES.has(url.protocol)) return null;
  // URL に埋め込んだ認証情報を使わない。
  if (url.username !== '' || url.password !== '') return null;
  return url;
}

/** ログとエラーの画面に出すための URL（クエリ文字列、フラグメント、認証情報を除く。docs/dev/security.md「秘密情報」）。 */
export function redactUrl(url: URL): string {
  return `${url.protocol}//${url.host}${url.pathname}`;
}
