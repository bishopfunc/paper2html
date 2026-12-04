// constructPath から Rule と PathBox を作る規則と、PathBox のまとめ方（設計書 5 章「受け渡しの型の作り方」の「Rule」「PathBox」、
// 5 章「座標の決まり」）。期待値は、letter のページ（viewport は y を反転して 792 だけ下げる）で手で計算した値。

import { describe, expect, it } from 'vitest';
import { mergeBoxes } from '../src/extract/merge.ts';
import { DRAW, OP } from '../src/extract/ops.ts';
import { classifyPath, splitSubpaths, type PathState } from '../src/extract/paths.ts';
import type { UnitRect } from '../src/extract/round.ts';

const PAGE = { width: 612, height: 792 };
const ST: PathState = { t: [1, 0, 0, -1, 0, 792], lineWidth: 1, fillVisible: true };
const { moveTo: M, lineTo: L, curveTo: C, closePath: Z } = DRAW;

describe('splitSubpaths', () => {
  it('M ごとにサブパスに分け、曲線の制御点も点に入れる', () => {
    const subs = splitSubpaths([M, 0, 0, L, 10, 0, M, 5, 5, C, 6, 6, 7, 7, 8, 8, Z]);
    expect(subs.map((s) => [s.points, s.curve, s.closed])).toEqual([
      [[[0, 0], [10, 0]], false, false],
      [[[5, 5], [6, 6], [7, 7], [8, 8]], true, true],
    ]);
  });

  it('Z の後に M なしで続く L は、閉じたサブパスの始点から始める', () => {
    const subs = splitSubpaths([M, 1, 1, L, 2, 1, Z, L, 1, 5]);
    expect(subs[1]?.points).toEqual([[1, 1], [1, 5]]);
  });

  it('値が有限でないサブパスと、点が 1 つだけのサブパスは捨てる', () => {
    expect(splitSubpaths([M, 0, 0, L, Number.NaN, 0, M, 3, 3, M, 1, 1, L, 2, 2])).toEqual([
      { points: [[1, 1], [2, 2]], curve: false, closed: false },
    ]);
  });

  it('数でない座標を含むサブパスは捨てる', () => {
    expect(splitSubpaths([M, 0, 0, L, null as unknown as number, 0])).toEqual([]);
  });

  it('途中で切れた列と知らない命令の後は読まない', () => {
    expect(splitSubpaths([M, 0, 0, L, 1])).toEqual([]);
    expect(splitSubpaths([M, 0, 0, L, 1, 1, 9, M, 5, 5, L, 6, 6])).toEqual([]);
  });
});

describe('classifyPath（Rule）', () => {
  it('1 回の stroke に入れた 2 本の水平線を、別々の Rule にする', () => {
    const r = classifyPath(OP.stroke, [M, 100, 200, L, 300, 200, M, 100, 220, L, 300, 220], { ...ST, lineWidth: 0.5 }, PAGE);
    expect(r.rules).toEqual([
      { x: 6400, y: 37872, w: 12800, h: 32 },
      { x: 6400, y: 36592, w: 12800, h: 32 },
    ]);
    expect(r.boxes).toEqual([]);
  });

  it('線幅 0 の線は、太さ 1（1/64 pt）の Rule にする', () => {
    const r = classifyPath(OP.stroke, [M, 320, 100, L, 320, 180], { ...ST, lineWidth: 0 }, PAGE);
    expect(r.rules).toEqual([{ x: 20480, y: 39168, w: 1, h: 5120 }]);
  });

  it('太さは、写した後の線と直交する向きの太さにする', () => {
    // 縦に 3 倍する行列では、水平線の太さも 3 倍になる。
    const scaled = classifyPath(OP.stroke, [M, 0, 100, L, 100, 100], { ...ST, t: [2, 0, 0, -3, 0, 792] }, PAGE);
    expect(scaled.rules).toEqual([{ x: 0, y: (492 - 1.5) * 64, w: 200 * 64, h: 192 }]);
    // 90 度回す行列（/Rotate 90 のページ）では、水平線が垂直の Rule になる。
    const rotated = classifyPath(OP.stroke, [M, 100, 700, L, 200, 700], { ...ST, t: [0, 1, 1, 0, 0, 0] }, PAGE);
    expect(rotated.rules).toEqual([{ x: 699.5 * 64, y: 6400, w: 64, h: 6400 }]);
  });

  it('M L Z（closeStroke）の 1 本の線分も Rule にする', () => {
    const r = classifyPath(OP.closeStroke, [M, 100, 200, L, 300, 200, Z], ST, PAGE);
    expect(r.rules.length).toBe(1);
  });

  it('写した後に斜めになる線は PathBox にする', () => {
    const r = classifyPath(OP.stroke, [M, 400, 300, L, 450, 350], ST, PAGE);
    expect(r.rules).toEqual([]);
    expect(r.boxes).toEqual([{ x: 25600, y: 28288, w: 3200, h: 3200 }]);
  });

  it('塗った細長い矩形（短い辺が 1 pt 以下）を、閉じる L と Z の有無によらず Rule にする', () => {
    const open4 = [M, 100, 300, L, 300, 300, L, 300, 300.5, L, 100, 300.5];
    const closed5 = [...open4, L, 100, 300, Z];
    for (const data of [open4, closed5, [...open4, Z]]) {
      expect(classifyPath(OP.fill, data, ST, PAGE).rules).toEqual([{ x: 6400, y: 31456, w: 12800, h: 32 }]);
    }
  });

  it('短い辺が 1 pt を超える塗った矩形と、軸に平行でない 4 頂点の面は PathBox にする', () => {
    const thick = classifyPath(OP.fill, [M, 100, 300, L, 300, 300, L, 300, 302, L, 100, 302], ST, PAGE);
    expect(thick.rules).toEqual([]);
    expect(thick.boxes.length).toBe(1);
    const diamond = classifyPath(OP.fill, [M, 0, 1, L, 1, 0, L, 2, 1, L, 1, 2], ST, PAGE);
    expect(diamond.rules).toEqual([]);
  });

  it('線を引かない塗りだけの描き方では、線分を Rule にしない', () => {
    const r = classifyPath(OP.fill, [M, 100, 200, L, 300, 200], ST, PAGE);
    expect(r.rules).toEqual([]);
  });
});

describe('classifyPath（PathBox）', () => {
  it('曲線の面は、制御点を含めた外接矩形の PathBox にする', () => {
    const r = classifyPath(OP.fill, [M, 100, 500, C, 150, 600, 200, 600, 250, 500, Z], ST, PAGE);
    expect(r.boxes).toEqual([{ x: 6400, y: 12288, w: 9600, h: 6400 }]);
  });

  it('ページの面積の 80% 以上を覆う面は PathBox にしない', () => {
    const page = classifyPath(OP.fill, [M, 0, 0, L, 612, 0, L, 612, 792, L, 0, 792], ST, PAGE);
    expect(page.boxes).toEqual([]);
    // 幅 612 × 高さ 630 は 79.5% なので残す。
    const smaller = classifyPath(OP.fill, [M, 0, 0, L, 612, 0, L, 612, 630, L, 0, 630], ST, PAGE);
    expect(smaller.boxes.length).toBe(1);
  });

  it('ページの外にはみ出た部分は、覆う面積に数えない', () => {
    const r = classifyPath(OP.fill, [M, -1000, 0, L, 300, 0, L, 300, 792, L, -1000, 792], ST, PAGE);
    expect(r.boxes.length).toBe(1);
  });

  it('白か透明で塗るだけの細長い矩形は Rule にも PathBox にもせず、線も引くなら Rule にする', () => {
    const thin = [M, 100, 300, L, 300, 300, L, 300, 300.5, L, 100, 300.5];
    const white = classifyPath(OP.fill, thin, { ...ST, fillVisible: false }, PAGE);
    expect(white).toEqual({ rules: [], boxes: [] });
    const stroked = classifyPath(OP.fillStroke, thin, { ...ST, fillVisible: false }, PAGE);
    expect(stroked.rules.length).toBe(1);
  });

  it('白で塗るだけの面は PathBox にしない', () => {
    const r = classifyPath(OP.fill, [M, 50, 50, L, 150, 50, L, 150, 150, L, 50, 150], { ...ST, fillVisible: false }, PAGE);
    expect(r.boxes).toEqual([]);
  });
});

/** すべての組を比べてまとめる（テストの基準）。 */
function bruteForce(boxes: readonly UnitRect[]): UnitRect[] {
  const n = boxes.length;
  const parent = Array.from({ length: n }, (_, i) => i);
  const find = (i: number): number => (parent[i] === i ? i : (parent[i] = find(parent[i] ?? i)));
  for (let i = 0; i < n; i += 1) {
    for (let j = i + 1; j < n; j += 1) {
      const a = boxes[i];
      const b = boxes[j];
      if (a === undefined || b === undefined) continue;
      if (a.x <= b.x + b.w && b.x <= a.x + a.w && a.y <= b.y + b.h && b.y <= a.y + a.h) {
        const ra = find(i);
        const rb = find(j);
        if (ra !== rb) parent[Math.max(ra, rb)] = Math.min(ra, rb);
      }
    }
  }
  const groups = new Map<number, { x0: number; y0: number; x1: number; y1: number }>();
  boxes.forEach((b, i) => {
    const r = find(i);
    const g = groups.get(r);
    if (g === undefined) groups.set(r, { x0: b.x, y0: b.y, x1: b.x + b.w, y1: b.y + b.h });
    else {
      g.x0 = Math.min(g.x0, b.x);
      g.y0 = Math.min(g.y0, b.y);
      g.x1 = Math.max(g.x1, b.x + b.w);
      g.y1 = Math.max(g.y1, b.y + b.h);
    }
  });
  return [...groups.values()].map((g) => ({ x: g.x0, y: g.y0, w: g.x1 - g.x0, h: g.y1 - g.y0 }));
}

/** 再現できる乱数（xorshift32）。 */
function random(seed: number): () => number {
  let s = seed;
  return () => {
    s ^= s << 13;
    s ^= s >>> 17;
    s ^= s << 5;
    return (s >>> 0) / 2 ** 32;
  };
}

describe('mergeBoxes', () => {
  it('重なる矩形と、辺が接する矩形を 1 つにまとめ、離れた矩形は分ける', () => {
    expect(
      mergeBoxes([
        { x: 0, y: 0, w: 10, h: 10 },
        { x: 10, y: 0, w: 10, h: 10 },
        { x: 21, y: 0, w: 5, h: 5 },
        { x: 5, y: 5, w: 1, h: 30 },
      ]),
    ).toEqual([
      { x: 0, y: 0, w: 20, h: 35 },
      { x: 21, y: 0, w: 5, h: 5 },
    ]);
  });

  it('つながりの中で最も前にある矩形の順に並べる', () => {
    expect(
      mergeBoxes([
        { x: 100, y: 0, w: 1, h: 1 },
        { x: 0, y: 0, w: 1, h: 1 },
        { x: 101, y: 1, w: 1, h: 1 },
      ]),
    ).toEqual([
      { x: 100, y: 0, w: 2, h: 2 },
      { x: 0, y: 0, w: 1, h: 1 },
    ]);
  });

  it('幅が 0 の矩形（線）どうしも、交われば 1 つにまとめる', () => {
    expect(
      mergeBoxes([
        { x: 5, y: 0, w: 0, h: 10 },
        { x: 0, y: 5, w: 10, h: 0 },
      ]),
    ).toEqual([{ x: 0, y: 0, w: 10, h: 10 }]);
  });

  it('乱数で作った矩形の列で、すべての組を比べた結果と一致する', () => {
    for (let seed = 1; seed <= 40; seed += 1) {
      const rnd = random(seed);
      const n = 1 + Math.floor(rnd() * 300);
      const span = 50 + Math.floor(rnd() * 2000);
      const boxes = Array.from({ length: n }, () => ({
        x: Math.floor(rnd() * span),
        y: Math.floor(rnd() * span),
        w: Math.floor(rnd() * 60),
        h: Math.floor(rnd() * 60),
      }));
      expect(mergeBoxes(boxes)).toEqual(bruteForce(boxes));
    }
  });

  it('どの 2 つも重なる 10 万個の矩形を、すべての組を比べずにまとめる（O(N²) なら 50 億回の比較になる）', () => {
    // 少しずつずらした矩形の階段。どの 2 つも重なるが、どれもほかを含まない。
    const n = 100_000;
    const boxes = Array.from({ length: n }, (_, i) => ({ x: i, y: n - i, w: n, h: n }));
    const start = performance.now();
    expect(mergeBoxes(boxes)).toEqual([{ x: 0, y: 1, w: 2 * n - 1, h: 2 * n - 1 }]);
    expect(performance.now() - start).toBeLessThan(5000);
  });
});
