// E2E の共通の準備そのものが、決めたとおりに働くこと（docs/dev/e2e.md「環境をそろえる」、ADR-0001）。
// 外への要求とエラーを集めそこねると、ほかのすべての E2E が、気付かないまま通ってしまうため。

import { request as httpRequest } from 'node:http';
import { expect, test } from './fixtures.ts';

/** ローカルの HTTP サーバーに、パスを正規化せずにそのまま送る（fetch は `..` を消してしまう）。 */
function rawGet(origin: string, path: string): Promise<{ status: number; head: string }> {
  const { hostname, port } = new URL(origin);
  return new Promise((resolve, reject) => {
    // agent: false で接続を使い回さない。残った keep-alive の接続が、後始末のサーバーの close を待たせないため。
    const req = httpRequest({ hostname, port, path, method: 'GET', agent: false }, (res) => {
      const chunks: Buffer[] = [];
      res.on('data', (c: Buffer) => chunks.push(c));
      res.on('end', () => {
        resolve({ status: res.statusCode ?? 0, head: Buffer.concat(chunks).subarray(0, 5).toString('latin1') });
      });
    });
    req.on('error', reject);
    req.end();
  });
}

test.describe('E2E の共通の準備', () => {
  test('ローカルの HTTP サーバーは fixtures/pdf/ の PDF を配り、ほかのパスは 404 にする', async ({ pdfOrigin }) => {
    expect(await rawGet(pdfOrigin, '/basic.pdf')).toEqual({ status: 200, head: '%PDF-' });
    for (const path of [
      '/',
      '/../package.json',
      '/%2E%2E/package.json',
      '/..%2Fpackage.json',
      '/basic.pdf/',
      '/BASIC.PDF',
    ]) {
      expect((await rawGet(pdfOrigin, path)).status, path).toBe(404);
    }
  });

  test('ページから外への要求は遮断して記録する', async ({ page, extensionId, externalRequests, pageErrors }) => {
    // 取得をしない状態の viewer を開き、ページから外へ要求を出させる。
    await page.goto(`chrome-extension://${extensionId}/viewer.html?reason=file-access`);
    const result = await page.evaluate(() =>
      fetch('https://example.com/pdf2html-e2e-check').then(
        () => 'reached',
        () => 'blocked',
      ),
    );

    expect(result).toBe('blocked');
    expect(externalRequests).toEqual(['https://example.com/pdf2html-e2e-check']);
    // 遮断した要求は、Chromium がコンソールのエラーとしても出す。
    await expect.poll(() => pageErrors).toEqual(['Failed to load resource: net::ERR_FAILED']);
    // 記録できたことを確かめたので、後処理（外への要求とエラーがあれば失敗させる）のために空に戻す。
    externalRequests.length = 0;
    pageErrors.length = 0;
  });

  test('ページで捕まえられなかった例外を集める', async ({ page, extensionId, pageErrors }) => {
    await page.goto(`chrome-extension://${extensionId}/viewer.html?reason=file-access`);
    await page.evaluate(() => {
      setTimeout(() => {
        throw new Error('pdf2html-e2e-check');
      }, 0);
    });

    await expect.poll(() => pageErrors.some((e) => e.includes('pdf2html-e2e-check'))).toBe(true);
    // 集められたことを確かめたので、後処理（エラーがあれば失敗させる）のために空に戻す。
    pageErrors.length = 0;
  });
});
