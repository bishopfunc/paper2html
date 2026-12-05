// @vitest-environment jsdom
// 本文、キャプション、HTML の表の字の大きさの決め方と、reader での検査（設計書 9 章「字と図の大きさ」、6 章「viewer と reader」、ADR-0013）。

import { describe, expect, it } from 'vitest';
import { applyPaperSizes } from '../src/shared/dom/paper-sizes.ts';
import { CSS_PX_PER_PT, paperSizes, parsePaperSizes } from '../src/shared/paper-sizes.ts';

const PT = 64;

describe('paperSizes', () => {
  it('1 pt を PDF を 125% で見たときの 1.25 × 96/72 px に直す', () => {
    expect(CSS_PX_PER_PT).toBeCloseTo(5 / 3, 10);
  });

  it('本文の字は本文のフォントサイズの 125%、キャプションと表の字は本文に対する比にする', () => {
    // 10 pt の本文と 9 pt のキャプション、8 pt の表
    const s = paperSizes({ body: 10 * PT, caption: 9 * PT, table: 8 * PT });
    expect(s.body).toBeCloseTo(50 / 3, 10);
    expect(s.caption).toBeCloseTo(0.9, 10);
    expect(s.table).toBeCloseTo(0.8, 10);
  });

  it('9 pt の本文は 15 px にする', () => {
    expect(paperSizes({ body: 9 * PT, caption: null, table: null }).body).toBeCloseTo(15, 10);
  });

  it('本文の字は 12 px 以上 24 px 以下に収める', () => {
    expect(paperSizes({ body: 4 * PT, caption: null, table: null }).body).toBe(12);
    expect(paperSizes({ body: 40 * PT, caption: null, table: null }).body).toBe(24);
  });

  it('キャプションと表の比は 0.6 以上 1.25 以下に収める', () => {
    const s = paperSizes({ body: 10 * PT, caption: 2 * PT, table: 30 * PT });
    expect(s.caption).toBe(0.6);
    expect(s.table).toBe(1.25);
  });

  it('キャプションか表がなければ、これまでの比（0.9375 と 0.875）にする', () => {
    const s = paperSizes({ body: 10 * PT, caption: null, table: null });
    expect(s.caption).toBe(0.9375);
    expect(s.table).toBe(0.875);
  });

  it('本文のフォントサイズが 0 以下か有限でなければ、本文は 16 px、比はこれまでの値にする', () => {
    for (const body of [0, -640, Number.NaN, Number.POSITIVE_INFINITY]) {
      expect(paperSizes({ body, caption: 576, table: 576 })).toEqual({ body: 16, caption: 0.9375, table: 0.875 });
    }
  });
});

describe('parsePaperSizes', () => {
  const ok = { body: 16.6, caption: 0.9, table: 0.8 };

  it('範囲の中の 3 つの数だけを持つ値を受け取る', () => {
    expect(parsePaperSizes(ok)).toEqual(ok);
    expect(parsePaperSizes({ body: 12, caption: 0.6, table: 1.25 })).toEqual({ body: 12, caption: 0.6, table: 1.25 });
  });

  it('範囲の外の値、数でない値、足りないキーと余分なキーを受け取らない', () => {
    for (const v of [
      { ...ok, body: 11.9 },
      { ...ok, body: 24.1 },
      { ...ok, caption: 0.59 },
      { ...ok, table: 1.26 },
      { ...ok, body: Number.NaN },
      { ...ok, body: '16' },
      { body: 16, caption: 0.9 },
      { ...ok, extra: 1 },
      null,
      [16, 0.9, 0.8],
      'x',
    ]) {
      expect(parsePaperSizes(v)).toBeNull();
    }
  });

  it('__proto__ のような継承したキーを値とみなさない', () => {
    const v = Object.create({ body: 16, caption: 0.9, table: 0.8 }) as unknown;
    expect(parsePaperSizes(v)).toBeNull();
  });
});

describe('applyPaperSizes', () => {
  it('本文の字の大きさと比を、要素の CSS 変数にする', () => {
    const el = document.createElement('div');
    applyPaperSizes(el, { body: 15, caption: 0.9, table: 0.8 });
    expect(el.style.getPropertyValue('--paper-font-size')).toBe('15px');
    expect(el.style.getPropertyValue('--paper-caption-ratio')).toBe('0.9');
    expect(el.style.getPropertyValue('--paper-table-ratio')).toBe('0.8');
  });
});
