// 抽出 Worker の座標の丸め、字形の文字列、フォントの判定、並べ方（設計書 5 章「座標の決まり」「受け渡しの型の作り方」、
// 6 章「`extracted` の並べ方」）。

import { describe, expect, it } from 'vitest';
import {
  DEFAULT_ASCENT,
  DEFAULT_DESCENT,
  extractDocument,
  extractPages,
  fontMetrics,
  limitEnd,
  newExtractCache,
  type PagesControl,
  type PageLike,
} from '../src/extract/extract.ts';
import { OP } from '../src/extract/ops.ts';
import { classifyFont, fontName, truncateUtf8 } from '../src/extract/fonts.ts';
import { ExtractBuilder } from '../src/extract/pack.ts';
import { asMatrix, multiply, rectUnits, toUnits, type Matrix } from '../src/extract/round.ts';
import { glyphTextKind, truncateGlyphText } from '../src/extract/text.ts';
import { FONT_BOLD, FONT_ITALIC, MathClass, PAGE, PAGE_FIELDS } from '../src/shared/layout.ts';
import { MAX_COORD_ABS, MAX_OPERATORS_PER_PAGE } from '../src/shared/limits.ts';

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

describe('rectUnits', () => {
  it('左上と右下の pt を、左上の角と 0 以上の幅と高さの整数にする', () => {
    expect(rectUnits(300, 220, 100, 200)).toEqual({ x: 6400, y: 12800, w: 12800, h: 1280 });
  });

  it('幅と高さを 2^24 までに収める', () => {
    expect(rectUnits(-1e9, 0, 1e9, 1)).toEqual({ x: -MAX_COORD_ABS, y: 0, w: MAX_COORD_ABS, h: 64 });
  });

  it('有限でない値があれば null にする', () => {
    expect(rectUnits(0, 0, Number.NaN, 1)).toBeNull();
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
    expect(asMatrix(new Float32Array([2, 0, 0, 2, 1, 1]))).toEqual([2, 0, 0, 2, 1, 1]);
    expect(asMatrix([Number.POSITIVE_INFINITY, 0, 0, 10, 0, 0])).toBeNull();
    expect(asMatrix([1, 0, 0, Number.NaN, 0, 0])).toBeNull();
    expect(asMatrix([1, 0, 0, 1, 0])).toBeNull();
    expect(asMatrix([1, 0, 0, 1, 0, '0'])).toBeNull();
    expect(asMatrix('100000')).toBeNull();
    expect(asMatrix(null)).toBeNull();
  });
});

describe('glyphTextKind', () => {
  it('空白だけの文字列は space、空の文字列は empty にする', () => {
    expect(glyphTextKind(' ')).toBe('space');
    expect(glyphTextKind(' ')).toBe('space');
    expect(glyphTextKind('')).toBe('empty');
  });

  it('結合文字で始まる文字列は combining、ほかは base にする', () => {
    expect(glyphTextKind('́')).toBe('combining');
    expect(glyphTextKind('a')).toBe('base');
    expect(glyphTextKind('fi')).toBe('base');
    expect(glyphTextKind('𝐱')).toBe('base');
  });

  it('C0 の制御文字の空白だけの文字列は、文字コードをそのまま文字にした字形として base にする', () => {
    // CMEX10 の大きい } は 0x09、⟨ と ⟩ は 0x0A と 0x0B で、pdf.js はタブと改行として返す（DPO の論文の PDF、2026-12-07）。
    expect(glyphTextKind('\t')).toBe('base');
    expect(glyphTextKind('\n')).toBe('base');
    expect(glyphTextKind('\u000b')).toBe('base');
    expect(glyphTextKind('\f')).toBe('base');
    expect(glyphTextKind('\r')).toBe('base');
    expect(glyphTextKind(' \t')).toBe('space');
  });
});

describe('truncateGlyphText', () => {
  it('コードポイントで 8 個までに切り詰め、サロゲートペアの文字を割らない', () => {
    expect(truncateGlyphText(`a${'́'.repeat(10)}`)).toBe(`a${'́'.repeat(7)}`);
    expect(truncateGlyphText('𝐱'.repeat(9))).toBe('𝐱'.repeat(8));
    expect(truncateGlyphText('fi')).toBe('fi');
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

describe('fontMetrics', () => {
  it('pdf.js のフォントのアセントとディセンダを使う', () => {
    expect(fontMetrics({ ascent: 0.694, descent: -0.194 })).toEqual({ ascent: 0.694, descent: -0.194 });
  });

  it('アセントかディセンダがないフォントでは、アセントを 0.75、ディセンダを -0.25 とする', () => {
    expect(DEFAULT_ASCENT).toBe(0.75);
    expect(DEFAULT_DESCENT).toBe(-0.25);
    expect(fontMetrics(null)).toEqual({ ascent: 0.75, descent: -0.25 });
    expect(fontMetrics({ ascent: 0.7 })).toEqual({ ascent: 0.75, descent: -0.25 });
  });

  it('ディセンダが正か、アセントが負か、高さが 0 のフォントでは、既定の値にする', () => {
    for (const f of [
      { ascent: 0.8, descent: 0.1 },
      { ascent: -0.1, descent: -0.5 },
      { ascent: 0, descent: 0 },
      { ascent: Number.NaN, descent: -0.2 },
    ]) {
      expect(fontMetrics(f)).toEqual({ ascent: 0.75, descent: -0.25 });
    }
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

  it('ImageRef の id には、それまでに足した ImageRef の数を使う', () => {
    const b = new ExtractBuilder();
    b.beginPage(0, 1, 1);
    expect(b.imageCount()).toBe(0);
    b.addImage({ id: 0, x: 0, y: 0, w: 1, h: 1, pixelWidth: 1, pixelHeight: 1 });
    expect(b.imageCount()).toBe(1);
  });

  it('1 ページの画像が 500 を超えたら images-per-page の上限のエラーにする', () => {
    const b = new ExtractBuilder();
    b.beginPage(0, 1, 1);
    for (let i = 0; i < 500; i += 1) b.addImage({ id: i, x: 0, y: 0, w: 1, h: 1, pixelWidth: 1, pixelHeight: 1 });
    expect(() => {
      b.addImage({ id: 500, x: 0, y: 0, w: 1, h: 1, pixelWidth: 1, pixelHeight: 1 });
    }).toThrow(expect.objectContaining({ item: 'images-per-page', limit: 500 }));
  });
});

describe('extractDocument（pdf.js の文書を真似た入力）', () => {
  /** letter の 1 ページの文書。commonObjs.get が投げるかと、命令の列を選べる。 */
  function fakeDoc(options: { getThrows: boolean; fnArray: number[]; argsArray: unknown[] }) {
    let cleaned = 0;
    const page: PageLike = {
      getViewport: () => ({ width: 612, height: 792, transform: [1, 0, 0, -1, 0, 792] }),
      getOperatorList: () => Promise.resolve({ fnArray: options.fnArray, argsArray: options.argsArray }),
      commonObjs: {
        has: () => true,
        get: () => {
          if (options.getThrows) throw new Error("Requesting object that isn't resolved yet");
          return { name: 'ABCDEF+CMR10', ascent: 0.75, descent: -0.25, fontMatrix: [0.001, 0, 0, 0.001, 0, 0] };
        },
      },
      objs: { has: () => false, get: () => null },
      cleanup: () => {
        cleaned += 1;
      },
    };
    return { doc: { numPages: 1, getPage: () => Promise.resolve(page) }, cleaned: () => cleaned };
  }

  it('commonObjs からフォントを引くと例外になるときは、名前のないフォントとして字形を取り出す', async () => {
    const { doc } = fakeDoc({
      getThrows: true,
      fnArray: [OP.beginText, OP.setFont, OP.setTextMatrix, OP.showText],
      argsArray: [null, ['g_d0_f1', 10], [[1, 0, 0, 1, 72, 700]], [[{ unicode: 'a', width: 500, isSpace: false }]]],
    });
    const out = await extractDocument(doc);
    expect(Array.from(out.fonts)).toEqual([0, 0, MathClass.None]);
    expect(new TextDecoder().decode(out.strings)).toBe('a');
    expect(out.glyphs.length).toBe(7);
  });

  it('ページの合間に control の終わりを縮めると、縮めた範囲のページだけを返し、始めたページの数を control に書く（ADR-0022）', async () => {
    const { doc: one } = fakeDoc({ getThrows: false, fnArray: [], argsArray: [] });
    const page = await one.getPage();
    const doc = { numPages: 10, getPage: () => Promise.resolve(page) };
    const started: number[] = [];
    const control: PagesControl = {
      end: 8,
      started: 2,
      pause: () => {
        started.push(control.started);
        // 3 ページ目（番号 2）を終えた合間に、5 ページ目の手前まで縮める。
        if (control.started === 3) limitEnd(control, 2, 5);
        return Promise.resolve();
      },
    };
    const out = await extractPages(doc, 2, 8, newExtractCache(), undefined, control);
    expect(out.pages.length / PAGE_FIELDS).toBe(3);
    expect([0, 1, 2].map((i) => out.pages[i * PAGE_FIELDS + PAGE.INDEX])).toEqual([2, 3, 4]);
    // 最後のページの後には譲らない。
    expect(started).toEqual([3, 4]);
  });

  it('limitEnd は、始めたページの数より小さくせず、少なくとも 1 ページを残し、今の終わりより大きくしない（ADR-0022）', () => {
    expect(limitEnd({ end: 12, started: 3 }, 0, 7)).toBe(7);
    expect(limitEnd({ end: 12, started: 9 }, 0, 7)).toBe(9);
    expect(limitEnd({ end: 12, started: 4 }, 4, 2)).toBe(5);
    expect(limitEnd({ end: 6, started: 3 }, 0, 9)).toBe(6);
    const control = { end: 12, started: 3 };
    limitEnd(control, 0, 7);
    expect(control.end).toBe(7);
  });

  it('1 ページを処理し終えるたびに、処理し終えたページの数とページの数で onPage を呼ぶ', async () => {
    const { doc: one } = fakeDoc({ getThrows: false, fnArray: [], argsArray: [] });
    const page = await one.getPage();
    const doc = { numPages: 3, getPage: () => Promise.resolve(page) };
    const calls: [number, number][] = [];
    await extractDocument(doc, (done, total) => {
      calls.push([done, total]);
    });
    expect(calls).toEqual([
      [1, 3],
      [2, 3],
      [3, 3],
    ]);
  });

  it('命令の数が上限を超えたら operators の上限のエラーにし、そのページの資源を解放する', async () => {
    const n = MAX_OPERATORS_PER_PAGE + 1;
    const { doc, cleaned } = fakeDoc({ getThrows: false, fnArray: new Array<number>(n).fill(0), argsArray: [] });
    await expect(extractDocument(doc)).rejects.toThrow(
      expect.objectContaining({ item: 'operators', limit: MAX_OPERATORS_PER_PAGE }),
    );
    expect(cleaned()).toBe(1);
  });
});
