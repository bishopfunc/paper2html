// 抽出 Worker の字形の分け方、座標の丸め、フォントの判定、並べ方（設計書 5 章「座標の決まり」「受け渡しの型の作り方」、
// 6 章「`extracted` の並べ方」）。pdf.js の結果を真似た入力から作る。

import { describe, expect, it } from 'vitest';
import { addTextItem } from '../src/extract/extract.ts';
import { classifyFont, fontName, truncateUtf8 } from '../src/extract/fonts.ts';
import { ExtractBuilder } from '../src/extract/pack.ts';
import { asMatrix, multiply, toUnits, type Matrix } from '../src/extract/round.ts';
import { splitText } from '../src/extract/text.ts';
import { FONT_BOLD, FONT_ITALIC, MathClass, PAGE, PAGE_FIELDS } from '../src/shared/layout.ts';
import { MAX_COORD_ABS } from '../src/shared/limits.ts';

/** A4 の縦のページ（scale 1）の viewport の行列。 */
const VIEWPORT: Matrix = [1, 0, 0, -1, 0, 842];

describe('toUnits', () => {
  it('pt を 1/64 pt の整数に四捨五入する', () => {
    expect(toUnits(1)).toBe(64);
    expect(toUnits(0.5078125)).toBe(33);
    expect(toUnits(-0.001)).toBe(0);
  });

  it('有限でない値は null にする', () => {
    expect(toUnits(Number.NaN)).toBeNull();
    expect(toUnits(Number.POSITIVE_INFINITY)).toBeNull();
  });

  it('±2^24 の範囲に収める', () => {
    expect(toUnits(1e9)).toBe(MAX_COORD_ABS);
    expect(toUnits(-1e9)).toBe(-MAX_COORD_ABS);
  });
});

describe('multiply', () => {
  it('pdf.js の Util.transform と同じ順に掛ける', () => {
    expect(multiply(VIEWPORT, [10, 0, 0, 10, 72, 700])).toEqual([10, 0, 0, -10, 72, 142]);
  });
});

describe('asMatrix', () => {
  it('6 つの有限の数でなければ null にする', () => {
    expect(asMatrix([1, 0, 0, 1, 0, 0])).toEqual([1, 0, 0, 1, 0, 0]);
    expect(asMatrix([Number.POSITIVE_INFINITY, 0, 0, 10, 0, 0])).toBeNull();
    expect(asMatrix([1, 0, 0, Number.NaN, 0, 0])).toBeNull();
    expect(asMatrix([1, 0, 0, 1, 0])).toBeNull();
    expect(asMatrix([1, 0, 0, 1, 0, '0'])).toBeNull();
  });
});

describe('splitText', () => {
  it('コードポイントで分け、サロゲートペアの文字を割らない', () => {
    expect(splitText('a𝐱b').pieces.map((p) => p.text)).toEqual(['a', '𝐱', 'b']);
  });

  it('結合文字は直前の文字と同じ字形に入れる', () => {
    expect(splitText('éx').pieces.map((p) => p.text)).toEqual(['é', 'x']);
  });

  it('先頭の結合文字は、それだけで 1 つの字形にする', () => {
    expect(splitText('́a').pieces.map((p) => p.text)).toEqual(['́', 'a']);
  });

  it('空白は字形にせず、その分の位置だけ進める', () => {
    const r = splitText('ab cd');
    expect(r.pieces.map((p) => [p.text, p.position])).toEqual([
      ['a', 0],
      ['b', 1],
      ['c', 3],
      ['d', 4],
    ]);
    expect(r.units).toBe(5);
  });

  it('コードポイントが 8 個を超える字形は先頭の 8 個に切り詰める', () => {
    expect(splitText(`a${'́'.repeat(10)}`).pieces[0]?.text).toBe(`a${'́'.repeat(7)}`);
  });
});

describe('classifyFont', () => {
  it('数式のフォントの名前の先頭から math_class を決める', () => {
    expect(classifyFont('CMMI10').mathClass).toBe(MathClass.MathItalic);
    expect(classifyFont('CMSY7').mathClass).toBe(MathClass.Symbol);
    expect(classifyFont('CMBSY10').mathClass).toBe(MathClass.Symbol);
    expect(classifyFont('StandardSymL').mathClass).toBe(MathClass.Symbol);
    expect(classifyFont('CMEX10').mathClass).toBe(MathClass.LargeSymbol);
    expect(classifyFont('MSBM10').mathClass).toBe(MathClass.Blackboard);
    expect(classifyFont('MSAM10').mathClass).toBe(MathClass.AmsSymbol);
    expect(classifyFont('RSFS10').mathClass).toBe(MathClass.Script);
    expect(classifyFont('EUFM10').mathClass).toBe(MathClass.Fraktur);
    expect(classifyFont('NimbusRomNo9L-Regu').mathClass).toBe(MathClass.None);
  });

  it('名前から斜体と太字を決める', () => {
    expect(classifyFont('NimbusRomNo9L-ReguItal').flags).toBe(FONT_ITALIC);
    expect(classifyFont('NimbusRomNo9L-Medi').flags).toBe(FONT_BOLD);
    expect(classifyFont('NimbusRomNo9L-MediItal').flags).toBe(FONT_ITALIC | FONT_BOLD);
    expect(classifyFont('CMBX10').flags).toBe(FONT_BOLD);
    expect(classifyFont('CMTI10').flags).toBe(FONT_ITALIC);
    expect(classifyFont('').flags).toBe(0);
  });
});

describe('fontName', () => {
  it('サブセットの接頭辞を除く', () => {
    expect(fontName('ABCDEF+CMR10')).toBe('CMR10');
  });

  it('UTF-8 で 128 バイトを超える名前は文字の境で切り詰める', () => {
    expect(truncateUtf8('あいう', 7)).toBe('あい');
    expect(new TextEncoder().encode(fontName('あ'.repeat(100))).length).toBe(126);
  });
});

describe('addTextItem', () => {
  function build(item: Parameters<typeof addTextItem>[1]) {
    const b = new ExtractBuilder();
    b.addFont('CMR10', 0, MathClass.None);
    b.beginPage(0, 38080, 53888);
    addTextItem(b, item, VIEWPORT);
    b.endPage();
    return b.build();
  }

  it('連なりの幅を文字数で割り、アセントとディセンダから高さと深さを求める', () => {
    const out = build({
      str: 'ab',
      transform: [10, 0, 0, 10, 72, 700],
      width: 10,
      fontId: 0,
      style: { ascent: 0.75, descent: -0.25 },
    });
    expect(Array.from(out.glyphs)).toEqual([
      72 * 64, 142 * 64, 5 * 64, 480, 160, 0, 640,
      77 * 64, 142 * 64, 5 * 64, 480, 160, 0, 640,
    ]);
    expect(new TextDecoder().decode(out.strings)).toBe('abCMR10');
    expect(Array.from(out.offsets)).toEqual([0, 1, 2, 7]);
  });

  it('水平でない文字は字形にせず skipped に数える', () => {
    const out = build({ str: 'ab', transform: [0, 10, -10, 0, 72, 700], width: 10, fontId: 0, style: undefined });
    expect(out.glyphs.length).toBe(0);
    expect(out.pages[PAGE.SKIPPED]).toBe(2);
  });

  it('有限でない値を含む字形は skipped に数える', () => {
    const out = build({ str: 'a', transform: [10, 0, 0, 10, Number.NaN, 700], width: 5, fontId: 0, style: undefined });
    expect(out.glyphs.length).toBe(0);
    expect(out.pages[PAGE.SKIPPED]).toBe(1);
  });

  it('ディセンダが正か、アセントが負のフォントでは、アセントを 0.75、ディセンダを -0.25 とする', () => {
    for (const style of [
      { ascent: 0.8, descent: 0.1 },
      { ascent: -0.1, descent: -0.5 },
    ]) {
      const out = build({ str: 'a', transform: [8, 0, 0, 8, 0, 0], width: 4, fontId: 0, style });
      expect([out.glyphs[3], out.glyphs[4]]).toEqual([384, 128]);
    }
  });

  it('styles に値がなければ、アセントを 0.75、ディセンダを -0.25 とする', () => {
    const out = build({ str: 'a', transform: [8, 0, 0, 8, 0, 0], width: 4, fontId: 0, style: undefined });
    expect(out.glyphs[3]).toBe(384);
    expect(out.glyphs[4]).toBe(128);
  });
});

describe('ExtractBuilder', () => {
  it('ページごとの字形の始まりの位置と数を PageInfo に入れる', () => {
    const b = new ExtractBuilder();
    b.addFont('', 0, MathClass.None);
    for (let p = 0; p < 2; p += 1) {
      b.beginPage(p, 100, 200);
      for (let i = 0; i <= p; i += 1) {
        b.addGlyph({ text: 'x', x: 0, y: 0, w: 1, h: 1, depth: 0, fontId: 0, size: 1 });
      }
      b.endPage();
    }
    const out = b.build();
    expect(out.pages.length).toBe(2 * PAGE_FIELDS);
    expect(out.pages[PAGE_FIELDS + PAGE.INDEX]).toBe(1);
    expect(out.pages[PAGE_FIELDS + PAGE.GLYPH_START]).toBe(1);
    expect(out.pages[PAGE_FIELDS + PAGE.GLYPH_COUNT]).toBe(2);
  });

  it('区切りの位置を UTF-8 のバイトで数える', () => {
    const b = new ExtractBuilder();
    b.addFont('F', 0, MathClass.None);
    b.beginPage(0, 1, 1);
    b.addGlyph({ text: 'é', x: 0, y: 0, w: 1, h: 1, depth: 0, fontId: 0, size: 1 });
    b.addGlyph({ text: '𝐱', x: 0, y: 0, w: 1, h: 1, depth: 0, fontId: 0, size: 1 });
    b.endPage();
    expect(Array.from(b.build().offsets)).toEqual([0, 2, 6, 7]);
  });
});
