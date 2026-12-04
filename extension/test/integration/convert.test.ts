// TypeScript で詰めた受け渡しの型を WASM のコアに渡すと、決めた形の出力と失敗が返る（ADR-0002、設計書 6 章「viewer とコア」）。
// 生成した TeX を KaTeX が例外を出さずに描けることも確かめる（docs/dev/testing.md「テストの層」）。

import katex from 'katex';
import { beforeAll, describe, expect, it } from 'vitest';
import { convert } from '../../pkg/pdf2html_wasm.js';
import { ExtractBuilder } from '../../src/extract/pack.ts';
import { parseConvertFailure, type ConvertOutput } from '../../src/shared/convert.ts';
import { MathClass, PAGE, type Extracted } from '../../src/shared/layout.ts';
import { katexOptions } from '../../src/viewer/render-math.ts';
import { loadWasm } from './wasm.ts';

beforeAll(() => {
  loadWasm();
});

function run(e: Extracted): ConvertOutput {
  return convert(e.pages, e.glyphs, e.rules, e.paths, e.images, e.fonts, e.strings, e.offsets) as ConvertOutput;
}

function failureOf(e: Extracted): unknown {
  try {
    run(e);
  } catch (x) {
    return parseConvertFailure(x);
  }
  return null;
}

/** 1 ページに、10 pt の字形を左から並べた入力。 */
function page(texts: string[]): Extracted {
  const b = new ExtractBuilder();
  const font = b.addFont('CMR10', 0, MathClass.None);
  b.beginPage(0, 595 * 64, 842 * 64);
  texts.forEach((text, i) => {
    b.addGlyph({ text, x: (72 + i * 5) * 64, y: 100 * 64, w: 5 * 64, h: 448, depth: 128, fontId: font, size: 640 });
  });
  b.endPage();
  return b.build();
}

describe('convert', () => {
  it('仮の実装では、ページの字形を並べた段落の HTML を返し、PDF の文字列をエスケープする', () => {
    const out = run(page(['a', '<', 'b']));
    expect(out.html).toBe('<section><p data-testid="viewer-paragraph">a&lt;b</p></section>');
    expect(out.math).toEqual([]);
    expect(out.figures).toEqual([]);
    expect(out.toc).toEqual([]);
    expect(out.stats.glyphs).toBe(3);
  });

  it('ASCII でない文字を UTF-8 のバイトの区切りで受け渡す', () => {
    // 4 バイトの文字には、数式の記号（U+1D400〜U+1D7FF は数式の字形になる。設計書 7 章）でない文字を使う。
    expect(run(page(['é', '𠮷'])).html).toBe('<section><p data-testid="viewer-paragraph">é𠮷</p></section>');
  });

  it('字形が 1 つもなければ no-text を投げる', () => {
    expect(failureOf(page([]))).toEqual({ kind: 'no-text' });
  });

  it('ページの字形の範囲が列の外を指せば invalid-input を投げる', () => {
    const e = page(['a']);
    e.pages[PAGE.GLYPH_COUNT] = 2;
    expect(failureOf(e)).toEqual({ kind: 'invalid-input', item: 'page-glyphs' });
  });

  it('コードポイントが 8 個を超える字形の文字列は limit を投げる', () => {
    expect(failureOf(page(['abcdefghi']))).toEqual({ kind: 'limit', item: 'glyph-text', limit: 8 });
  });
});

describe('KaTeX（結合）', () => {
  it('仮の組み立てが作る \\text{…} の TeX を、設計書 7 章の設定で例外なく描ける', () => {
    const tex = '\\text{a\\textbackslash{}\\{\\}\\$\\&\\#\\_\\%\\textasciicircum{}\\textasciitilde{}}';
    expect(() => katex.renderToString(tex, katexOptions(false))).not.toThrow();
  });
});
