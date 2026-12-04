// E2E の共通の準備（docs/dev/e2e.md「しくみ」「環境をそろえる」）。
// - dist/ を読み込んだ Chromium を、テストごとに新しい持続的なコンテキストで起動する。
// - fixtures/pdf/ を、テストの間だけ立てるローカルの HTTP サーバーから配る（CORS を許す）。
// - ローカルの HTTP サーバーと拡張のほかへの要求は遮断し、あればテストを失敗させる。
// - ページのエラーとコンソールのエラーを集め、テストのあとで空であることを確かめる。

import { test as base, chromium, expect, type BrowserContext, type Page } from '@playwright/test';
import { createReadStream, existsSync } from 'node:fs';
import { createServer, type Server } from 'node:http';
import type { AddressInfo } from 'node:net';
import { basename, join } from 'node:path';

const repoRoot = join(import.meta.dirname, '..');
const distDir = join(repoRoot, 'dist');
const pdfDir = join(repoRoot, 'fixtures', 'pdf');

/** fixtures/pdf/ のファイルだけを配る HTTP サーバー。名前に / や .. を含む要求は 404 にする。 */
async function startServer(): Promise<{ server: Server; origin: string }> {
  const server = createServer((req, res) => {
    const name = decodeURIComponent((req.url ?? '/').split('?')[0]?.slice(1) ?? '');
    const path = join(pdfDir, name);
    if (name === '' || basename(name) !== name || !name.endsWith('.pdf') || !existsSync(path)) {
      res.writeHead(404, { 'Access-Control-Allow-Origin': '*' });
      res.end();
      return;
    }
    // viewer を直接開くと activeTab の権限がないので、CORS で取得できるようにする（docs/dev/e2e.md「しくみ」）。
    res.writeHead(200, { 'Content-Type': 'application/pdf', 'Access-Control-Allow-Origin': '*' });
    createReadStream(path).pipe(res);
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
}

interface WorkerFixtures {
  pdfOrigin: string;
}

export const test = base.extend<Fixtures, WorkerFixtures>({
  pdfOrigin: [
    async ({}, use) => {
      const { server, origin } = await startServer();
      await use(origin);
      await new Promise<void>((resolve) => server.close(() => resolve()));
    },
    { scope: 'worker' },
  ],

  // playwright.config.ts の use（ロケール、タイムゾーン、配色、動きを減らす設定、画面の大きさ）を、
  // 持続的なコンテキストにも渡す（docs/dev/e2e.md「環境をそろえる」）。
  context: async ({ pdfOrigin, locale, timezoneId, colorScheme, reducedMotion, viewport }, use) => {
    if (!existsSync(join(distDir, 'manifest.json'))) {
      throw new Error('dist/ がありません。npm run e2e（npm run build を含む）で流してください。');
    }
    const context = await chromium.launchPersistentContext('', {
      channel: 'chromium',
      args: [`--disable-extensions-except=${distDir}`, `--load-extension=${distDir}`],
      ...(locale === undefined ? {} : { locale }),
      ...(timezoneId === undefined ? {} : { timezoneId }),
      colorScheme,
      reducedMotion,
      viewport,
    });
    const blocked: string[] = [];
    await context.route('**/*', async (route) => {
      const url = route.request().url();
      if (url.startsWith(`${pdfOrigin}/`) || url.startsWith('chrome-extension://')) {
        await route.continue();
      } else {
        // 外への通信は遮断し、テストを失敗させる（ADR-0001）。
        blocked.push(url);
        await route.abort();
      }
    });
    await use(context);
    await context.close();
    expect(blocked, '外への要求があった').toEqual([]);
  },

  page: async ({ context }, use) => {
    const page = await context.newPage();
    const errors: string[] = [];
    page.on('pageerror', (e) => errors.push(e.message));
    page.on('console', (m) => {
      if (m.type() === 'error') errors.push(m.text());
    });
    await use(page);
    expect(errors, 'ページかコンソールにエラーが出た').toEqual([]);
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
