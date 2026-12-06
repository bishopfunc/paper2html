// getOperatorList の命令の解釈（設計書 5 章「受け渡しの型の作り方」「座標の決まり」、15 章 U3 の続き）。
// pdf.js の命令の列を真似た入力から作る Glyph、Rule、PathBox、ImageRef を確かめる。
// 期待値は、letter のページ（612 × 792 pt、viewport は y を反転して 792 だけ下げる）で手で計算した値。

import { describe, expect, it } from 'vitest';
import { interpretPage, type FontInfo, type PageOperators } from '../src/extract/operators.ts';
import { DRAW, OP } from '../src/extract/ops.ts';
import { ExtractBuilder } from '../src/extract/pack.ts';
import type { Matrix, UnitRect } from '../src/extract/round.ts';
import { GLYPH_FIELDS, IMAGE_FIELDS, MathClass, PAGE, RULE_FIELDS, type Extracted } from '../src/shared/layout.ts';

const VIEWPORT: Matrix = [1, 0, 0, -1, 0, 792];
const FONT: FontInfo = { id: 0, widthScale: 0.001, ascent: 0.75, descent: -0.25, vertical: false };

type Op = readonly [number, readonly unknown[]];

interface Run {
  out: Extracted;
  boxes: UnitRect[];
  texts: string[];
}

function run(ops: readonly Op[], options: Partial<Pick<PageOperators, 'imageSize' | 'imageSizes' | 'font'>> = {}): Run {
  const b = new ExtractBuilder();
  b.addFont('F', 0, MathClass.None);
  b.addFont('V', 0, MathClass.None);
  b.beginPage(0, 612 * 64, 792 * 64);
  const boxes = interpretPage(b, {
    fnArray: ops.map((o) => o[0]),
    argsArray: ops.map((o) => o[1]),
    viewport: VIEWPORT,
    size: { width: 612, height: 792 },
    font: options.font ?? ((name) => (name === 'V' ? { ...FONT, id: 1, vertical: true } : FONT)),
    imageSizes: options.imageSizes ?? new Map(),
    imageSize: options.imageSize ?? (() => null),
  });
  b.endPage();
  const out = b.build();
  const dec = new TextDecoder();
  const n = out.glyphs.length / GLYPH_FIELDS;
  const texts: string[] = [];
  for (let i = 0; i < n; i += 1) texts.push(dec.decode(out.strings.subarray(out.offsets[i], out.offsets[i + 1])));
  return { out, boxes, texts };
}

/** i 番目の Glyph の 7 つの整数（x、y、w、h、depth、font_id、size）。 */
function glyph(out: Extracted, i: number): number[] {
  return Array.from(out.glyphs.subarray(i * GLYPH_FIELDS, (i + 1) * GLYPH_FIELDS));
}

function g(unicode: string, width: number, isSpace = false): Record<string, unknown> {
  return { unicode, width, isSpace, originalCharCode: 0, fontChar: '', accent: null, isInFont: true };
}

const BT: Op = [OP.beginText, []];
const font = (size: number, name = 'F'): Op => [OP.setFont, [name, size]];
const tm = (...m: number[]): Op => [OP.setTextMatrix, [m]];
const show = (...glyphs: unknown[]): Op => [OP.showText, [glyphs]];

describe('interpretPage（字形の位置）', () => {
  it('字形ごとの幅と TJ の数から位置を進め、アセントとディセンダから高さと深さを求める', () => {
    const { out, texts } = run([BT, font(10), tm(1, 0, 0, 1, 72, 700), show(g('A', 500), -250, g('B', 600))]);
    expect(texts).toEqual(['A', 'B']);
    // A：x = 72 pt、ベースライン = 792 − 700 = 92 pt、幅 5 pt、高さ 7.5 pt、深さ 2.5 pt、大きさ 10 pt。
    expect(glyph(out, 0)).toEqual([4608, 5888, 320, 480, 160, 0, 640]);
    // B：A の幅 5 pt と、TJ の −250 で 2.5 pt 右へ進んで 79.5 pt。幅 6 pt。
    expect(glyph(out, 1)).toEqual([5088, 5888, 384, 480, 160, 0, 640]);
  });

  it('次の showText は、前の showText が進めた位置から始める', () => {
    const { out } = run([BT, font(10), tm(1, 0, 0, 1, 72, 700), show(g('A', 500)), show(g('B', 500))]);
    expect(glyph(out, 1)[0]).toBe(77 * 64);
  });

  it('文字の間隔と、空白の字形に足す語の間隔で位置を進め、空白は Glyph にしない', () => {
    const { out, texts } = run([
      BT,
      font(10),
      [OP.setCharSpacing, [1]],
      [OP.setWordSpacing, [2]],
      tm(1, 0, 0, 1, 72, 700),
      show(g('A', 500), g(' ', 250, true), g('B', 500)),
    ]);
    expect(texts).toEqual(['A', 'B']);
    // A の後 5 + 1 = 6 pt、空白の後 2.5 + 2 + 1 = 5.5 pt 進んで、B は 83.5 pt。
    expect(glyph(out, 1)[0]).toBe(5344);
    expect(out.pages[PAGE.SKIPPED]).toBe(0);
  });

  it('水平の倍率を字形の幅と位置の進み方に掛ける', () => {
    const { out } = run([BT, font(10), [OP.setHScale, [50]], tm(1, 0, 0, 1, 72, 700), show(g('A', 500), g('B', 500))]);
    expect(glyph(out, 0).slice(0, 3)).toEqual([4608, 5888, 160]);
    expect(glyph(out, 1)[0]).toBe(4768);
  });

  it('文字の上下の位置（Ts）でベースラインを上げる', () => {
    const { out } = run([BT, font(10), [OP.setTextRise, [3]], tm(1, 0, 0, 1, 72, 700), show(g('A', 500))]);
    expect(glyph(out, 0)[1]).toBe(89 * 64);
  });

  it('CTM と文字の行列を掛けて位置と大きさを求める', () => {
    const { out } = run([[OP.transform, [2, 0, 0, 2, 0, 0]], BT, font(10), tm(1, 0, 0, 1, 36, 350), show(g('A', 500))]);
    expect(glyph(out, 0)).toEqual([4608, 5888, 640, 960, 320, 0, 1280]);
  });

  it('行送り（TD と T*）で次の行に移る', () => {
    const { out } = run([
      BT,
      font(10),
      tm(1, 0, 0, 1, 72, 700),
      [OP.setLeadingMoveText, [0, -12]],
      show(g('A', 500)),
      [OP.nextLine, []],
      show(g('B', 500)),
    ]);
    expect(glyph(out, 0).slice(0, 2)).toEqual([4608, 104 * 64]);
    expect(glyph(out, 1).slice(0, 2)).toEqual([4608, 116 * 64]);
  });

  it('TL の行送りと T* で次の行に移り、Td で行の始まりから動かす', () => {
    const { out } = run([
      BT,
      font(10),
      tm(1, 0, 0, 1, 72, 700),
      [OP.setLeading, [14]],
      [OP.nextLine, []],
      show(g('A', 500)),
      [OP.moveText, [10, -6]],
      show(g('B', 500)),
    ]);
    // T* で y = 700 − 14 = 686 pt（下向きの座標で 106 pt）。Td は行の始まり（x 72 pt）から (10, −6) 動かす。
    expect(glyph(out, 0).slice(0, 2)).toEqual([4608, 106 * 64]);
    expect(glyph(out, 1).slice(0, 2)).toEqual([82 * 64, 112 * 64]);
  });

  it('save と restore で、CTM とフォントサイズを戻す', () => {
    const { out } = run([
      font(10),
      [OP.save, []],
      [OP.transform, [2, 0, 0, 2, 0, 0]],
      font(20),
      [OP.restore, []],
      BT,
      tm(1, 0, 0, 1, 72, 700),
      show(g('A', 500)),
    ]);
    expect(glyph(out, 0)[6]).toBe(640);
  });

  it('setGState の Font でフォントとフォントサイズを変える', () => {
    const { out } = run([[OP.setGState, [[['Font', ['F', 12]]]]], BT, tm(1, 0, 0, 1, 72, 700), show(g('A', 500))]);
    expect(glyph(out, 0)[6]).toBe(12 * 64);
  });

  it('結合文字の字形は直前の字形の text に足す', () => {
    const { out, texts } = run([BT, font(10), tm(1, 0, 0, 1, 72, 700), show(g('e', 500), g('́', 0), g('x', 500))]);
    expect(texts).toEqual(['é', 'x']);
    expect(glyph(out, 0)[2]).toBe(320);
  });

  it('空白か Glyph にしない字形をはさんだ結合文字は、前の字形に足さず、それだけで 1 つの字形にする', () => {
    const afterSpace = run([BT, font(10), tm(1, 0, 0, 1, 72, 700), show(g('e', 500), g(' ', 250, true), g('\u0301', 300))]);
    expect(afterSpace.texts).toEqual(['e', '\u0301']);
    expect(glyph(afterSpace.out, 0)[2]).toBe(320);
    const afterEmpty = run([BT, font(10), tm(1, 0, 0, 1, 72, 700), show(g('e', 500), g('', 250), g('\u0301', 300))]);
    expect(afterEmpty.texts).toEqual(['e', '\u0301']);
  });

  it('結合文字で広げた字形の幅は 2^24 で頭打ちにする', () => {
    // 結合文字の前に TJ で 2^25 pt / 64 ぶん右へ進め、右端を遠くに置く。
    const { out, texts } = run([BT, font(10), tm(1, 0, 0, 1, -200000, 700), show(g('e', 500), -1e8, g('\u0301', 500))]);
    expect(texts).toEqual(['e\u0301']);
    expect(glyph(out, 0)[2]).toBe(2 ** 24);
  });

  it('showText の先頭の結合文字は、それだけで 1 つの字形にする', () => {
    const { texts } = run([BT, font(10), tm(1, 0, 0, 1, 72, 700), show(g('́', 300), g('a', 500))]);
    expect(texts).toEqual(['́', 'a']);
  });

  it('ToUnicode が複数の文字に対応させた合字は、分けずに 1 つの Glyph にする', () => {
    const { texts } = run([BT, font(10), tm(1, 0, 0, 1, 72, 700), show(g('fi', 556))]);
    expect(texts).toEqual(['fi']);
  });

  it('文字の対応がない字形は Glyph にせず skipped に数える', () => {
    const { out, texts } = run([BT, font(10), tm(1, 0, 0, 1, 72, 700), show(g('', 500), g('a', 500))]);
    expect(texts).toEqual(['a']);
    expect(out.pages[PAGE.SKIPPED]).toBe(1);
    // 対応のない字形の幅の分だけ、後ろの字形は右にずれる。
    expect(glyph(out, 0)[0]).toBe(77 * 64);
  });

  it('水平でない文字と、上下が反転した文字は Glyph にせず skipped に数える', () => {
    const rotated = run([BT, font(10), tm(0, 1, -1, 0, 100, 100), show(g('U', 500), g('p', 500))]);
    expect(rotated.texts).toEqual([]);
    expect(rotated.out.pages[PAGE.SKIPPED]).toBe(2);
    const mirrored = run([BT, font(10), tm(1, 0, 0, -1, 100, 100), show(g('a', 500))]);
    expect(mirrored.out.pages[PAGE.SKIPPED]).toBe(1);
  });

  it('縦書きのフォントの字形は skipped に数える', () => {
    const { out } = run([BT, font(10, 'V'), tm(1, 0, 0, 1, 72, 700), show(g('縦', 1000), g(' ', 500, true))]);
    expect(out.glyphs.length).toBe(0);
    expect(out.pages[PAGE.SKIPPED]).toBe(1);
  });

  it('値が有限でない字形と、形の違う字形は skipped に数える', () => {
    const { out } = run([
      BT,
      font(10),
      tm(1, 0, 0, 1, 72, 700),
      show(g('a', Number.NaN), { unicode: 1, width: 500 }, 'abc', g('b', 500)),
    ]);
    expect(out.glyphs.length).toBe(GLYPH_FIELDS);
    expect(out.pages[PAGE.SKIPPED]).toBe(3);
  });

  it('フォントが決まっていない showText の字形は skipped に数える', () => {
    const { out } = run([BT, tm(1, 0, 0, 1, 72, 700), show(g('a', 500))]);
    expect(out.pages[PAGE.SKIPPED]).toBe(1);
  });
});

describe('interpretPage（描画の状態）', () => {
  it('save の入れ子が 256 段までなら受け付け、257 段で例外にする', () => {
    const saves = (n: number): Op[] => Array.from({ length: n }, (): Op => [OP.save, []]);
    expect(() => run(saves(256))).not.toThrow();
    expect(() => run(saves(257))).toThrow('描画の状態の入れ子が上限を超えた');
  });

  it('Form XObject の入れ子の深さも save と一緒に数える', () => {
    const ops: Op[] = [...Array.from({ length: 256 }, (): Op => [OP.save, []]), [OP.paintFormXObjectBegin, [null, null]]];
    expect(() => run(ops)).toThrow('描画の状態の入れ子が上限を超えた');
  });

  it('釣り合わない restore は無視する', () => {
    expect(() => run([[OP.restore, []], [OP.paintFormXObjectEnd, []]])).not.toThrow();
  });
});

describe('interpretPage（線と面）', () => {
  const path = (op: number, ...data: number[]): Op => [OP.constructPath, [op, [new Float32Array(data)], null]];

  it('線幅 0.5 の水平線を Rule にする', () => {
    const { out } = run([[OP.setLineWidth, [0.5]], path(OP.stroke, DRAW.moveTo, 100, 200, DRAW.lineTo, 300, 200)]);
    // y = 792 − 200 = 592 pt を中心に太さ 0.5 pt。
    expect(Array.from(out.rules)).toEqual([6400, 37872, 12800, 32]);
  });

  it('setGState の LW の線幅を使い、restore で戻す', () => {
    const { out } = run([
      [OP.save, []],
      [OP.setGState, [[['LW', 2]]]],
      path(OP.stroke, DRAW.moveTo, 100, 200, DRAW.lineTo, 300, 200),
      [OP.restore, []],
      path(OP.stroke, DRAW.moveTo, 100, 100, DRAW.lineTo, 300, 100),
    ]);
    expect(out.rules[3]).toBe(128);
    expect(out.rules[RULE_FIELDS + 3]).toBe(64);
  });

  it('負か有限でない線幅は無視する', () => {
    const { out } = run([
      [OP.setLineWidth, [2]],
      [OP.setLineWidth, [-3]],
      [OP.setGState, [[['LW', Number.NaN]]]],
      path(OP.stroke, DRAW.moveTo, 100, 200, DRAW.lineTo, 300, 200),
    ]);
    expect(out.rules[3]).toBe(128);
  });

  it('Form XObject の行列で写し、Form XObject の後で CTM を戻す', () => {
    const { out } = run([
      [OP.paintFormXObjectBegin, [[2, 0, 0, 2, 0, 0], [0, 0, 100, 100]]],
      path(OP.stroke, DRAW.moveTo, 10, 10, DRAW.lineTo, 60, 10),
      [OP.paintFormXObjectEnd, []],
      path(OP.stroke, DRAW.moveTo, 10, 10, DRAW.lineTo, 60, 10),
    ]);
    // Form の中：x 20〜120 pt、y = 792 − 20 = 772 pt、太さ 2 pt。後：x 10〜60 pt、y 782 pt、太さ 1 pt。
    expect(Array.from(out.rules)).toEqual([1280, 771 * 64, 6400, 128, 640, 781.5 * 64, 3200, 64]);
  });

  it('白で塗るだけの面は PathBox にせず、白で塗って線も引く面は PathBox にする', () => {
    const square = [DRAW.moveTo, 100, 100, DRAW.lineTo, 200, 100, DRAW.lineTo, 200, 200, DRAW.lineTo, 100, 200, DRAW.closePath];
    const white = run([[OP.setFillRGBColor, ['#ffffff']], path(OP.fill, ...square)]);
    expect(white.boxes).toEqual([]);
    const transparent = run([[OP.setFillTransparent, []], path(OP.fill, ...square)]);
    expect(transparent.boxes).toEqual([]);
    const stroked = run([[OP.setFillRGBColor, ['#FFFFFF']], path(OP.fillStroke, ...square)]);
    expect(stroked.boxes).toEqual([{ x: 6400, y: 592 * 64, w: 6400, h: 6400 }]);
    const pattern = run([[OP.setFillRGBColor, ['#ffffff']], [OP.setFillColorN, ['TilingPattern']], path(OP.fill, ...square)]);
    expect(pattern.boxes.length).toBe(1);
  });

  it('save と restore で塗りの色を戻す', () => {
    const square = [DRAW.moveTo, 100, 100, DRAW.lineTo, 200, 100, DRAW.lineTo, 200, 200, DRAW.lineTo, 100, 200];
    const { boxes } = run([
      [OP.save, []],
      [OP.setFillRGBColor, ['#ffffff']],
      [OP.restore, []],
      path(OP.fill, ...square),
    ]);
    expect(boxes.length).toBe(1);
  });

  it('クリップだけのパス（endPath）からは何も作らない', () => {
    const { out, boxes } = run([path(OP.endPath, DRAW.moveTo, 100, 100, DRAW.lineTo, 200, 100)]);
    expect(out.rules.length).toBe(0);
    expect(boxes).toEqual([]);
  });

  it('引数の形が違う constructPath は無視する', () => {
    const { out, boxes } = run([
      [OP.constructPath, ['stroke', [new Float32Array([0, 1, 1, 1, 2, 2])], null]],
      [OP.constructPath, [OP.stroke, null, null]],
    ]);
    expect(out.rules.length).toBe(0);
    expect(boxes).toEqual([]);
  });
});

describe('interpretPage（画像）', () => {
  it('paintImageXObject の引数の画素数と、単位正方形を写した矩形を ImageRef にする', () => {
    const { out } = run([[OP.transform, [100, 0, 0, 50, 72, 600]], [OP.paintImageXObject, ['img_1', 640, 480]]]);
    // x 72〜172 pt、y は 792 − 650 = 142 pt から 50 pt。
    expect(Array.from(out.images)).toEqual([0, 4608, 142 * 64, 6400, 3200, 640, 480]);
  });

  it('90 度回した画像は、画素数の縦と横を入れ替える', () => {
    const { out } = run([[OP.transform, [0, 50, -100, 0, 172, 600]], [OP.paintImageXObject, ['img_1', 640, 480]]]);
    expect(Array.from(out.images)).toEqual([0, 4608, 142 * 64, 6400, 3200, 480, 640]);
  });

  it('インライン画像とマスクの画像も、引数の幅と高さを画素数にする', () => {
    const { out } = run([
      [OP.transform, [20, 0, 0, 20, 0, 0]],
      [OP.paintInlineImageXObject, [{ width: 2, height: 3 }]],
      [OP.paintImageMaskXObject, [{ data: 'mask_1', width: 4, height: 5 }]],
    ]);
    expect(Array.from(out.images)).toEqual([0, 0, 772 * 64, 1280, 1280, 2, 3, 1, 0, 772 * 64, 1280, 1280, 4, 5]);
  });

  it('画素数が正の整数でないか、Int32Array に入らない画像は ImageRef にしない', () => {
    const { out } = run([
      [OP.paintImageXObject, ['img_1', 0, 10]],
      [OP.paintImageXObject, ['img_2', 1.5, 10]],
      [OP.paintImageXObject, ['img_3', 2 ** 31, 10]],
      [OP.paintInlineImageXObject, [{ width: 2 }]],
    ]);
    expect(out.images.length).toBe(0);
  });

  it('paintImageXObjectRepeat は、前に見た同じ画像の画素数で、位置ごとに ImageRef にする', () => {
    const sizes = new Map<string, readonly [number, number]>();
    const { out } = run(
      [
        [OP.paintImageXObject, ['img_1', 8, 6]],
        [OP.paintImageXObjectRepeat, ['img_1', 10, 10, new Float32Array([0, 0, 20, 0])]],
      ],
      { imageSizes: sizes },
    );
    expect(out.images.length).toBe(3 * IMAGE_FIELDS);
    expect(Array.from(out.images.subarray(IMAGE_FIELDS))).toEqual([1, 0, 782 * 64, 640, 640, 8, 6, 2, 1280, 782 * 64, 640, 640, 8, 6]);
    expect(sizes.get('img_1')).toEqual([8, 6]);
  });

  it('paintImageXObjectRepeat の位置か倍率が有限でない画像は ImageRef にしない', () => {
    const { out } = run([
      [OP.paintImageXObject, ['img_1', 8, 6]],
      [OP.paintImageXObjectRepeat, ['img_1', 10, Number.NaN, [0, 0]]],
      [OP.paintImageXObjectRepeat, ['img_1', 10, 10, [Number.POSITIVE_INFINITY, 0, 20, 0]]],
    ]);
    // 最初の paintImageXObject と、2 つ目の Repeat の 2 番目の位置だけが残る。
    expect(Array.from(out.images.subarray(IMAGE_FIELDS))).toEqual([1, 1280, 782 * 64, 640, 640, 8, 6]);
  });

  it('paintImageXObjectRepeat の画像の画素数を引けなければ ImageRef にしない', () => {
    const { out } = run([[OP.paintImageXObjectRepeat, ['img_9', 10, 10, [0, 0]]]]);
    expect(out.images.length).toBe(0);
    const resolved = run([[OP.paintImageXObjectRepeat, ['img_9', 10, 10, [0, 0]]]], { imageSize: () => [3, 4] });
    expect(Array.from(resolved.out.images)).toEqual([0, 0, 782 * 64, 640, 640, 3, 4]);
  });
});

describe('interpretPage（クリップ）', () => {
  const path = (op: number, data: number[], minMax: number[] | null = null): Op => [
    OP.constructPath,
    [op, [new Float32Array(data)], minMax === null ? null : new Float32Array(minMax)],
  ];
  const square = (x0: number, y0: number, x1: number, y1: number): number[] => [
    DRAW.moveTo, x0, y0, DRAW.lineTo, x1, y0, DRAW.lineTo, x1, y1, DRAW.lineTo, x0, y1, DRAW.closePath,
  ];

  it('Form XObject の BBox の外に中心がある字形は Glyph にせず skipped に数え、Form の後では切らない', () => {
    // Attention Is All You Need の 13 ページ目の図：BBox の外の描かれない題の文字が、上の見出しを図の範囲に入れた。
    const { out, texts } = run([
      [OP.paintFormXObjectBegin, [[1, 0, 0, 1, 100, 100], [0, 0, 200, 100]]],
      BT,
      font(10),
      tm(1, 0, 0, 1, 10, 50),
      show(g('A', 500)),
      tm(1, 0, 0, 1, 10, 150),
      show(g('B', 500)),
      [OP.paintFormXObjectEnd, []],
      BT,
      font(10),
      tm(1, 0, 0, 1, 110, 250),
      show(g('C', 500)),
    ]);
    expect(texts).toEqual(['A', 'C']);
    expect(out.pages[PAGE.SKIPPED]).toBe(1);
  });

  it('clip の後の経路の外接矩形で PathBox と Rule を切り、restore で戻す', () => {
    const { out, boxes } = run([
      [OP.save, []],
      [OP.clip, []],
      path(OP.endPath, square(100, 100, 200, 200), [100, 100, 200, 200]),
      // 上半分がクリップの外に出る四角と、右がはみ出す線、クリップの外の線。
      path(OP.fill, square(120, 150, 180, 260)),
      path(OP.stroke, [DRAW.moveTo, 150, 120, DRAW.lineTo, 300, 120]),
      path(OP.stroke, [DRAW.moveTo, 300, 300, DRAW.lineTo, 400, 300]),
      [OP.restore, []],
      path(OP.fill, square(120, 150, 180, 260)),
    ]);
    // 切った四角：x 120〜180 pt、y は 792 − 200 = 592 pt から 792 − 150 = 642 pt まで。restore の後は切らない。
    expect(boxes).toEqual([
      { x: 120 * 64, y: 592 * 64, w: 60 * 64, h: 50 * 64 },
      { x: 120 * 64, y: 532 * 64, w: 60 * 64, h: 110 * 64 },
    ]);
    // 線は x 150〜200 pt に切り、クリップの外の線は作らない。
    expect(out.rules.length).toBe(RULE_FIELDS);
    expect([out.rules[0], out.rules[2]]).toEqual([150 * 64, 50 * 64]);
  });

  it('同じ経路で線を引いてクリップする（W S）とき、その線は切らず、後の線から切る', () => {
    // pdf.js は `10 w 100 100 m 200 100 l W S` を clip と stroke の constructPath にする。新しいクリップは描いた後に効く。
    const { out } = run([
      [OP.setLineWidth, [10]],
      [OP.clip, []],
      path(OP.stroke, [DRAW.moveTo, 100, 100, DRAW.lineTo, 200, 100], [100, 100, 200, 100]),
      path(OP.stroke, [DRAW.moveTo, 100, 100, DRAW.lineTo, 200, 100]),
    ]);
    // 1 本目：太さ 10 pt のまま。2 本目：高さ 0 のクリップの外接矩形で切られて、太さ 0 になる。
    expect(out.rules[3]).toBe(10 * 64);
    expect(out.rules.length === RULE_FIELDS || out.rules[RULE_FIELDS + 3] === 0).toBe(true);
  });

  it('形の違う経路の後には、clip を次の経路に持ち越さない', () => {
    const { out } = run([
      [OP.clip, []],
      [OP.constructPath, [OP.endPath, null, new Float32Array([0, 0, 1, 1])]],
      path(OP.stroke, [DRAW.moveTo, 100, 200, DRAW.lineTo, 300, 200]),
    ]);
    expect(Array.from(out.rules)).toEqual([6400, 591.5 * 64, 12800, 64]);
  });
});
