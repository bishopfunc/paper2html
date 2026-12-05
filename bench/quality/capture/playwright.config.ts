// 見た目のベンチマークの撮影（capture.spec.ts）の設定（ADR-0016、RUBRIC.md）。
// E2E と同じく、拡張を読み込んだ Chromium で viewer を開く（e2e/fixtures.ts を使う）。画面の大きさはベンチマークの JSON で決める。
// 論文を 1 回だけ開いて全部のケースを撮るので、テストは 1 つで、並列にも再試行にもしない。

import { defineConfig } from '@playwright/test';

export default defineConfig({
  testDir: '.',
  testMatch: 'capture.spec.ts',
  forbidOnly: !!process.env['CI'],
  retries: 0,
  workers: 1,
  reporter: 'line',
  timeout: 300_000,
  use: {
    locale: 'ja-JP',
    timezoneId: 'Asia/Tokyo',
    colorScheme: 'light',
    reducedMotion: 'reduce',
  },
});
