// renderRegions：同じページの図の範囲をまとめて OffscreenCanvas に描き、範囲ごとに切り分けて WebP にする
// （設計書 7 章「描き方」、ADR-0005、ADR-0024）。
// 自前の Worker の中で pdf.js が OffscreenCanvas に描けることは、15 章 U11 で確かめた。
// pdf.js の page.render は、範囲が小さくてもページの描画の命令をすべて実行し直すので、同じページの範囲を 1 回ずつ描くと、
// 命令の読み込みと実行がその数だけ繰り返される（StrokeStyles で 167 回、2026-12-07 の実測。ADR-0024）。

import { MAX_RENDER_PX, WORKER_RENDER_TIMEOUT_MS } from '../shared/limits.ts';
import type { RectUnits, RegionSpec } from '../shared/messages.ts';
import { ANNOTATION_MODE_DISABLE } from './ops.ts';

/**
 * WebP の品質（ADR-0005、ADR-0024）。Chromium は品質 1 で可逆の WebP を作る（Chromium 159 で、復号した画素が描いた画素と一致した。2026-12-07）。
 * 線と文字の図では、可逆の符号化は品質 0.85 の非可逆より約 2 倍速く、ファイルは 2〜3 倍になる（StrokeStyles の図、2026-12-07 の実測）。
 */
export const WEBP_QUALITY = 1;
/** 可逆では大きくなりすぎた画像を符号化し直す、非可逆の WebP の品質（ADR-0005 の初期値）。 */
export const LOSSY_WEBP_QUALITY = 0.85;
/**
 * 可逆の WebP がこの 1 画素あたりのバイト数かバイト数を超えたら、非可逆で符号化し直す（ADR-0024）。
 * 写真のような画像は、可逆では 1 画素あたり 2〜3 バイトになり、reader に渡す画像の上限（1 枚 8 MB）を超えうるため。
 * 線と文字の図は、可逆でも 1 画素あたり 0.3〜0.5 バイトだった（StrokeStyles、2026-12-07）。
 */
export const LOSSLESS_MAX_BYTES_PER_PIXEL = 1;
export const LOSSLESS_MAX_BYTES = 2 * 1024 * 1024;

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

/**
 * 倍率がこの比の中に収まる範囲は、同じ倍率で 1 回に描いてから切り分ける（ADR-0024）。
 * viewer は描く幅と高さを整数の px で送るので、同じ表示の倍率の範囲でも、求めた倍率は丸めの分だけ違う
 * （高さ 7 px の数式では、1 px の丸めで約 14% 違いうるが、数式の枠の幅と高さの両方から小さいほうを取るので、ふつうは 2% に収まる）。
 */
export const SAME_SCALE_RATIO = 1.02;

/** 1 回の page.render で描くまとまりの中の、1 つの範囲の切り出し方。 */
export interface RenderMember {
  /** renderRegions に渡した regions の中の位置。 */
  index: number;
  /** まとまりのキャンバスの中の、切り出す左上（px、整数）。 */
  sx: number;
  sy: number;
  /** 切り出す幅と高さ（px、整数）。範囲ごとの画像の大きさになる。 */
  width: number;
  height: number;
}

/** 1 回の page.render で描くまとまり。members が 1 つなら、そのキャンバスをそのまま画像にする。 */
export interface RenderPlan {
  geometry: RenderGeometry;
  members: RenderMember[];
}

/** 2 つの矩形を合わせた矩形。 */
function union(a: RectUnits, b: RectUnits): RectUnits {
  const x = Math.min(a.x, b.x);
  const y = Math.min(a.y, b.y);
  return { x, y, w: Math.max(a.x + a.w, b.x + b.w) - x, h: Math.max(a.y + a.h, b.y + b.h) - y };
}

/**
 * 範囲を、1 回の page.render で描くまとまりに分ける（ADR-0024）。描けない範囲（renderGeometry が null）は、どのまとまりにも入れない。
 * 倍率が SAME_SCALE_RATIO の中に収まる範囲を、上から順に、合わせた矩形を描くキャンバスが MAX_RENDER_PX に収まるまでまとめる。
 * まとまりは、合わせた矩形を、まとまりの中で最も大きい倍率で描く。範囲ごとの画像の大きさは、その倍率で範囲を描いた大きさにし、
 * viewer が頼んだ大きさとは最大で SAME_SCALE_RATIO の分だけ違う（viewer は画像を枠の幅に合わせて表示するので、見た目は変わらない）。
 * 切り出す位置は整数の px に丸め、縮めたり広げたりはしない。
 * 1 つずつ描いたときとの違いは、範囲の左上が 0.5 px 以内でずれることだけにするためである。
 */
export function planRender(regions: readonly RegionSpec[]): RenderPlan[] {
  const items: { index: number; rect: RectUnits; g: RenderGeometry }[] = [];
  regions.forEach((r, index) => {
    const g = renderGeometry(r.rect, r.width, r.height);
    if (g !== null) items.push({ index, rect: r.rect, g });
  });
  // 上から順に見る。同じ高さなら左から。
  items.sort((a, b) => a.rect.y - b.rect.y || a.rect.x - b.rect.x || a.index - b.index);
  const groups: { rect: RectUnits; scale: number; minScale: number; items: typeof items }[] = [];
  for (const item of items) {
    const group = groups.find((c) => {
      const scale = Math.max(c.scale, item.g.scale);
      const minScale = Math.min(c.minScale, item.g.scale);
      if (scale > minScale * SAME_SCALE_RATIO) return false;
      const u = union(c.rect, item.rect);
      // 切り出す位置の丸めの分だけ、キャンバスを 1 px 大きくする。
      return Math.ceil((u.w / 64) * scale) + 1 <= MAX_RENDER_PX && Math.ceil((u.h / 64) * scale) + 1 <= MAX_RENDER_PX;
    });
    if (group === undefined) {
      groups.push({ rect: item.rect, scale: item.g.scale, minScale: item.g.scale, items: [item] });
    } else {
      group.rect = union(group.rect, item.rect);
      group.scale = Math.max(group.scale, item.g.scale);
      group.minScale = Math.min(group.minScale, item.g.scale);
      group.items.push(item);
    }
  }
  return groups.map((group): RenderPlan => {
    const only = group.items.length === 1 ? group.items[0] : undefined;
    if (only !== undefined) {
      return {
        geometry: only.g,
        members: [{ index: only.index, sx: 0, sy: 0, width: only.g.canvasWidth, height: only.g.canvasHeight }],
      };
    }
    const scale = group.scale;
    const u = group.rect;
    const geometry: RenderGeometry = {
      scale,
      canvasWidth: Math.min(MAX_RENDER_PX, Math.ceil((u.w / 64) * scale) + 1),
      canvasHeight: Math.min(MAX_RENDER_PX, Math.ceil((u.h / 64) * scale) + 1),
      transform: [1, 0, 0, 1, (-scale * u.x) / 64, (-scale * u.y) / 64],
    };
    const members = group.items.map((item): RenderMember => {
      const sx = Math.round(((item.rect.x - u.x) / 64) * scale);
      const sy = Math.round(((item.rect.y - u.y) / 64) * scale);
      return {
        index: item.index,
        sx,
        sy,
        width: Math.max(1, Math.min(geometry.canvasWidth - sx, Math.round((item.rect.w / 64) * scale))),
        height: Math.max(1, Math.min(geometry.canvasHeight - sy, Math.round((item.rect.h / 64) * scale))),
      };
    });
    members.sort((a, b) => a.index - b.index);
    return { geometry, members };
  });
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
 * キャンバスに描く。Worker の中では viewer より短い制限時間で renderTask.cancel() を呼ぶ（設計書 6 章「viewer と抽出 Worker」）。
 */
async function draw<V>(page: RenderPage<V>, canvas: OffscreenCanvas, g: RenderGeometry, timers: Timers): Promise<void> {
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
}

/**
 * キャンバスを画像の Blob にする。返す Blob の type は image/webp か image/png に限る。
 * Chromium は WebP を作れないと PNG を返すので、それを使う（ADR-0005）。
 * まず可逆の WebP にし、大きくなりすぎたら非可逆の WebP にし直す（ADR-0024）。
 */
async function encode(canvas: OffscreenCanvas): Promise<Blob> {
  let blob = await canvas.convertToBlob({ type: 'image/webp', quality: WEBP_QUALITY });
  if (blob.size > LOSSLESS_MAX_BYTES || blob.size > canvas.width * canvas.height * LOSSLESS_MAX_BYTES_PER_PIXEL) {
    blob = await canvas.convertToBlob({ type: 'image/webp', quality: LOSSY_WEBP_QUALITY });
  }
  if (blob.type !== 'image/webp' && blob.type !== 'image/png') throw new Error('画像の形式が想定外');
  return blob;
}

function release(canvas: OffscreenCanvas | null): void {
  if (canvas === null) return;
  canvas.width = 0;
  canvas.height = 0;
}

/** まとまりのキャンバスから、1 つの範囲を切り出して画像にする。 */
async function cropAndEncode(
  source: OffscreenCanvas,
  member: RenderMember,
  createCanvas: (w: number, h: number) => OffscreenCanvas,
): Promise<Blob> {
  const canvas = createCanvas(member.width, member.height);
  try {
    const ctx = canvas.getContext('2d');
    if (ctx === null) throw new Error('2d の context を作れない');
    // 同じ倍率の画素を写すだけなので、補間しない。
    ctx.imageSmoothingEnabled = false;
    ctx.drawImage(source, member.sx, member.sy, member.width, member.height, 0, 0, member.width, member.height);
    return await encode(canvas);
  } finally {
    release(canvas);
  }
}

/**
 * 同じページの範囲をまとめて描き、範囲ごとの画像の Blob を regions と同じ順に返す。描けなかった範囲は null にする（ADR-0024）。
 * まとまり（planRender）ごとに page.render を 1 回呼び、まとまりの間では page.cleanup() を呼ばない。
 * pdf.js は、cleanup() を呼ぶまで、同じページの描画の命令を読み直さずに使い回すためである。
 * 描き終えたら（失敗したときも）page.cleanup() を呼び、ページの資源を Worker に残さない（設計書 5 章「ページの後始末」）。
 */
export async function renderRegions<V>(
  page: RenderPage<V>,
  regions: readonly RegionSpec[],
  createCanvas: (w: number, h: number) => OffscreenCanvas = (w, h) => new OffscreenCanvas(w, h),
  timers: Timers = realTimers,
): Promise<(Blob | null)[]> {
  const blobs: (Blob | null)[] = regions.map(() => null);
  try {
    for (const plan of planRender(regions)) {
      let canvas: OffscreenCanvas | null = null;
      try {
        canvas = createCanvas(plan.geometry.canvasWidth, plan.geometry.canvasHeight);
        await draw(page, canvas, plan.geometry, timers);
        const source = canvas;
        const only = plan.members.length === 1 ? plan.members[0] : undefined;
        const results = await Promise.allSettled(
          only !== undefined ? [encode(source)] : plan.members.map((m) => cropAndEncode(source, m, createCanvas)),
        );
        results.forEach((result, i) => {
          const member = plan.members[i];
          if (member !== undefined && result.status === 'fulfilled') blobs[member.index] = result.value;
        });
      } catch {
        // このまとまりの範囲は null のままにし、ほかのまとまりは描く。
      } finally {
        release(canvas);
      }
    }
    return blobs;
  } finally {
    page.cleanup();
  }
}
