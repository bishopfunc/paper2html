// 本文、キャプション、HTML の表の字の大きさと、図の表示の倍率を決める（設計書 9 章「字と図の大きさ」、ADR-0013）。
// viewer が ConvertOutput の fontSizes から決め、reader にも同じ値を渡して reader が確かめるので、shared に置く。

import type { FontSizesOutput } from './convert.ts';

/** Chrome で PDF を見るときの倍率（利用者の決定、ADR-0013、値は ADR-0023）。 */
export const PDF_ZOOM = 1.25;
/** 1 pt を CSS px に直す係数。CSS の 1 in = 96 px = 72 pt に倍率を掛ける。 */
export const CSS_PX_PER_PT = (PDF_ZOOM * 96) / 72;
/** 1/64 pt を CSS px に直す係数。 */
export const CSS_PX_PER_UNIT = CSS_PX_PER_PT / 64;

/** 本文の字の大きさ（CSS px）の範囲。PDF から来る値なので、読めない大きさにならないよう収める。 */
export const MIN_BODY_PX = 12;
export const MAX_BODY_PX = 24;
/** キャプションと HTML の表の字の、本文の字に対する比の範囲。 */
export const MIN_RATIO = 0.6;
export const MAX_RATIO = 1.25;
/** 本文のフォントサイズが分からないときの本文の字の大きさ（tokens.css の --font-size-body と同じ 16 px）。 */
export const DEFAULT_BODY_PX = 16;
/** キャプションか HTML の表がないときの比（ar5iv にならった 15 px と 14 px を 16 px で割った値）。 */
export const DEFAULT_CAPTION_RATIO = 0.9375;
export const DEFAULT_TABLE_RATIO = 0.875;

/** 本文のフォントサイズが分からないときの字の大きさ（これまでの 16 px と、15 px と 14 px の比）。 */
export const DEFAULT_PAPER_SIZES: PaperSizes = Object.freeze({
  body: DEFAULT_BODY_PX,
  caption: DEFAULT_CAPTION_RATIO,
  table: DEFAULT_TABLE_RATIO,
});

/** 決めた字の大きさ。reader にも渡す（設計書 6 章「viewer と reader」の ReaderDocument の sizes）。 */
export interface PaperSizes {
  /** 本文の字の大きさ（CSS px）。 */
  body: number;
  /** キャプションの字の、本文の字に対する比。 */
  caption: number;
  /** HTML の表の字の、本文の字に対する比。 */
  table: number;
}

function isPositiveFinite(v: unknown): v is number {
  return typeof v === 'number' && Number.isFinite(v) && v > 0;
}

function clamp(v: number, min: number, max: number): number {
  return Math.min(max, Math.max(min, v));
}

function ratio(size: number | null, body: number, fallback: number): number {
  if (!isPositiveFinite(size) || !isPositiveFinite(body)) return fallback;
  return clamp(size / body, MIN_RATIO, MAX_RATIO);
}

/** コアの fontSizes から字の大きさを決める。 */
export function paperSizes(fs: FontSizesOutput): PaperSizes {
  return {
    body: isPositiveFinite(fs.body) ? clamp(fs.body * CSS_PX_PER_UNIT, MIN_BODY_PX, MAX_BODY_PX) : DEFAULT_PAPER_SIZES.body,
    caption: ratio(fs.caption, fs.body, DEFAULT_PAPER_SIZES.caption),
    table: ratio(fs.table, fs.body, DEFAULT_PAPER_SIZES.table),
  };
}

function inRange(v: unknown, min: number, max: number): v is number {
  return typeof v === 'number' && Number.isFinite(v) && v >= min && v <= max;
}

/** reader が受け取った sizes を確かめる。形か範囲が違えば null。 */
export function parsePaperSizes(v: unknown): PaperSizes | null {
  if (typeof v !== 'object' || v === null || Array.isArray(v)) return null;
  const o = v as Record<string, unknown>;
  const keys = Object.keys(o);
  if (keys.length !== 3 || !['body', 'caption', 'table'].every((k) => Object.hasOwn(o, k))) return null;
  const { body, caption, table } = o;
  if (!inRange(body, MIN_BODY_PX, MAX_BODY_PX)) return null;
  if (!inRange(caption, MIN_RATIO, MAX_RATIO) || !inRange(table, MIN_RATIO, MAX_RATIO)) return null;
  return { body, caption, table };
}
