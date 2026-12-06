// 図と、画像にする表と数式を描く画素数を決める（設計書 7 章「描く画素数」、6 章「上限」、ADR-0005）。
// 描く幅と高さは viewer が求めて renderRegion で送る。Worker も同じ範囲に収め直す。

import { MAX_RENDER_PX } from '../shared/limits.ts';
import { CSS_PX_PER_UNIT } from '../shared/paper-sizes.ts';

/** 1/64 pt を CSS px に直す係数（PDF を 125% で見たときの大きさ。設計書 9 章「字と図の大きさ」、ADR-0023）。 */
const PX_PER_UNIT = CSS_PX_PER_UNIT;
/** devicePixelRatio の頭打ち。 */
const MAX_DEVICE_PIXEL_RATIO = 2;
/**
 * 描く倍率の下限（ADR-0025）。devicePixelRatio が 1 の画面でも 2 倍で描き、ブラウザーに縮めて表示させる。
 * 等倍で描くと、グラフの 4〜5 pt の目盛りと凡例の文字の細い字画が pdf.js の描画で消えるため。
 */
const MIN_RENDER_SCALE = 2;

/** 図の範囲の幅（1/64 pt）を CSS px に直す。 */
export function unitsToCssPx(units: number): number {
  return units * PX_PER_UNIT;
}

/** 図の表示の幅：範囲の幅（CSS px）と本文の列の幅の小さいほう。 */
export function figureDisplayWidth(rectWidthUnits: number, columnWidthPx: number): number {
  return Math.min(unitsToCssPx(rectWidthUnits), columnWidthPx);
}

export interface RenderSizeInput {
  /** 表示の幅（CSS px）。 */
  displayWidth: number;
  /** 範囲の幅と高さ（1/64 pt）。縦横の比だけを使う。 */
  rectWidth: number;
  rectHeight: number;
  devicePixelRatio: number;
  /** 元の画素数で頭打ちにする図のときの、元の画素数。 */
  pixelCap: { width: number; height: number } | null;
}

/**
 * 描く幅と高さ（px）。描けない値（幅か高さが 0 以下、有限でない）なら null。
 * 縦横の比を保ったまま、元の画素数と 4096 px に収め、1 px 以上にする。
 */
export function renderSize(input: RenderSizeInput): { width: number; height: number } | null {
  const { displayWidth, rectWidth, rectHeight, pixelCap } = input;
  if (!isPositive(rectWidth) || !isPositive(rectHeight) || !isPositive(displayWidth)) return null;
  // 拡大の設定などで 0 以下や有限でない値が来たら 1 とみなす。
  const dpr =
    Number.isFinite(input.devicePixelRatio) && input.devicePixelRatio > 0
      ? Math.min(input.devicePixelRatio, MAX_DEVICE_PIXEL_RATIO)
      : 1;
  let width = displayWidth * Math.max(dpr, MIN_RENDER_SCALE);
  let height = (width * rectHeight) / rectWidth;
  const limits: [number, number][] = [[MAX_RENDER_PX, MAX_RENDER_PX]];
  // 元の画素数が正の有限の値でなければ、頭打ちにしない。
  if (pixelCap !== null && isPositive(pixelCap.width) && isPositive(pixelCap.height)) {
    limits.push([pixelCap.width, pixelCap.height]);
  }
  for (const [maxW, maxH] of limits) {
    const shrink = Math.min(1, maxW / width, maxH / height);
    width *= shrink;
    height *= shrink;
  }
  return {
    width: clampPx(Math.round(width)),
    height: clampPx(Math.round(height)),
  };
}

function isPositive(v: number): boolean {
  return Number.isFinite(v) && v > 0;
}

function clampPx(v: number): number {
  return Math.min(MAX_RENDER_PX, Math.max(1, v));
}
