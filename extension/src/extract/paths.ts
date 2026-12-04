// getOperatorList の constructPath から Rule と PathBox を作る（設計書 5 章「受け渡しの型の作り方」の「Rule」「PathBox」、
// 5 章「座標の決まり」）。
// 経路は M ごとのサブパスに分け、Rule になるかをサブパスごとに判定する。
// 1 回の stroke や fill に表の罫線がまとめて入ることがあり、まとめたまま判定すると 1 つの PathBox になるため。

import { DRAW, OP } from './ops.ts';
import { apply, rectUnits, type Matrix, type UnitRect } from './round.ts';

/** 線を引く描き方。 */
const STROKE_OPS: ReadonlySet<number> = new Set([
  OP.stroke,
  OP.closeStroke,
  OP.fillStroke,
  OP.eoFillStroke,
  OP.closeFillStroke,
  OP.closeEOFillStroke,
]);

/** 塗る描き方。 */
const FILL_OPS: ReadonlySet<number> = new Set([
  OP.fill,
  OP.eoFill,
  OP.fillStroke,
  OP.eoFillStroke,
  OP.closeFillStroke,
  OP.closeEOFillStroke,
]);

/** 塗った矩形を Rule にする短い辺の長さの上限（pt。初期値）。 */
export const RULE_MAX_THICKNESS_PT = 1;
/** ページの面積に対して、この割合以上を覆う PathBox は背景とみなして除く（初期値）。 */
export const PAGE_COVER_RATIO = 0.8;
/** 水平か垂直かを判定するときに、同じ座標とみなす差（pt）。丸めた後の 1/64 pt の半分。 */
const AXIS_EPSILON_PT = 0.5 / 64;

/** 1 つのサブパス。 */
interface Subpath {
  /** 点の列（制御点を含む。写す前の座標）。 */
  points: [number, number][];
  /** 曲線を含むか。 */
  curve: boolean;
  /** Z で閉じたか。 */
  closed: boolean;
}

/** constructPath を描いた時点の描画の状態。 */
export interface PathState {
  /** CTM に viewport の transform を掛けた行列 T。 */
  t: Matrix;
  /** 線幅（写す前の値）。 */
  lineWidth: number;
  /** 塗りの色が白でも透明でもないか。 */
  fillVisible: boolean;
}

/** ページの幅と高さ（pt、viewport の scale 1）。 */
export interface PageSize {
  width: number;
  height: number;
}

/** 1 つの constructPath から作った Rule と、まとめる前の PathBox。 */
export interface PathResult {
  rules: UnitRect[];
  boxes: UnitRect[];
}

function finite(...v: number[]): boolean {
  return v.every((x) => Number.isFinite(x));
}

/**
 * pdf.js の経路のデータ（DrawOPS の番号と座標を並べた列）を、M ごとのサブパスに分ける。
 * 値が有限でないか、列が途中で切れたサブパスは捨てる。
 * Z の後に M なしで L が続いたら、閉じたサブパスの始点から新しいサブパスを始める（PDF の h の決まり）。
 */
export function splitSubpaths(data: ArrayLike<number>): Subpath[] {
  const out: Subpath[] = [];
  let cur: Subpath | null = null;
  let start: [number, number] | null = null;
  let broken = false;
  const flush = (): void => {
    if (cur !== null && !broken && cur.points.length >= 2) out.push(cur);
    cur = null;
    broken = false;
  };
  const read = (i: number, n: number): number[] | null => {
    if (i + n > data.length) return null;
    const v: number[] = [];
    for (let k = 0; k < n; k += 1) {
      const x: unknown = data[i + k];
      // 数でない値（配列に入った null や文字列）を 0 とみなさない。
      if (typeof x !== 'number') return null;
      v.push(x);
    }
    return finite(...v) ? v : null;
  };
  let i = 0;
  while (i < data.length) {
    const op = data[i];
    i += 1;
    switch (op) {
      case DRAW.moveTo: {
        flush();
        const v = read(i, 2);
        i += 2;
        if (v === null) {
          start = null;
          broken = true;
          cur = { points: [], curve: false, closed: false };
          break;
        }
        start = [v[0] ?? 0, v[1] ?? 0];
        cur = { points: [start], curve: false, closed: false };
        break;
      }
      case DRAW.lineTo:
      case DRAW.curveTo:
      case DRAW.quadraticCurveTo: {
        const n = op === DRAW.lineTo ? 2 : op === DRAW.curveTo ? 6 : 4;
        const v = read(i, n);
        i += n;
        if (cur === null) {
          // M のない L は、直前に閉じたサブパスの始点から始める。始点がなければ捨てる。
          cur = { points: start === null ? [] : [start], curve: false, closed: false };
          if (start === null) broken = true;
        }
        if (v === null) {
          broken = true;
          break;
        }
        for (let k = 0; k < n; k += 2) cur.points.push([v[k] ?? 0, v[k + 1] ?? 0]);
        if (op !== DRAW.lineTo) cur.curve = true;
        break;
      }
      case DRAW.closePath: {
        if (cur !== null) cur.closed = true;
        flush();
        break;
      }
      default:
        // 知らない命令が来たら、それ以降の座標の区切りが分からないので読むのをやめる。
        broken = true;
        flush();
        return out;
    }
  }
  flush();
  return out;
}

/** 写した後の線分が水平か垂直なら、その向き。 */
function axisOf(p: readonly [number, number], q: readonly [number, number]): 'h' | 'v' | null {
  const dx = Math.abs(q[0] - p[0]);
  const dy = Math.abs(q[1] - p[1]);
  if (dy <= AXIS_EPSILON_PT && dx > AXIS_EPSILON_PT) return 'h';
  if (dx <= AXIS_EPSILON_PT && dy > AXIS_EPSILON_PT) return 'v';
  return null;
}

/** 太さが 1（1/64 pt）より小さい Rule を、太さ 1 にする（設計書 5 章「座標の決まり」）。 */
function thicken(r: UnitRect, axis: 'h' | 'v'): UnitRect {
  if (axis === 'h' && r.h < 1) return { ...r, h: 1 };
  if (axis === 'v' && r.w < 1) return { ...r, w: 1 };
  return r;
}

/** 線分のサブパスを Rule にする。写した後に水平でも垂直でもなければ null。 */
function strokeRule(sub: Subpath, st: PathState): UnitRect | null {
  const [p0, p1] = sub.points;
  if (p0 === undefined || p1 === undefined) return null;
  const q0 = apply(st.t, p0[0], p0[1]);
  const q1 = apply(st.t, p1[0], p1[1]);
  const axis = axisOf(q0, q1);
  if (axis === null) return null;
  // 太さは w × |det T| ÷ ‖T u‖（u は写す前の線分の向きの単位ベクトル）。‖T u‖ = 写した後の長さ ÷ 写す前の長さ。
  const det = Math.abs(st.t[0] * st.t[3] - st.t[1] * st.t[2]);
  const before = Math.hypot(p1[0] - p0[0], p1[1] - p0[1]);
  const after = Math.hypot(q1[0] - q0[0], q1[1] - q0[1]);
  const t = (st.lineWidth * det * before) / after;
  if (!Number.isFinite(t)) return null;
  const half = t / 2;
  const r =
    axis === 'h'
      ? rectUnits(q0[0], (q0[1] + q1[1]) / 2 - half, q1[0], (q0[1] + q1[1]) / 2 + half)
      : rectUnits((q0[0] + q1[0]) / 2 - half, q0[1], (q0[0] + q1[0]) / 2 + half, q1[1]);
  return r === null ? null : thicken(r, axis);
}

/** 写した後に軸に平行な 4 頂点の細長い矩形になる塗りのサブパスを Rule にする。ならなければ null。 */
function fillRule(sub: Subpath, st: PathState): UnitRect | null {
  if (sub.curve) return null;
  const pts = sub.points.map((p) => apply(st.t, p[0], p[1]));
  // 始点に戻る 4 本目の L は、あってもなくてもよい（PDF の塗りは閉じていない経路を暗黙に閉じるため）。
  const first = pts[0];
  const last = pts[pts.length - 1];
  if (
    pts.length === 5 &&
    first !== undefined &&
    last !== undefined &&
    Math.abs(first[0] - last[0]) <= AXIS_EPSILON_PT &&
    Math.abs(first[1] - last[1]) <= AXIS_EPSILON_PT
  ) {
    pts.pop();
  }
  if (pts.length !== 4) return null;
  let prev: 'h' | 'v' | null = null;
  for (let k = 0; k < 4; k += 1) {
    const a = pts[k];
    const b = pts[(k + 1) % 4];
    if (a === undefined || b === undefined) return null;
    const axis = axisOf(a, b);
    if (axis === null || axis === prev) return null;
    prev = axis;
  }
  const xs = pts.map((p) => p[0]);
  const ys = pts.map((p) => p[1]);
  const w = Math.max(...xs) - Math.min(...xs);
  const h = Math.max(...ys) - Math.min(...ys);
  if (Math.min(w, h) > RULE_MAX_THICKNESS_PT) return null;
  const r = rectUnits(Math.min(...xs), Math.min(...ys), Math.max(...xs), Math.max(...ys));
  if (r === null) return null;
  return thicken(r, w >= h ? 'h' : 'v');
}

/** サブパスの写した後の外接矩形（pt）。 */
function bounds(sub: Subpath, t: Matrix): [number, number, number, number] {
  let x0 = Infinity;
  let y0 = Infinity;
  let x1 = -Infinity;
  let y1 = -Infinity;
  for (const p of sub.points) {
    const [x, y] = apply(t, p[0], p[1]);
    x0 = Math.min(x0, x);
    y0 = Math.min(y0, y);
    x1 = Math.max(x1, x);
    y1 = Math.max(y1, y);
  }
  return [x0, y0, x1, y1];
}

/**
 * 1 つの constructPath から Rule と、まとめる前の PathBox を作る。
 * 描き方が線を引くものでも塗るものでもない（endPath。クリップのパス）なら、何も作らない。
 * 曲線の外接矩形は、制御点を含めた点の外接矩形にする（曲線そのものの外接矩形を含む、少し大きい矩形）。
 */
export function classifyPath(op: number, data: ArrayLike<number>, st: PathState, page: PageSize): PathResult {
  const result: PathResult = { rules: [], boxes: [] };
  const strokes = STROKE_OPS.has(op);
  const fills = FILL_OPS.has(op);
  if (!strokes && !fills) return result;
  const pageArea = page.width * page.height;
  for (const sub of splitSubpaths(data)) {
    if (strokes && !sub.curve && sub.points.length === 2) {
      const rule = strokeRule(sub, st);
      if (rule !== null) {
        result.rules.push(rule);
        continue;
      }
    }
    // 白か透明で塗るだけの面は、見えないので Rule にも PathBox にもしない。
    if (!strokes && !st.fillVisible) continue;
    if (fills) {
      const rule = fillRule(sub, st);
      if (rule !== null) {
        result.rules.push(rule);
        continue;
      }
    }
    const [x0, y0, x1, y1] = bounds(sub, st.t);
    // ページや段の背景の矩形は、まとめたときにページ全体を 1 つの PathBox にしてしまうので除く。
    const cw = Math.max(0, Math.min(x1, page.width) - Math.max(x0, 0));
    const ch = Math.max(0, Math.min(y1, page.height) - Math.max(y0, 0));
    if (pageArea > 0 && cw * ch >= PAGE_COVER_RATIO * pageArea) continue;
    const box = rectUnits(x0, y0, x1, y1);
    if (box !== null) result.boxes.push(box);
  }
  return result;
}
