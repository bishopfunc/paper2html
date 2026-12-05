// npm run e2e:real の設定（docs/dev/e2e.md「実在の論文で表示の崩れを確かめる」）。
// use はルートの playwright.config.ts と同じにする。手元の PDF を 1 つずつ確かめるので、並列にしない。
// 報告（スクリーンショットを含む）は playwright-report/real に書く（.gitignore の playwright-report/ に入る）。

import { defineConfig } from '@playwright/test';

export default defineConfig({
  testDir: '.',
  testMatch: '**/*.real.ts',
  outputDir: '../../test-results/real',
  forbidOnly: !!process.env['CI'],
  retries: 0,
  workers: 1,
  reporter: [['list'], ['html', { open: 'never', outputFolder: '../../playwright-report/real' }]],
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
