// E2E と bench の共通の準備（docs/dev/e2e.md「しくみ」「環境をそろえる」、設計書 14 章「E2E」「速さ」）。
// - dist/ を読み込んだ Chromium を、テストごとに新しい持続的なコンテキストで起動する。
// - fixtures/pdf/ の PDF（bench では引数で渡した手元の PDF も）を、テストの間だけ立てるローカルの HTTP サーバーから配る（CORS を許す）。
// - ローカルの HTTP サーバーと拡張のほかへの要求は遮断して記録し、あればテストを失敗させる。
//   GitHub Pages の reader の URL（READER_URL の下）だけは、npm run build:site で作った dist-site/reader/ のファイルで
//   その場で応答し、外には出さない（ADR-0008、docs/dev/e2e.md「reader」）。
//   file:// は、配る PDF と同じファイル（fixtures/pdf/ の PDF と、引数で渡した手元の PDF）の URL だけを通す（ADR-0007）。
// - ページ、抽出 Worker、service worker のエラーとコンソールのエラーを集め、テストのあとで空であることを確かめる。
// - 拡張のページの chrome.tabs.create のうち reader を開くものは、タブを開かずに記録する（docs/dev/e2e.md「reader」）。
//   reader が表示し終えると viewer のタブが閉じる（ADR-0010）ので、reader を確かめるテストだけが、
//   記録した URL を readerTabRequests で読んでテストの側で開く。

import { test as base, chromium, expect, type BrowserContext, type Page, type Worker } from '@playwright/test';
import { createReadStream, existsSync, readdirSync } from 'node:fs';
import { readFile } from 'node:fs/promises';
import { createServer, type Server } from 'node:http';
import type { AddressInfo } from 'node:net';
import { extname, join, resolve, sep } from 'node:path';
import { pathToFileURL } from 'node:url';
import { READER_URL } from '../extension/src/shared/reader-messages.ts';

const repoRoot = join(import.meta.dirname, '..');
const distDir = join(repoRoot, 'dist');
export const fixturePdfDir = join(repoRoot, 'fixtures', 'pdf');
const readerDir = join(repoRoot, 'dist-site', 'reader');

/** dist-site/reader/ のファイルの Content-Type（Vite が出す種類だけ）。 */
const READER_CONTENT_TYPES: Readonly<Record<string, string>> = {
  '.html': 'text/html; charset=utf-8',
  '.js': 'text/javascript; charset=utf-8',
  '.css': 'text/css; charset=utf-8',
  '.woff2': 'font/woff2',
  '.woff': 'font/woff',
  '.ttf': 'font/ttf',
};

/**
 * reader の URL（READER_URL の下）に当たる dist-site/reader/ のファイルのパスを返す。当たらなければ null。
 * 要求のパスを decode せずに使い、`..` を含むものと、解決した先が dist-site/reader/ の外になるものは通さない。
 */
export function readerFilePath(url: string): string | null {
  const { pathname } = new URL(url);
  const prefix = new URL(READER_URL).pathname;
  if (!pathname.startsWith(prefix)) return null;
  const rest = pathname.slice(prefix.length);
  if (rest.split('/').includes('..') || rest.includes('%') || rest.includes('\\')) return null;
  const path = resolve(readerDir, rest === '' ? 'index.html' : rest);
  if (!path.startsWith(readerDir + sep)) return null;
  return READER_CONTENT_TYPES[extname(path)] === undefined || !existsSync(path) ? null : path;
}

/** 拡張のページが開こうとした reader のタブの指定（chrome.tabs.create の引数）を記録する、ページの globalThis の名前。 */
const READER_TABS_KEY = 'pdf2htmlReaderTabs';

/**
 * 拡張のページの chrome.tabs.create を包み、url が READER_URL で始まるものだけを、タブを開かずに記録する。
 * ほかの URL（元の PDF、拡張の詳細）は元の関数に渡す。
 * 包む理由は次の 2 つ。
 * - reader が表示し終えると viewer のタブが閉じる（ADR-0010）ので、reader を開くと viewer の画面を確かめられなくなる。
 * - 拡張が開いたタブは、context.route が付く前に読み込みを始めることがあり、そのときは reader の要求が dist-site/ に
 *   応答されずに外に出る（Playwright 1.65.2、2026-12-05 の実測。全体の実行で 77 件中 2 件が落ちた）。
 * viewer のコードにテスト用の分岐を入れず（docs/dev/e2e.md「しくみ」）、初期化のスクリプトで包む。
 * 開いた後の reader のタブの URL からは鍵を読めない（reader が読んだらすぐ消す）ので、開く前の引数を記録する。
 */
function recordReaderTabs({ readerUrl, key }: { readerUrl: string; key: string }): void {
  // 初期化のスクリプトは、拡張のページのほか、reader やテストで開いたページでも動くので、拡張のページだけで包む。
  if (location.protocol !== 'chrome-extension:') return;
  const tabs: unknown = Reflect.get(Reflect.get(globalThis, 'chrome') ?? {}, 'tabs');
  if (typeof tabs !== 'object' || tabs === null) return;
  const create: unknown = Reflect.get(tabs, 'create');
  if (typeof create !== 'function') return;
  Reflect.set(tabs, 'create', (props: chrome.tabs.CreateProperties, ...rest: unknown[]): unknown => {
    if (typeof props.url === 'string' && props.url.startsWith(readerUrl)) {
      const recorded: unknown = Reflect.get(globalThis, key);
      Reflect.set(globalThis, key, [...(Array.isArray(recorded) ? recorded : []), props]);
      return Promise.resolve({});
    }
    return Reflect.apply(create, tabs, [props, ...rest]);
  });
}

/** 拡張のページ（viewer）が開こうとした reader のタブの指定を、古い順に返す（recordReaderTabs）。 */
export async function readerTabRequests(page: Page): Promise<chrome.tabs.CreateProperties[]> {
  const recorded: unknown = await page.evaluate((key) => Reflect.get(globalThis, key) as unknown, READER_TABS_KEY);
  return Array.isArray(recorded) ? (recorded as chrome.tabs.CreateProperties[]) : [];
}

/** fixtures/pdf/ の PDF の名前（ファイル名）を、名前の順に返す。 */
export function fixturePdfNames(): string[] {
  return readdirSync(fixturePdfDir)
    .filter((f) => f.endsWith('.pdf'))
    .sort();
}

/**
 * files に挙げた PDF だけを配る HTTP サーバー。キーは URL のパス（先頭の / を除く）、値は絶対パス。
 * 要求のパスはキーと完全に一致するときだけ配り、ほかは 404 にする。
 * 要求のパスからファイルのパスを組み立てないので、`..` や符号化した `/` でほかのファイルを読まれない。
 */
export async function startPdfServer(files: ReadonlyMap<string, string>): Promise<{ server: Server; origin: string }> {
  const server = createServer((req, res) => {
    const name = (req.url ?? '/').split('?')[0]?.slice(1) ?? '';
    const path = files.get(name);
    if (req.method !== 'GET' || path === undefined) {
      res.writeHead(404, { 'Access-Control-Allow-Origin': '*' });
      res.end();
      return;
    }
    // viewer を直接開くと activeTab の権限がないので、CORS で取得できるようにする（docs/dev/e2e.md「しくみ」）。
    res.writeHead(200, { 'Content-Type': 'application/pdf', 'Access-Control-Allow-Origin': '*' });
    const stream = createReadStream(path);
    // 配っている間にファイルが消えても、テストのプロセスを落とさず、応答を切るだけにする。
    stream.on('error', () => res.destroy());
    stream.pipe(res);
  });
  await new Promise<void>((resolve) => server.listen(0, '127.0.0.1', resolve));
  const { port } = server.address() as AddressInfo;
  return { server, origin: `http://127.0.0.1:${String(port)}` };
}

interface Fixtures {
  context: BrowserContext;
  page: Page;
  extensionId: string;
  viewerUrl: (pdfName: string) => string;
  /** 遮断した外への要求の URL。テストのあとで空であることを確かめる。 */
  externalRequests: string[];
  /** ページ、Worker、service worker の例外とコンソールのエラー。テストのあとで空であることを確かめる。 */
  pageErrors: string[];
}

interface WorkerFixtures {
  /**
   * fixtures/pdf/ のほかに配る PDF。キーは URL のパス、値は絶対パス。
   * bench が、引数で渡された手元の PDF（コミットしない第三者の論文）を配るのに使う。
   */
  extraPdfs: Record<string, string>;
  /**
   * 読み込む拡張のディレクトリ。既定は dist/。
   * bench の論文ごとの総合は、dist/ の写しの manifest に論文のオリジンのホストの権限を足したものを読み込む
   * （アイコンを押したときの activeTab の代わり。ADR-0021）。
   */
  extensionDir: string;
  /**
   * 外への要求を遮断しないホスト（bench の論文ごとの総合が、本物の URL から論文を開くため。ADR-0020）。
   * 既定は空で、E2E ではこれまでどおりすべての外への要求を遮断する。
   */
  realUrlHosts: string[];
  /**
   * 外への要求を Playwright の route で受けて遮断するか。既定は true。
   * bench の論文ごとの総合は false にする。Playwright は route を使うと HTTP のキャッシュを使わなくなり、
   * タブが取得した PDF をタブの中で読み直す（ADR-0021）ときにもネットワークに出てしまうため（Playwright 1.65.2、2026-12-06 の実測）。
   * また、route は Chrome の PDF ビューアの chrome://resources の読み込みも捕まえて止めてしまう。
   * false のときも、名前の解決を 127.0.0.1 と realUrlHosts のほかはすべて失敗させるので、ほかの外への要求は届かない。
   */
  routeRequests: boolean;
  pdfOrigin: string;
}

/** Worker（抽出 Worker、service worker）のコンソールのエラーを errors に集める。 */
function collectWorkerErrors(worker: Worker, errors: string[]): void {
  worker.on('console', (m) => {
    if (m.type() === 'error') errors.push(`${worker.url()}: ${m.text()}`);
  });
}

/** ページと、そのページが作る Worker のコンソールのエラーを errors に集める。 */
function collectPageErrors(page: Page, errors: string[]): void {
  page.on('console', (m) => {
    if (m.type() === 'error') errors.push(m.text());
  });
  for (const worker of page.workers()) collectWorkerErrors(worker, errors);
  page.on('worker', (worker) => {
    collectWorkerErrors(worker, errors);
  });
}

export const test = base.extend<Fixtures, WorkerFixtures>({
  extraPdfs: [{}, { scope: 'worker', option: true }],
  extensionDir: [distDir, { scope: 'worker', option: true }],
  realUrlHosts: [[], { scope: 'worker', option: true }],
  routeRequests: [true, { scope: 'worker', option: true }],

  pdfOrigin: [
    async ({ extraPdfs }, use) => {
      const files = new Map<string, string>();
      for (const name of fixturePdfNames()) files.set(name, join(fixturePdfDir, name));
      for (const [name, path] of Object.entries(extraPdfs)) {
        if (files.has(name)) throw new Error(`配る PDF の名前が重なっている: ${name}`);
        files.set(name, path);
      }
      const { server, origin } = await startPdfServer(files);
      try {
        await use(origin);
      } finally {
        // 残った keep-alive の接続を待たずに閉じる。
        server.closeAllConnections();
        await new Promise<void>((resolve) => server.close(() => resolve()));
      }
    },
    { scope: 'worker' },
  ],

  externalRequests: async ({}, use) => {
    await use([]);
  },

  pageErrors: async ({}, use) => {
    await use([]);
  },

  // playwright.config.ts の use（ロケール、タイムゾーン、配色、動きを減らす設定、画面の大きさ）を、
  // 持続的なコンテキストにも渡す（docs/dev/e2e.md「環境をそろえる」）。
  context: async (
    {
      pdfOrigin,
      extraPdfs,
      extensionDir,
      realUrlHosts,
      routeRequests,
      externalRequests,
      pageErrors,
      locale,
      timezoneId,
      colorScheme,
      reducedMotion,
      viewport,
    },
    use,
  ) => {
    // ホスト名は host-resolver-rules と比べる文字列なので、名前の形だけを受け付ける。
    for (const host of realUrlHosts) {
      if (!/^[a-z0-9.-]{1,253}$/.test(host)) throw new Error(`realUrlHosts の形が違う: ${host}`);
    }
    if (!existsSync(join(extensionDir, 'manifest.json'))) {
      throw new Error('dist/ がありません。npm run e2e（npm run build を含む）で流してください。');
    }
    const context = await chromium.launchPersistentContext('', {
      channel: 'chromium',
      args: [
        `--disable-extensions-except=${extensionDir}`,
        `--load-extension=${extensionDir}`,
        // Playwright の route は、service worker と Chromium 自身（更新の確認など）の要求を捕まえない。
        // そうした要求も外に届かないよう、名前の解決を 127.0.0.1 のほかはすべて失敗させる（ADR-0001）。
        // bench の論文ごとの総合だけは、論文のホストの名前を解決する（realUrlHosts）。
        `--host-resolver-rules=MAP * ~NOTFOUND, EXCLUDE 127.0.0.1${realUrlHosts.map((h) => `, EXCLUDE ${h}`).join('')}`,
      ],
      ...(locale === undefined ? {} : { locale }),
      ...(timezoneId === undefined ? {} : { timezoneId }),
      colorScheme,
      reducedMotion,
      viewport,
    });
    // Playwright の route は、拡張のページからの file:// の取得も捕まえる（Playwright 1.65.2、2026-12-04 の実測）。
    // file:// の PDF を読む流れ（ADR-0007）を確かめるため、配る PDF と同じファイルの URL だけを完全に一致するときに通す。
    // ディレクトリの接頭辞で通さないので、ほかのローカルのファイルを読む要求は外への要求として遮断して記録する。
    const localPdfUrls = new Set(
      [...fixturePdfNames().map((name) => join(fixturePdfDir, name)), ...Object.values(extraPdfs)].map(
        (path) => pathToFileURL(path).href,
      ),
    );
    try {
      await context.addInitScript(recordReaderTabs, { readerUrl: READER_URL, key: READER_TABS_KEY });
      if (routeRequests) await context.route('**/*', async (route) => {
        const url = route.request().url();
        if (
          url.startsWith(`${pdfOrigin}/`) ||
          url.startsWith('chrome-extension://') ||
          localPdfUrls.has(url) ||
          (realUrlHosts.length > 0 && url.startsWith('https://') && realUrlHosts.includes(new URL(url).hostname))
        ) {
          await route.continue();
        } else if (url.startsWith(READER_URL) && readerFilePath(url) !== null) {
          // reader は GitHub Pages の代わりに dist-site/reader/ から応答する。外の名前の解決はしない。
          const path = readerFilePath(url) ?? '';
          await route.fulfill({
            status: 200,
            contentType: READER_CONTENT_TYPES[extname(path)] ?? 'application/octet-stream',
            body: await readFile(path),
          });
        } else {
          // 外への通信は遮断し、テストを失敗させる（ADR-0001、docs/dev/e2e.md「環境をそろえる」）。
          externalRequests.push(url);
          await route.abort();
        }
      });
      // 例外とコンソールのエラーは、どのページ（テストの中で新しいタブに開いたものを含む）と Worker のものも集める。
      context.on('weberror', (e) => pageErrors.push(e.error().message));
      for (const page of context.pages()) collectPageErrors(page, pageErrors);
      context.on('page', (page) => {
        collectPageErrors(page, pageErrors);
      });
      for (const worker of context.serviceWorkers()) collectWorkerErrors(worker, pageErrors);
      context.on('serviceworker', (worker) => {
        collectWorkerErrors(worker, pageErrors);
      });
      await use(context);
    } finally {
      // 準備の途中で失敗しても、ブラウザを残さない。
      await context.close();
    }
    // 閉じるまでに起きたもの（ページを閉じるときの例外を含む）を確かめるため、閉じたあとに確かめる。
    expect(externalRequests, '外への要求があった').toEqual([]);
    expect(pageErrors, 'ページか Worker で例外かコンソールのエラーが出た').toEqual([]);
  },

  page: async ({ context }, use) => {
    await use(await context.newPage());
  },

  extensionId: async ({ context }, use) => {
    const worker = context.serviceWorkers()[0] ?? (await context.waitForEvent('serviceworker'));
    const id = new URL(worker.url()).host;
    await use(id);
  },

  viewerUrl: async ({ extensionId, pdfOrigin }, use) => {
    await use(
      (pdfName: string) =>
        `chrome-extension://${extensionId}/viewer.html?src=${encodeURIComponent(`${pdfOrigin}/${pdfName}`)}`,
    );
  },
});

export { expect };
