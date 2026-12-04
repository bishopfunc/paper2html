// pdf.js の浮動小数点の座標を、コアの整数の座標（1/64 pt）に丸める（設計書 5 章「座標の決まり」、ADR-0002）。

import { MAX_COORD_ABS } from '../shared/limits.ts';

/**
 * pt の値を 1/64 pt の整数に丸め、±2^24 に収める。有限でない値（NaN、無限大）なら null。
 * 呼び出し側は null を含む字形、線、path、画像を捨てて数える。
 */
export function toUnits(pt: number): number | null {
  if (!Number.isFinite(pt)) return null;
  const v = Math.round(pt * 64);
  // Math.round(-0.4) は -0 なので、0 にそろえる。
  if (v === 0) return 0;
  return Math.min(MAX_COORD_ABS, Math.max(-MAX_COORD_ABS, v));
}

/** 2 次元のアフィン変換の行列（pdf.js と同じ [a, b, c, d, e, f] の並び）。 */
export type Matrix = readonly [number, number, number, number, number, number];

/** m1 × m2（m2 で写してから m1 で写す行列）。pdf.js の Util.transform と同じ順。 */
export function multiply(m1: Matrix, m2: Matrix): Matrix {
  return [
    m1[0] * m2[0] + m1[2] * m2[1],
    m1[1] * m2[0] + m1[3] * m2[1],
    m1[0] * m2[2] + m1[2] * m2[3],
    m1[1] * m2[2] + m1[3] * m2[3],
    m1[0] * m2[4] + m1[2] * m2[5] + m1[4],
    m1[1] * m2[4] + m1[3] * m2[5] + m1[5],
  ];
}

/** 点 (x, y) を m で写す。 */
export function apply(m: Matrix, x: number, y: number): readonly [number, number] {
  return [m[0] * x + m[2] * y + m[4], m[1] * x + m[3] * y + m[5]];
}

/** 1/64 pt の整数の矩形（左上の角と、0 以上の幅と高さ）。 */
export interface UnitRect {
  x: number;
  y: number;
  w: number;
  h: number;
}

/**
 * pt の外接矩形（左上 (x0, y0) と右下 (x1, y1)）を 1/64 pt の整数の矩形にする。有限でない値があれば null。
 * 幅と高さは 2^24 を上限にする（コアは幅と高さも ±2^24 の範囲にあることを確かめるので、
 * 左端が -2^24、右端が 2^24 の矩形の幅 2^25 を渡すと、文書全体が変換できなくなるため）。
 */
export function rectUnits(x0: number, y0: number, x1: number, y1: number): UnitRect | null {
  const left = toUnits(Math.min(x0, x1));
  const top = toUnits(Math.min(y0, y1));
  const right = toUnits(Math.max(x0, x1));
  const bottom = toUnits(Math.max(y0, y1));
  if (left === null || top === null || right === null || bottom === null) return null;
  return {
    x: left,
    y: top,
    w: Math.min(MAX_COORD_ABS, right - left),
    h: Math.min(MAX_COORD_ABS, bottom - top),
  };
}

function isFiniteNumber(v: unknown): v is number {
  return typeof v === 'number' && Number.isFinite(v);
}

/** 数の列（配列か Float32Array などの型付き配列）を Matrix にする。6 つの有限の数でなければ null。 */
export function asMatrix(v: unknown): Matrix | null {
  if (!Array.isArray(v) && !(ArrayBuffer.isView(v) && !(v instanceof DataView))) return null;
  const list = v as ArrayLike<unknown>;
  if (list.length !== 6) return null;
  const [a, b, c, d, e, f] = [list[0], list[1], list[2], list[3], list[4], list[5]];
  if (
    !isFiniteNumber(a) ||
    !isFiniteNumber(b) ||
    !isFiniteNumber(c) ||
    !isFiniteNumber(d) ||
    !isFiniteNumber(e) ||
    !isFiniteNumber(f)
  ) {
    return null;
  }
  return [a, b, c, d, e, f];
}
