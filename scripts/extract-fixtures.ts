// fixtures/pdf/ の PDF から抽出 Worker と同じ処理で受け渡しの型を作り、fixtures/extracted/ に JSON で保存する
// （fixtures/README.md、docs/dev/testing.md「テスト用のデータ」）。
// コアの単体テスト（crates/pdf2html-core/tests/fixtures.rs）が、この JSON を入力にする。
// 使い方：node scripts/extract-fixtures.ts [名前 ...]（名前を省くと、fixtures/extracted/ にある JSON をすべて作り直す）

import { readFileSync, readdirSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
import type { PDFDocumentProxy } from 'pdfjs-dist';
import { getDocument } from 'pdfjs-dist/legacy/build/pdf.mjs';
import { extractDocument } from '../extension/src/extract/extract.ts';
import type { Extracted } from '../extension/src/shared/layout.ts';
import { repoRoot } from './tools.ts';

const pdfDir = join(repoRoot, 'fixtures', 'pdf');
const outDir = join(repoRoot, 'fixtures', 'extracted');
const pdfjsDir = join(repoRoot, 'node_modules', 'pdfjs-dist');

/** 名前は英小文字、数字、`-` だけにする（パスに使うため。docs/dev/security.md）。 */
const NAME = /^[a-z0-9-]+$/;

function names(): string[] {
  const args = process.argv.slice(2);
  const list =
    args.length > 0
      ? args
      : readdirSync(outDir)
          .filter((f) => f.endsWith('.json'))
          .map((f) => f.slice(0, -'.json'.length));
  for (const n of list) {
    if (!NAME.test(n)) {
      console.error(`extract-fixtures: 名前は英小文字、数字、- だけにしてください: ${n}`);
      process.exit(1);
    }
  }
  return list;
}

function ints(a: ArrayLike<number>): string {
  return `[${Array.from(a).join(',')}]`;
}

/** 並べ方は extracted と同じ（設計書 6 章「`extracted` の並べ方」）。差分を読めるよう、項目ごとに 1 行にする。 */
function toJson(e: Extracted): string {
  const fields: [string, ArrayLike<number>][] = [
    ['pages', e.pages],
    ['glyphs', e.glyphs],
    ['rules', e.rules],
    ['paths', e.paths],
    ['images', e.images],
    ['fonts', e.fonts],
    ['strings', e.strings],
    ['offsets', e.offsets],
  ];
  return `{\n${fields.map(([k, v]) => `"${k}":${ints(v)}`).join(',\n')}\n}\n`;
}

for (const name of names()) {
  const data = new Uint8Array(readFileSync(join(pdfDir, `${name}.pdf`)));
  // 抽出 Worker と同じ設定にする（設計書 5 章「pdf.js の設定」）。Node では fake worker で動く。
  const task = getDocument({
    data,
    cMapUrl: join(pdfjsDir, 'cmaps') + '/',
    cMapPacked: true,
    standardFontDataUrl: join(pdfjsDir, 'standard_fonts') + '/',
    fontExtraProperties: true,
    disableFontFace: true,
    enableXfa: false,
    verbosity: 0,
  });
  try {
    const doc = (await task.promise) as unknown as PDFDocumentProxy;
    const extracted = await extractDocument(doc);
    writeFileSync(join(outDir, `${name}.json`), toJson(extracted));
    console.log(`extract-fixtures: ${name}.json`);
  } finally {
    await task.destroy();
  }
}
