// E2E の設定（docs/dev/e2e.md「環境をそろえる」「落ちたとき」）。
// 拡張を読み込んだ Chromium は e2e/fixtures.ts が起動する。npm run e2e は npm run build のあとにこれを流す。

import { defineConfig } from '@playwright/test';

export default defineConfig({
  testDir: 'e2e',
  testMatch: '**/*.spec.ts',
  forbidOnly: !!process.env['CI'],
  retries: 0,
  // 拡張を読み込んだ持続的なコンテキストをテストごとに作るので、並列の数を絞る。
  workers: 2,
  reporter: process.env['CI'] ? [['list'], ['html', { open: 'never' }]] : 'list',
  use: {
    locale: 'ja-JP',
    timezoneId: 'Asia/Tokyo',
    colorScheme: 'light',
    reducedMotion: 'reduce',
    viewport: { width: 1280, height: 800 },
    trace: 'retain-on-failure',
    screenshot: 'only-on-failure',
  },
});
