// GitHub Pages に公開する reader を dist-site/ にビルドする（ADR-0008、AGENTS.md「コマンド」の npm run build:site）。
//
// - 公開の URL は https://bishopfunc.github.io/pdf2html_chrome_extension/reader/ なので、base をその道にし、
//   dist-site/reader/ に出す。GitHub Actions は dist-site/ をサイトの根として上げる（.github/workflows/pages.yml）。
// - KaTeX の CSS と字体も Vite が reader と同じオリジンのファイルとして出し、外のサイトから読まない（ADR-0008）。
// - どの資源も data: と blob: の URL に埋め込まない（assetsInlineLimit: 0）。reader の CSP（site/reader/index.html、
//   設計書 12 章「reader の公開」）は、字体と CSS を reader のパスに絞り、data: を許さないので、埋め込んだ字体が読めなくなるため。
// - reader はコアの WASM を使わないので、npm run build:wasm なしでビルドできる（Pages のジョブに Rust が要らない）。

import { resolve } from 'node:path';
import { defineConfig } from 'vite';

const root = import.meta.dirname;

export default defineConfig({
  root: resolve(root, 'site/reader'),
  base: '/pdf2html_chrome_extension/reader/',
  publicDir: false,
  build: {
    outDir: resolve(root, 'dist-site/reader'),
    emptyOutDir: true,
    target: 'es2023',
    assetsInlineLimit: 0,
    modulePreload: { polyfill: false },
    sourcemap: false,
  },
});
