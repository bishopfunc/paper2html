// 拡張を dist/ にビルドする（AGENTS.md「コマンド」の npm run build、設計書 5 章「pdf.js の設定」、12 章）。
//
// - service worker（background.js）、viewer.html、抽出 Worker を別のファイルとして出す。
// - pdf.js の pdf.worker.mjs、cmaps/、standard_fonts/、wasm/ を dist/pdfjs/ に写す。
// - KaTeX の CSS と字体、コアの WASM は、Vite が別のファイルとして出す。
// - どの資源も data: と blob: の URL に埋め込まない（assetsInlineLimit: 0）。CSP の案（設計書 12 章）で
//   worker-src 'self'、font-src 'self' にしても動くようにするため。

import { cpSync, existsSync, mkdirSync } from 'node:fs';
import { resolve } from 'node:path';
import { defineConfig, type Plugin } from 'vite';

const root = import.meta.dirname;
const outDir = resolve(root, 'dist');

/** pdf.js の資源を dist/pdfjs/ に写す。 */
function copyPdfjsAssets(): Plugin {
  const pdfjs = resolve(root, 'node_modules/pdfjs-dist');
  const targets: readonly (readonly [string, string])[] = [
    ['build/pdf.worker.mjs', 'pdf.worker.mjs'],
    ['cmaps', 'cmaps'],
    ['standard_fonts', 'standard_fonts'],
    ['wasm', 'wasm'],
  ];
  return {
    name: 'pdf2html-copy-pdfjs-assets',
    apply: 'build',
    closeBundle() {
      const dest = resolve(outDir, 'pdfjs');
      mkdirSync(dest, { recursive: true });
      for (const [from, to] of targets) {
        const src = resolve(pdfjs, from);
        if (!existsSync(src)) throw new Error(`pdf.js の資源がない: ${from}`);
        cpSync(src, resolve(dest, to), { recursive: true });
      }
    },
  };
}

export default defineConfig({
  root: resolve(root, 'extension/src/viewer'),
  publicDir: resolve(root, 'extension/public'),
  base: './',
  build: {
    outDir,
    emptyOutDir: true,
    target: 'es2023',
    assetsInlineLimit: 0,
    modulePreload: { polyfill: false },
    sourcemap: false,
    rolldownOptions: {
      input: {
        viewer: resolve(root, 'extension/src/viewer/viewer.html'),
        background: resolve(root, 'extension/src/background/index.ts'),
      },
      output: {
        entryFileNames: (chunk) => (chunk.name === 'background' ? 'background.js' : 'assets/[name]-[hash].js'),
      },
    },
  },
  worker: {
    format: 'es',
  },
  plugins: [copyPdfjsAssets()],
});
