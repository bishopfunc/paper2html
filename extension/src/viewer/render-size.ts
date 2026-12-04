// 図と、画像にする表と数式を描く画素数を決める（設計書 7 章「描く画素数」、6 章「上限」、ADR-0005）。
// 描く幅と高さは viewer が求めて renderRegion で送る。Worker も同じ範囲に収め直す。

import { MAX_RENDER_PX } from '../shared/limits.ts';

/** 1/64 pt を CSS px に直す係数（1 pt = 96/72 CSS px）。 */
const PX_PER_UNIT = 96 / 72 / 64;
/** devicePixelRatio の頭打ち。 */
const MAX_DEVICE_PIXEL_RATIO = 2;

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
  if (!(rectWidth > 0) || !(rectHeight > 0) || !(displayWidth > 0) || !Number.isFinite(displayWidth)) {
    return null;
  }
  // 拡大の設定などで 0 以下や有限でない値が来たら 1 とみなす。
  const dpr =
    Number.isFinite(input.devicePixelRatio) && input.devicePixelRatio > 0
      ? Math.min(input.devicePixelRatio, MAX_DEVICE_PIXEL_RATIO)
      : 1;
  let width = displayWidth * dpr;
  let height = (width * rectHeight) / rectWidth;
  const limits: [number, number][] = [[MAX_RENDER_PX, MAX_RENDER_PX]];
  if (pixelCap !== null && pixelCap.width > 0 && pixelCap.height > 0) {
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

function clampPx(v: number): number {
  return Math.min(MAX_RENDER_PX, Math.max(1, v));
}
