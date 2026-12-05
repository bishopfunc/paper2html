// npm run bench の設定（設計書 14 章「速さ」、2 章「速さの基準」）。
// E2E と同じく、拡張を読み込んだ Chromium で viewer を開く（e2e/fixtures.ts を使う）。
// 時間を測るので、並列にせず 1 つずつ流す。

import { defineConfig } from '@playwright/test';

export default defineConfig({
  testDir: '.',
  testMatch: '**/*.bench.ts',
  forbidOnly: !!process.env['CI'],
  retries: 0,
  workers: 1,
  reporter: 'list',
  use: {
    locale: 'ja-JP',
    timezoneId: 'Asia/Tokyo',
    colorScheme: 'light',
    reducedMotion: 'reduce',
    viewport: { width: 1280, height: 800 },
  },
});
