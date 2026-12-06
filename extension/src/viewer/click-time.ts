// アイコンを押した時刻（service worker が viewer の URL に足す clicked）を読む（設計書 7 章「ワンクリック変換」の 9、ADR-0020）。
// URL の値は外から来るので、整数で、viewer の読み込みより前で、古すぎない値だけを使い、それ以外は使わない。

/** 押してから viewer の読み込みまでとして受け付ける最大の時間。これより古い値（再読み込みなど）は使わない。 */
export const MAX_CLICK_AGE_MS = 60_000;

/**
 * clicked の値を、viewer の performance.timeOrigin から見た押した時点の差（ms、0 以上）にする。使えなければ null。
 * @param value URL の clicked の値（Date.now() の ms）。
 * @param timeOrigin viewer の performance.timeOrigin（Date.now() と同じ時計の ms）。
 */
export function clickToViewerMs(value: string | null, timeOrigin: number): number | null {
  if (value === null || !/^\d{1,16}$/.test(value)) return null;
  const clicked = Number(value);
  const ms = timeOrigin - clicked;
  // 時計の分解能の差で、押した時刻が読み込みの開始よりわずかに後に見えることがあるので、1 ms までは 0 として受け付ける。
  if (!Number.isFinite(ms) || ms < -1 || ms > MAX_CLICK_AGE_MS) return null;
  return Math.max(0, ms);
}
