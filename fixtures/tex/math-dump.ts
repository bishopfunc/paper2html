// 数式の確認用の PDF（fixtures/pdf/math-*.pdf）から、コアの入力にあたる字形、Font、Rule を書き出す
// （設計書 14 章「数式」。コアの単体テスト crates/pdf2html-core/src/math/fixture_tests.rs が読む）。
//
// 字形と Font は抽出 Worker と同じ extractDocument で作る。
// Rule は抽出 Worker がまだ取り出さないので、設計書 5 章「受け渡しの型の作り方」の Rule の 2 と 3 を簡単にした規則で、
// ここで getOperatorList から作る（抽出 Worker が Rule を取り出すようになったら、そちらに置き換える）。
// コアの単体テストで pdf.js を動かせないため、PDF を作り直したら、このスクリプトで書き出し直してコミットする。
// 使い方：node fixtures/tex/math-dump.ts（npm run fixtures の後に流す）

import { readFileSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { getDocument, OPS, type PDFDocumentProxy } from 'pdfjs-dist/legacy/build/pdf.mjs';
import { extractDocument } from '../../extension/src/extract/extract.ts';
import { FONT_FIELDS, GLYPH_FIELDS, PAGE, PAGE_FIELDS } from '../../extension/src/shared/layout.ts';

const NAMES = ['math-cm', 'math-ptm'];
const root = join(import.meta.dirname, '..', '..');
const pdfjsDir = join(root, 'node_modules', 'pdfjs-dist');

type Matrix = [number, number, number, number, number, number];
const mul = (m: Matrix, n: Matrix): Matrix => [
  m[0] * n[0] + m[2] * n[1],
  m[1] * n[0] + m[3] * n[1],
  m[0] * n[2] + m[2] * n[3],
  m[1] * n[2] + m[3] * n[3],
  m[0] * n[4] + m[2] * n[5] + m[4],
  m[1] * n[4] + m[3] * n[5] + m[5],
];
const apply = (m: Matrix, x: number, y: number): [number, number] => [
  m[0] * x + m[2] * y + m[4],
  m[1] * x + m[3] * y + m[5],
];
const units = (pt: number): number => Math.round(pt * 64);
/** 列の値（範囲外なら 0）。 */
const at = (a: ArrayLike<number>, i: number): number => a[i] ?? 0;

const STROKES = new Set<number>([
  OPS.stroke,
  OPS.closeStroke,
  OPS.fillStroke,
  OPS.eoFillStroke,
  OPS.closeFillStroke,
  OPS.closeEOFillStroke,
]);
const FILLS = new Set<number>([
  OPS.fill,
  OPS.eoFill,
  OPS.fillStroke,
  OPS.eoFillStroke,
  OPS.closeFillStroke,
  OPS.closeEOFillStroke,
]);

/** 1 ページの Rule を、ページの左上を原点にした 1/64 pt の矩形（x、y、w、h）で返す。 */
async function pageRules(doc: PDFDocumentProxy, pageNumber: number): Promise<number[][]> {
  const page = await doc.getPage(pageNumber);
  const viewport = page.getViewport({ scale: 1 });
  const ops = await page.getOperatorList();
  let ctm = viewport.transform as Matrix;
  let lineWidth = 1;
  const stack: [Matrix, number][] = [];
  const rules: number[][] = [];
  for (let k = 0; k < ops.fnArray.length; k += 1) {
    const fn = ops.fnArray[k];
    const args = ops.argsArray[k] as unknown[];
    if (fn === OPS.save) stack.push([ctm, lineWidth]);
    else if (fn === OPS.restore) [ctm, lineWidth] = stack.pop() ?? [ctm, lineWidth];
    else if (fn === OPS.transform) ctm = mul(ctm, args as Matrix);
    else if (fn === OPS.setLineWidth) lineWidth = args[0] as number;
    else if (fn === OPS.paintFormXObjectBegin) {
      stack.push([ctm, lineWidth]);
      const m = args[0] as Matrix | null;
      if (m) ctm = mul(ctm, m);
    } else if (fn === OPS.paintFormXObjectEnd) [ctm, lineWidth] = stack.pop() ?? [ctm, lineWidth];
    else if (fn === OPS.constructPath) {
      const paint = args[0] as number;
      const data = (args[1] as ArrayLike<number>[] | null)?.[0] ?? [];
      // サブパスごとに点の列にする（0 = M、1 = L、2 = C、3 = Q、4 = Z）。
      const subpaths: { pts: [number, number][]; curve: boolean }[] = [];
      for (let i = 0; i < data.length; ) {
        const code = data[i++];
        if (code === 0) {
          subpaths.push({ pts: [apply(ctm, at(data, i), at(data, i + 1))], curve: false });
          i += 2;
        } else if (code === 1) {
          subpaths.at(-1)?.pts.push(apply(ctm, at(data, i), at(data, i + 1)));
          i += 2;
        } else if (code === 2) {
          if (subpaths.at(-1)) subpaths.at(-1)!.curve = true;
          i += 6;
        } else if (code === 3) {
          if (subpaths.at(-1)) subpaths.at(-1)!.curve = true;
          i += 4;
        }
      }
      // 線の太さは、行列の縦の拡大率で写す（水平の線だけを扱う）。
      const thickness = Math.max(lineWidth * Math.hypot(ctm[2], ctm[3]), 1 / 64);
      for (const sp of subpaths) {
        if (sp.curve) continue;
        const xs = sp.pts.map((p) => p[0]);
        const ys = sp.pts.map((p) => p[1]);
        const x0 = Math.min(...xs);
        const x1 = Math.max(...xs);
        const y0 = Math.min(...ys);
        const y1 = Math.max(...ys);
        if (STROKES.has(paint) && sp.pts.length === 2 && Math.abs(y1 - y0) < 1e-3 && x1 > x0) {
          rules.push([units(x0), units(y0 - thickness / 2), units(x1 - x0), Math.max(1, units(thickness))]);
        } else if (FILLS.has(paint) && sp.pts.length >= 4 && sp.pts.length <= 5 && x1 > x0 && y1 > y0) {
          if (Math.min(x1 - x0, y1 - y0) <= 1) rules.push([units(x0), units(y0), units(x1 - x0), units(y1 - y0)]);
        }
      }
    }
  }
  page.cleanup();
  return rules;
}

const hex = (bytes: Uint8Array): string => Buffer.from(bytes).toString('hex');

for (const name of NAMES) {
  const data = new Uint8Array(readFileSync(join(root, 'fixtures', 'pdf', `${name}.pdf`)));
  const doc = await getDocument({
    data,
    standardFontDataUrl: join(pdfjsDir, 'standard_fonts') + '/',
    cMapUrl: join(pdfjsDir, 'cmaps') + '/',
    cMapPacked: true,
    fontExtraProperties: true,
    disableFontFace: true,
    verbosity: 0,
  }).promise;
  const e = await extractDocument(doc as unknown as Parameters<typeof extractDocument>[0]);
  const out: string[] = [
    `# ${name}.pdf から fixtures/tex/math-dump.ts が書き出した、コアの入力（手で直さない）。`,
    '# page <幅> <高さ> / font <flags> <math_class> <名前の UTF-8 の 16 進> / glyph <x> <y> <w> <h> <depth> <font> <size> <文字の UTF-8 の 16 進> / rule <x> <y> <w> <h>',
  ];
  const strings = e.strings;
  const offsets = e.offsets;
  const nFonts = e.fonts.length / FONT_FIELDS;
  const nGlyphs = e.glyphs.length / GLYPH_FIELDS;
  // 文字列の並びは、Glyph の text が先、Font の name が後（設計書 6 章「`extracted` の並べ方」）。
  const str = (k: number): Uint8Array => strings.subarray(at(offsets, k), at(offsets, k + 1));
  for (let f = 0; f < nFonts; f += 1) {
    const flags = e.fonts[f * FONT_FIELDS + 1];
    const cls = e.fonts[f * FONT_FIELDS + 2];
    out.push(`font ${flags} ${cls} ${hex(str(nGlyphs + f))}`);
  }
  const nPages = e.pages.length / PAGE_FIELDS;
  for (let p = 0; p < nPages; p += 1) {
    const base = p * PAGE_FIELDS;
    out.push(`page ${e.pages[base + PAGE.WIDTH]} ${e.pages[base + PAGE.HEIGHT]}`);
    const start = at(e.pages, base + PAGE.GLYPH_START);
    const count = at(e.pages, base + PAGE.GLYPH_COUNT);
    for (let g = start; g < start + count; g += 1) {
      const v = e.glyphs.subarray(g * GLYPH_FIELDS, (g + 1) * GLYPH_FIELDS);
      out.push(`glyph ${Array.from(v).join(' ')} ${hex(str(g))}`);
    }
    for (const r of await pageRules(doc, p + 1)) out.push(`rule ${r.join(' ')}`);
  }
  writeFileSync(join(root, 'fixtures', 'tex', `${name}.input.txt`), out.join('\n') + '\n');
  console.log(`math-dump: ${name}.input.txt`);
  await doc.loadingTask.destroy();
}
