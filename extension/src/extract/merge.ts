// 1 ページの PathBox のうち、重なるか隣り合うもの（閉区間の矩形として共通部分を持つもの）を 1 つにまとめる
// （設計書 5 章「受け渡しの型の作り方」の「PathBox」）。
//
// 1 ページに 100 万個まで受け付けるので、すべての組を比べる O(N²) の方法は使わない。
// x の小さい順に矩形を走査し、y の区間を座標圧縮した線分木に「x の範囲がまだ終わっていない矩形」を置いて、
// 新しい矩形と y の区間が交わるものを Union-Find でつなぐ。
// 線分木の各節には、すでにつないだ矩形のうち x の右端が最も大きいもの（代表）を覚えておく。
// 代表の x の範囲が終わっていれば、同じときにつないだほかの矩形の範囲も終わっているので、まとめて忘れてよい。
// そのため、どの矩形も節ごとに 1 回しか調べ直さず、全体で O(N log² N) で終わる。

import { MAX_COORD_ABS } from '../shared/limits.ts';
import type { UnitRect } from './round.ts';

class UnionFind {
  private readonly parent: Int32Array;
  constructor(n: number) {
    this.parent = new Int32Array(n);
    for (let i = 0; i < n; i += 1) this.parent[i] = i;
  }
  find(i: number): number {
    let r = i;
    while (this.parent[r] !== r) r = this.parent[r] ?? r;
    // 経路を縮める。
    let c = i;
    while (this.parent[c] !== r) {
      const next = this.parent[c] ?? r;
      this.parent[c] = r;
      c = next;
    }
    return r;
  }
  union(a: number, b: number): void {
    const ra = this.find(a);
    const rb = this.find(b);
    if (ra === rb) return;
    // 小さい番号を根にし、結果の並びを入力の順に保つ。
    if (ra < rb) this.parent[rb] = ra;
    else this.parent[ra] = rb;
  }
}

/** 線分木の 1 つの節。 */
interface SegNode {
  /** この節の区間をすべて覆う矩形（区間の分解でこの節に置いたもの）。 */
  list: number[];
  /** list の中で、すでにつないだ位置（これより前は代表とつながっている）。 */
  done: number;
  /** list のうちつないだ矩形の代表（x の右端が最大のもの）。なければ -1。 */
  rep: number;
  /** 子孫の節に、まだこの節からつないでいない矩形があるか。 */
  pending: boolean;
  /** 子孫の節の矩形のうちつないだものの代表。なければ -1。 */
  subRep: number;
}

/**
 * 重なるか隣り合う矩形を、つながりごとに 1 つの外接矩形にまとめる。
 * 結果は、つながりの中で最も前にある矩形の順に並べる。
 * まとめた後の外接矩形どうしが重なることはある（つながりは元の矩形どうしの重なりで決める）。
 */
export function mergeBoxes(boxes: readonly UnitRect[]): UnitRect[] {
  const n = boxes.length;
  if (n === 0) return [];
  const x0 = new Float64Array(n);
  const x1 = new Float64Array(n);
  const ys: number[] = [];
  boxes.forEach((b, i) => {
    x0[i] = b.x;
    x1[i] = b.x + b.w;
    ys.push(b.y, b.y + b.h);
  });
  ys.sort((a, b) => a - b);
  const coords: number[] = [];
  for (const y of ys) if (coords.length === 0 || coords[coords.length - 1] !== y) coords.push(y);
  const index = new Map<number, number>();
  coords.forEach((y, i) => index.set(y, i));
  const m = coords.length;

  // 節は使うときに作る（座標の数の 4 倍の節を先に作ると、100 万個の矩形でメモリーを使いすぎるため）。
  const nodes = new Map<number, SegNode>();

  const uf = new UnionFind(n);
  let sweep = 0;
  const alive = (id: number): boolean => id >= 0 && (x1[id] ?? -Infinity) >= sweep;
  const later = (a: number, b: number): number => {
    if (!alive(a)) return alive(b) ? b : -1;
    if (!alive(b)) return a;
    return (x1[a] ?? 0) >= (x1[b] ?? 0) ? a : b;
  };
  const node = (k: number): SegNode => {
    let v = nodes.get(k);
    if (v === undefined) {
      v = { list: [], done: 0, rep: -1, pending: false, subRep: -1 };
      nodes.set(k, v);
    }
    return v;
  };

  /** 節 k に置いた矩形のうち、生きているものを r とつなぎ、代表を返す。 */
  const visitList = (k: number, r: number): number => {
    const v = node(k);
    if (!alive(v.rep)) v.rep = -1;
    if (v.rep >= 0) uf.union(r, v.rep);
    for (let i = v.done; i < v.list.length; i += 1) {
      const id = v.list[i] ?? -1;
      if (!alive(id)) continue;
      uf.union(r, id);
      v.rep = later(v.rep, id);
    }
    v.done = v.list.length;
    return v.rep;
  };

  /** 節 k の子孫に置いた矩形のうち、生きているものを r とつなぎ、代表を返す。 */
  const visitSub = (k: number, l: number, h: number, r: number): number => {
    const v = node(k);
    if (!alive(v.subRep)) v.subRep = -1;
    if (v.subRep >= 0) uf.union(r, v.subRep);
    if (v.pending && l < h) {
      const mid = (l + h) >> 1;
      for (const [c, cl, ch] of [
        [2 * k, l, mid],
        [2 * k + 1, mid + 1, h],
      ] as const) {
        const a = visitList(c, r);
        const b = visitSub(c, cl, ch, r);
        v.subRep = later(v.subRep, later(a, b));
      }
    }
    v.pending = false;
    return v.subRep;
  };

  /** [lo, hi] と交わる、生きている矩形を r とつなぐ。 */
  const query = (k: number, l: number, h: number, lo: number, hi: number, r: number): void => {
    visitList(k, r);
    if (lo <= l && h <= hi) {
      visitSub(k, l, h, r);
      return;
    }
    const mid = (l + h) >> 1;
    if (lo <= mid) query(2 * k, l, mid, lo, hi, r);
    if (hi > mid) query(2 * k + 1, mid + 1, h, lo, hi, r);
  };

  /** [lo, hi] を覆う節に r を置き、祖先に印を付ける。path は根からの節の列。 */
  const insert = (k: number, l: number, h: number, lo: number, hi: number, r: number, path: number[]): void => {
    if (lo <= l && h <= hi) {
      node(k).list.push(r);
      // 祖先の印を、すでに印のある節まで付ける（印のある節の祖先には、必ず印がある）。
      for (let i = path.length - 1; i >= 0; i -= 1) {
        const a = node(path[i] ?? 1);
        if (a.pending) break;
        a.pending = true;
      }
      return;
    }
    path.push(k);
    const mid = (l + h) >> 1;
    if (lo <= mid) insert(2 * k, l, mid, lo, hi, r, path);
    if (hi > mid) insert(2 * k + 1, mid + 1, h, lo, hi, r, path);
    path.pop();
  };

  const order = Array.from({ length: n }, (_, i) => i).sort((a, b) => (x0[a] ?? 0) - (x0[b] ?? 0) || a - b);
  for (const id of order) {
    const b = boxes[id];
    if (b === undefined) continue;
    sweep = x0[id] ?? 0;
    const lo = index.get(b.y) ?? 0;
    const hi = index.get(b.y + b.h) ?? 0;
    query(1, 0, m - 1, lo, hi, id);
    insert(1, 0, m - 1, lo, hi, id, []);
  }

  const bounds = new Map<number, { x0: number; y0: number; x1: number; y1: number }>();
  boxes.forEach((b, i) => {
    const root = uf.find(i);
    const cur = bounds.get(root);
    if (cur === undefined) {
      bounds.set(root, { x0: b.x, y0: b.y, x1: b.x + b.w, y1: b.y + b.h });
    } else {
      cur.x0 = Math.min(cur.x0, b.x);
      cur.y0 = Math.min(cur.y0, b.y);
      cur.x1 = Math.max(cur.x1, b.x + b.w);
      cur.y1 = Math.max(cur.y1, b.y + b.h);
    }
  });
  // Map は最初に入れた順（つながりの中で最も前の矩形の順）に並ぶ。
  // 幅と高さは 2^24 を上限にする（round.ts の rectUnits と同じ理由）。
  return [...bounds.values()].map((r) => ({
    x: r.x0,
    y: r.y0,
    w: Math.min(MAX_COORD_ABS, r.x1 - r.x0),
    h: Math.min(MAX_COORD_ABS, r.y1 - r.y0),
  }));
}
