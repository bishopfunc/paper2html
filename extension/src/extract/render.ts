// renderRegion：ページの図の範囲だけを OffscreenCanvas に描き、WebP にする（設計書 7 章「描き方」、ADR-0005）。
// 自前の Worker の中で pdf.js が OffscreenCanvas に描けることは、15 章 U11 で確かめた。

import { MAX_RENDER_PX, WORKER_RENDER_TIMEOUT_MS } from '../shared/limits.ts';
import type { RectUnits } from '../shared/messages.ts';
import { ANNOTATION_MODE_DISABLE } from './ops.ts';

/** WebP の品質（ADR-0005。初期値で、画質とファイルサイズを見て決める）。 */
export const WEBP_QUALITY = 0.85;

/** 描くときの倍率と、キャンバスの大きさと、平行移動の行列。 */
export interface RenderGeometry {
  scale: number;
  canvasWidth: number;
  canvasHeight: number;
  /** page.render の transform に渡す行列（範囲の左上を原点に移す）。 */
  transform: [number, number, number, number, number, number];
}

function clampPx(v: number): number {
  return Math.min(MAX_RENDER_PX, Math.max(1, Math.round(v)));
}

/**
 * 範囲（1/64 pt）と、viewer が求めた描く幅と高さ（px）から、描き方を決める。範囲の幅か高さが 0 なら null。
 * 倍率は、幅と高さのそれぞれから求めた倍率の小さいほうにする。幅だけから求めると、丸めの誤差で高さが 4096 px を超えうるため。
 * キャンバスの大きさは、viewer が上限を守って送ったかによらず、1 以上 4096 以下に収める。
 */
export function renderGeometry(rect: RectUnits, width: number, height: number): RenderGeometry | null {
  const wPt = rect.w / 64;
  const hPt = rect.h / 64;
  if (!(wPt > 0) || !(hPt > 0) || !(width > 0) || !(height > 0)) return null;
  if (!Number.isFinite(width) || !Number.isFinite(height)) return null;
  const scale = Math.min(width / wPt, height / hPt);
  const tx = (-scale * rect.x) / 64;
  const ty = (-scale * rect.y) / 64;
  if (!Number.isFinite(scale) || scale <= 0 || !Number.isFinite(tx) || !Number.isFinite(ty)) return null;
  return {
    scale,
    canvasWidth: clampPx(wPt * scale),
    canvasHeight: clampPx(hPt * scale),
    transform: [1, 0, 0, 1, tx, ty],
  };
}

/** 描くのに使う pdf.js のページの形。V は pdf.js の PageViewport。 */
export interface RenderPage<V> {
  getViewport(params: { scale: number }): V;
  render(params: {
    canvas: OffscreenCanvas;
    viewport: V;
    transform: number[];
    annotationMode: number;
  }): { promise: Promise<void>; cancel(): void };
  cleanup(): unknown;
}

/** 時計の差し替え（テストで実時間を待たないため）。 */
export interface Timers {
  setTimeout: (fn: () => void, ms: number) => unknown;
  clearTimeout: (handle: unknown) => void;
}

const realTimers: Timers = {
  setTimeout: (fn, ms) => globalThis.setTimeout(fn, ms),
  clearTimeout: (h) => {
    globalThis.clearTimeout(h as ReturnType<typeof globalThis.setTimeout>);
  },
};

/**
 * ページの範囲を描いて画像の Blob にする。描けなければ例外を投げる。
 * Worker の中では viewer より短い制限時間で renderTask.cancel() を呼ぶ（設計書 6 章「viewer と抽出 Worker」）。
 * 返す Blob の type は image/webp か image/png に限る。Chromium は WebP を作れないと PNG を返すので、それを使う（ADR-0005）。
 */
export async function renderRegion<V>(
  page: RenderPage<V>,
  rect: RectUnits,
  width: number,
  height: number,
  createCanvas: (w: number, h: number) => OffscreenCanvas = (w, h) => new OffscreenCanvas(w, h),
  timers: Timers = realTimers,
): Promise<Blob> {
  let canvas: OffscreenCanvas | null = null;
  try {
    const g = renderGeometry(rect, width, height);
    if (g === null) throw new Error('描く範囲が空');
    canvas = createCanvas(g.canvasWidth, g.canvasHeight);
    const task = page.render({
      canvas,
      viewport: page.getViewport({ scale: g.scale }),
      transform: g.transform,
      annotationMode: ANNOTATION_MODE_DISABLE,
    });
    const timer = timers.setTimeout(() => {
      task.cancel();
    }, WORKER_RENDER_TIMEOUT_MS);
    try {
      await task.promise;
    } finally {
      timers.clearTimeout(timer);
    }
    const blob = await canvas.convertToBlob({ type: 'image/webp', quality: WEBP_QUALITY });
    if (blob.type !== 'image/webp' && blob.type !== 'image/png') throw new Error('画像の形式が想定外');
    return blob;
  } finally {
    // 描き終えたページの資源を Worker に残さない（設計書 5 章「ページの後始末」）。描かずに失敗したときも解放する。
    page.cleanup();
    if (canvas !== null) {
      canvas.width = 0;
      canvas.height = 0;
    }
  }
}
