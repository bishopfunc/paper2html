// viewer のタブの URL の末尾に付ける `name=<名前>.html` を、src から作る（設計書 6 章「service worker から viewer へ」）。
// name は表示のためだけに付け、URL の name は読まずに、毎回 src から作り直す（クエリ文字列から来る値を信用しないため）。

/** 名前の長さの上限（文字数）。 */
export const MAX_DISPLAY_NAME_LENGTH = 120;
export const FALLBACK_DISPLAY_NAME = 'document';

/** src のパスの最後の部分から、`.html` を付ける前の名前を作る。 */
export function displayNameFor(src: URL): string {
  const last = src.pathname.split('/').pop() ?? '';
  let decoded: string;
  try {
    decoded = decodeURIComponent(last);
  } catch {
    return FALLBACK_DISPLAY_NAME;
  }
  const name = Array.from(
    decoded
      .replace(/\.pdf$/i, '')
      .replace(/[^\p{L}\p{N}._-]+/gu, '-')
      .replace(/-{2,}/g, '-')
      .replace(/^[.-]+|[.-]+$/g, ''),
  )
    // サロゲートペアの途中で切らないよう、コードポイントで数える。
    .slice(0, MAX_DISPLAY_NAME_LENGTH)
    .join('')
    .replace(/[.-]+$/, '');
  return name === '' ? FALLBACK_DISPLAY_NAME : name;
}

/** 今の viewer の URL に、src から作った `name=<名前>.html` を付けた URL（ほかのクエリと順は保つ）。 */
export function withDisplayName(viewerUrl: URL, src: URL): URL {
  const out = new URL(viewerUrl.href);
  out.searchParams.delete('name');
  // name を最後に置き、タブの URL が `.html` で終わるようにする。
  out.searchParams.append('name', `${displayNameFor(src)}.html`);
  return out;
}
