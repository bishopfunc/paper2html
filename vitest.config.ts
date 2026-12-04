// Vitest の設定（docs/dev/testing.md「テストの層」）。
// 単体は extension/test/、TypeScript と WASM の結合は extension/test/integration/ に置く。
// 結合は npm run build:wasm で作った extension/pkg/ を読むので、npm run check は build:wasm のあとに vitest を流す。
// DOM が要るテストは、ファイルの先頭に `// @vitest-environment jsdom` を書く。

import { defineConfig } from 'vitest/config';

export default defineConfig({
  test: {
    include: ['extension/test/**/*.test.ts', 'bench/**/*.test.ts'],
    environment: 'node',
    restoreMocks: true,
  },
});
