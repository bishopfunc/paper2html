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

function isFiniteNumber(v: unknown): v is number {
  return typeof v === 'number' && Number.isFinite(v);
}

/** 数の列を Matrix にする。6 つの有限の数でなければ null。 */
export function asMatrix(v: readonly unknown[]): Matrix | null {
  if (v.length !== 6) return null;
  const [a, b, c, d, e, f] = v;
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
