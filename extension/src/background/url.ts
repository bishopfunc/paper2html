// アイコンを押されたタブの URL から、開く viewer の URL を決める（設計書 7 章「ワンクリック変換」の 1〜3、ADR-0003）。
// PDF かどうかはここでは判定せず、viewer が中身で判定する。

const ALLOWED_SCHEMES: ReadonlySet<string> = new Set(['https:', 'http:', 'file:']);

/** viewer.html を開く理由（タブの URL がないときの案内。設計書 7 章「ワンクリック変換」の 2、U6 の提案）。 */
export type ViewerReason = 'file-access';

/**
 * 開く viewer の URL。開かないときは null。
 * @param tabUrl アイコンを押されたタブの URL（activeTab で渡される。渡されないこともある）。
 * @param viewerPage viewer.html の URL（chrome.runtime.getURL('viewer.html')）。
 * @param fileAccessAllowed 「ファイルの URL へのアクセスを許可」がオンか（tabUrl がないときだけ使う）。
 */
export function viewerUrlFor(
  tabUrl: string | undefined,
  viewerPage: string,
  fileAccessAllowed: boolean,
): string | null {
  if (tabUrl === undefined || tabUrl === '') {
    // tab.url がない理由が file:// かどうかは分からないので、許可がないときだけ条件付きの案内を開く。
    return fileAccessAllowed ? null : withQuery(viewerPage, 'reason', 'file-access');
  }
  let url: URL;
  try {
    url = new URL(tabUrl);
  } catch {
    return null;
  }
  if (!ALLOWED_SCHEMES.has(url.protocol)) {
    // U13 の提案：http、https、file でないタブでは何もしない。
    return null;
  }
  return withQuery(viewerPage, 'src', tabUrl);
}

/**
 * viewer の URL に、アイコンを押した時刻（Date.now() の ms）を clicked として足す（設計書 7 章「ワンクリック変換」の 3、9、ADR-0020）。
 * viewer は、押してから表示し終えるまでの時間（1 秒の目標と比べる値）を、この時刻から求める。
 */
export function withClickedAt(viewerUrl: string, clickedAt: number): string {
  const url = new URL(viewerUrl);
  url.searchParams.set('clicked', String(Math.trunc(clickedAt)));
  return url.href;
}

function withQuery(page: string, key: string, value: string): string {
  return `${page}?${key}=${encodeURIComponent(value)}`;
}
