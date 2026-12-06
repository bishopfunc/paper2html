// fixtures の PDF を Node の pdfjs-dist（legacy）で開き、抽出 Worker と同じ関数で受け渡しの型を作る
// （設計書 5 章「受け渡しの型の作り方」、14 章「図と画像」、15 章 U3 の続き）。
// 期待値は fixtures/tex/extract.tex に書いた座標から手で計算した値（letter、612 × 792 pt）。

import { readFileSync } from 'node:fs';
import { join } from 'node:path';
import * as pdfjs from 'pdfjs-dist/legacy/build/pdf.mjs';
import { describe, expect, it } from 'vitest';
import { extractDocument, type DocumentLike } from '../src/extract/extract.ts';
import { ANNOTATION_MODE_DISABLE, OP } from '../src/extract/ops.ts';
import { GLYPH_FIELDS, IMAGE_FIELDS, MathClass, PAGE, PAGE_FIELDS, PATH_FIELDS, RULE_FIELDS, type Extracted } from '../src/shared/layout.ts';

const root = join(import.meta.dirname, '..', '..');
const dist = join(root, 'node_modules', 'pdfjs-dist');

async function open(name: string): Promise<DocumentLike> {
  const data = new Uint8Array(readFileSync(join(root, 'fixtures', 'pdf', name)));
  return pdfjs.getDocument({
    data,
    fontExtraProperties: true,
    standardFontDataUrl: `${dist}/standard_fonts/`,
    cMapUrl: `${dist}/cmaps/`,
    cMapPacked: true,
    verbosity: 0,
  }).promise;
}

function page(out: Extracted, p: number): number[] {
  return Array.from(out.pages.subarray(p * PAGE_FIELDS, (p + 1) * PAGE_FIELDS));
}

function records(a: Int32Array, fields: number, start: number, count: number): number[][] {
  const r: number[][] = [];
  for (let i = start; i < start + count; i += 1) r.push(Array.from(a.subarray(i * fields, (i + 1) * fields)));
  return r;
}

function texts(out: Extracted, start: number, count: number): string[] {
  const dec = new TextDecoder();
  const r: string[] = [];
  for (let i = start; i < start + count; i += 1) r.push(dec.decode(out.strings.subarray(out.offsets[i], out.offsets[i + 1])));
  return r;
}

function fontNames(out: Extracted): string[] {
  const n = out.glyphs.length / GLYPH_FIELDS;
  return texts(out, n, out.fonts.length / 3);
}

describe('OP（pdf.js の命令の番号）', () => {
  it('pdfjs-dist の OPS と同じ番号にする', () => {
    for (const [name, value] of Object.entries(OP)) {
      expect([name, pdfjs.OPS[name as keyof typeof pdfjs.OPS]]).toEqual([name, value]);
    }
    expect(pdfjs.AnnotationMode.DISABLE).toBe(ANNOTATION_MODE_DISABLE);
  });
});

describe('extractDocument（extract.pdf）', () => {
  it('1 ページ目：背景、白い面、クリップを除き、線を Rule に、面を PathBox に、インライン画像を ImageRef にする', async () => {
    const out = await extractDocument(await open('extract.pdf'));
    const [index, width, height, skipped, gs, gc, rs, rc, ps, pc, is, ic] = page(out, 0);
    expect([index, width, height, skipped]).toEqual([0, 612 * 64, 792 * 64, 0]);
    expect(texts(out, gs ?? 0, gc ?? 0).join('')).toBe('HelloWorld.');
    expect(records(out.rules, RULE_FIELDS, rs ?? 0, rc ?? 0)).toEqual([
      // 1 回の stroke の 2 本の水平線（線幅 0.5、y = 792 − 200 と 792 − 220）。
      [6400, 37872, 12800, 32],
      [6400, 36592, 12800, 32],
      // 線幅 0 の垂直線（x = 320、y = 792 − 180 から 80 pt）。
      [20480, 39168, 1, 5120],
      // 塗った高さ 0.5 の矩形（y = 792 − 300.5）。
      [6400, 31456, 12800, 32],
    ]);
    expect(records(out.paths, PATH_FIELDS, ps ?? 0, pc ?? 0)).toEqual([
      // 斜めの線。
      [25600, 28288, 3200, 3200],
      // 重なる 2 つの赤い矩形をまとめたもの（x 400〜490、y 792 − 190〜792 − 100）。
      [25600, 38528, 5760, 5760],
      // 離れた赤い矩形。
      [33280, 43008, 1280, 1280],
      // 曲線の青い面（制御点を含む外接矩形）。
      [6400, 12288, 9600, 6400],
    ]);
    // 2 × 2 画素のインライン画像を、x 450、y 792 − 720 に 20 pt 四方で置いたもの。
    expect(records(out.images, IMAGE_FIELDS, is ?? 0, ic ?? 0)).toEqual([[0, 28800, 4608, 1280, 1280, 2, 2]]);
  });

  it('2 ページ目：回した文字を skipped に数えて描いた範囲を PathBox にし、分数と表の罫線と Form XObject の線を Rule に、回した画像の画素数を入れ替える', async () => {
    const out = await extractDocument(await open('extract.pdf'));
    const [index, , , skipped, gs, gc, rs, rc, , pc, is, ic] = page(out, 1);
    // 回した 2 字の外接矩形は隣り合うので、まとめて 1 つの PathBox になる（設計書 5 章「Glyph の分け方」）。
    expect([index, skipped, pc]).toEqual([1, 2, 1]);
    expect(texts(out, gs ?? 0, gc ?? 0).join('')).toBe('Fractionab.xy');
    const rules = records(out.rules, RULE_FIELDS, rs ?? 0, rc ?? 0);
    // 分数の横線 1 本、表の水平線 2 本と垂直線 3 本、Form XObject の線（2 倍に拡大）1 本。
    expect(rules.length).toBe(7);
    // Form XObject の線：50 bp × 0.4 bp を 2 倍にした 100 pt × 0.8 pt。
    expect(rules[6]?.slice(2)).toEqual([6400, 51]);
    const images = records(out.images, IMAGE_FIELDS, is ?? 0, ic ?? 0);
    // 2 × 3 画素の画像を 100 × 50 pt に置いたものと、それを 90 度回したもの。
    expect(images.map((r) => r.slice(3))).toEqual([
      [6400, 3200, 2, 3],
      [3200, 6400, 3, 2],
    ]);
    expect(images.map((r) => r[0])).toEqual([1, 2]);
  });

  it('3 ページ目（/Rotate 90）：画面で横書きに見える文字を Glyph にし、PDF で水平な線を垂直の Rule にする', async () => {
    const out = await extractDocument(await open('extract.pdf'));
    const [, width, height, skipped, gs, gc, rs, rc] = page(out, 2);
    expect([width, height]).toEqual([792 * 64, 612 * 64]);
    // PDF の座標で水平な "Side" は、画面では縦になる。
    expect(skipped).toBe(4);
    expect(texts(out, gs ?? 0, gc ?? 0).join('')).toBe('Across');
    // PDF の y = 700 の水平線（x 100〜200、線幅 1）は、画面の x = 700 の垂直線になる。
    expect(records(out.rules, RULE_FIELDS, rs ?? 0, rc ?? 0)).toEqual([[44768, 6400, 64, 6400]]);
  });

  it('Font の名前からサブセットの接頭辞を除き、数式のフォントの種類を入れる', async () => {
    const out = await extractDocument(await open('extract.pdf'));
    expect(fontNames(out)).toEqual(['CMR10', 'CMMI7']);
    expect(Array.from(out.fonts)).toEqual([0, 0, MathClass.None, 1, 0, MathClass.MathItalic]);
  });
});

describe('extractDocument（basic.pdf）', () => {
  it('ソースの文字を空白なしで読みの順に取り出す', async () => {
    const out = await extractDocument(await open('basic.pdf'));
    const all = texts(out, 0, out.glyphs.length / GLYPH_FIELDS).join('');
    expect(all.startsWith('AMinimalPaperforpdf2htmlAliceExampleBobExampleAbstract')).toBe(true);
    expect(out.pages[PAGE.SKIPPED]).toBe(0);
  });

  it('字形の位置が、getTextContent の各 TextItem の始まりの位置と 1/64 pt 以内で合う（15 章 U3 の続き）', async () => {
    const out = await extractDocument(await open('basic.pdf'));
    const doc = await open('basic.pdf');
    const p = await doc.getPage(1);
    const proxy = p as unknown as pdfjs.PDFPageProxy;
    const vp = proxy.getViewport({ scale: 1 });
    const content = await proxy.getTextContent();
    const n = out.glyphs.length / GLYPH_FIELDS;
    let checked = 0;
    for (const item of content.items) {
      if (!('str' in item) || item.str.trim() === '') continue;
      const m = pdfjs.Util.transform(vp.transform, item.transform);
      const x = (m[4] ?? 0) * 64;
      const y = (m[5] ?? 0) * 64;
      let best = Number.POSITIVE_INFINITY;
      for (let i = 0; i < n; i += 1) {
        if (Math.abs((out.glyphs[i * GLYPH_FIELDS + 1] ?? 0) - y) > 1) continue;
        best = Math.min(best, Math.abs((out.glyphs[i * GLYPH_FIELDS] ?? 0) - x));
      }
      expect(best).toBeLessThanOrEqual(1);
      checked += 1;
    }
    expect(checked).toBe(34);
  });

  it('fontExtraProperties で引いたフォント名を使う', async () => {
    const out = await extractDocument(await open('basic.pdf'));
    expect(fontNames(out)).toEqual(['CMR17', 'CMR12', 'CMBX9', 'CMR9', 'CMBX12', 'CMR10', 'CMMI10', 'CMR7', 'CMSY10']);
  });
});
