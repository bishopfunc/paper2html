// 図を描く画素数（設計書 7 章「描く画素数」、6 章「上限」）。

import { describe, expect, it } from 'vitest';
import { figureDisplayWidth, renderSize, snapDisplaySize, unitsToCssPx } from '../src/viewer/render-size.ts';

const base = { devicePixelRatio: 1, pixelCap: null };

describe('figureDisplayWidth', () => {
  it('範囲の幅を PDF を 125% で見たときの 1 pt = 1.25 × 96/72 px で直し、本文の列の幅より広ければ列の幅にする', () => {
    // 72 pt = 96 px の 125% で 120 px（設計書 9 章「字と図の大きさ」、ADR-0023）
    expect(unitsToCssPx(72 * 64)).toBe(120);
    expect(figureDisplayWidth(72 * 64, 600)).toBe(120);
    expect(figureDisplayWidth(720 * 64, 600)).toBe(600);
  });
});

describe('snapDisplaySize', () => {
  it('図の表示の幅を CSS px の整数に切り捨て、高さは範囲の縦横の比から求めて四捨五入する', () => {
    // 端数のある枠に入れると、2 倍で描いた画像をちょうど 2 分の 1 に縮められずにぼやける（DPO の図 3、2026-12-07）。
    expect(snapDisplaySize(646.9, 40_000, 15_000)).toEqual({ width: 646, height: 242 });
    expect(snapDisplaySize(500, 19_200, 9_600)).toEqual({ width: 500, height: 250 });
  });

  it('幅と高さを 1 px 以上にする', () => {
    expect(snapDisplaySize(0.4, 10, 10)).toEqual({ width: 1, height: 1 });
    expect(snapDisplaySize(100, 100_000, 1)).toEqual({ width: 100, height: 1 });
  });

  it('表示の幅か範囲の幅か高さが 0 以下か有限でなければ null を返す', () => {
    for (const bad of [0, -1, Number.NaN, Number.POSITIVE_INFINITY]) {
      expect(snapDisplaySize(bad, 10, 10)).toBeNull();
      expect(snapDisplaySize(100, bad, 10)).toBeNull();
      expect(snapDisplaySize(100, 10, bad)).toBeNull();
    }
  });
});

describe('renderSize', () => {
  it('表示の高さを渡したら、描く高さは表示の高さに倍率を掛けた値にする', () => {
    // 図は snapDisplaySize でそろえた整数の幅と高さのちょうど 2 倍で描く（設計書 7 章「描く画素数」）。
    expect(
      renderSize({ ...base, displayWidth: 646, displayHeight: 242, rectWidth: 40_000, rectHeight: 15_000 }),
    ).toEqual({ width: 1292, height: 484 });
  });

  it('表示の高さが 0 以下か有限でないか null なら、範囲の縦横の比から求める', () => {
    for (const displayHeight of [0, Number.NaN, null]) {
      expect(renderSize({ ...base, displayWidth: 300, displayHeight, rectWidth: 200, rectHeight: 100 })).toEqual({
        width: 600,
        height: 300,
      });
    }
  });

  it('表示の幅に devicePixelRatio と 2 の大きいほうを掛け、高さは範囲の縦横の比から求める', () => {
    // ADR-0027：devicePixelRatio が 2 より小さい画面でも 2 倍で描く。
    expect(renderSize({ ...base, displayWidth: 300, rectWidth: 200, rectHeight: 100, devicePixelRatio: 1.5 })).toEqual({
      width: 600,
      height: 300,
    });
    expect(renderSize({ ...base, displayWidth: 300, rectWidth: 200, rectHeight: 100, devicePixelRatio: 1 })).toEqual({
      width: 600,
      height: 300,
    });
  });

  it('devicePixelRatio は 2 で頭打ちにする', () => {
    expect(renderSize({ ...base, displayWidth: 300, rectWidth: 100, rectHeight: 100, devicePixelRatio: 3 })).toEqual({
      width: 600,
      height: 600,
    });
  });

  it('devicePixelRatio が 0 以下か有限でなければ 1 とみなし、2 倍で描く', () => {
    for (const dpr of [0, -1, Number.NaN, Number.POSITIVE_INFINITY]) {
      expect(renderSize({ ...base, displayWidth: 100, rectWidth: 1, rectHeight: 1, devicePixelRatio: dpr })).toEqual({
        width: 200,
        height: 200,
      });
    }
  });

  it('縦に長い図は、縦横の比を保ったまま高さが 4096 px になるように縮める', () => {
    expect(renderSize({ ...base, displayWidth: 500, rectWidth: 100, rectHeight: 10_000 })).toEqual({
      width: 41,
      height: 4096,
    });
  });

  it('元の画素数で頭打ちにする図は、元の画素数より大きく描かない', () => {
    expect(
      renderSize({
        ...base,
        displayWidth: 600,
        rectWidth: 100,
        rectHeight: 50,
        devicePixelRatio: 2,
        pixelCap: { width: 64, height: 32 },
      }),
    ).toEqual({ width: 64, height: 32 });
  });

  it('元の画素数のほうが大きければ、表示の幅で決めた画素数のままにする', () => {
    expect(
      renderSize({ ...base, displayWidth: 100, rectWidth: 2, rectHeight: 1, pixelCap: { width: 2082, height: 1041 } }),
    ).toEqual({ width: 200, height: 100 });
  });

  it('細い図でも幅と高さを 1 px 以上にする', () => {
    expect(renderSize({ ...base, displayWidth: 600, rectWidth: 100_000, rectHeight: 1 })).toEqual({
      width: 1200,
      height: 1,
    });
  });

  it('範囲の幅か高さか表示の幅が有限でなければ、描かずに null を返す', () => {
    for (const bad of [Number.NaN, Number.POSITIVE_INFINITY]) {
      expect(renderSize({ ...base, displayWidth: 100, rectWidth: bad, rectHeight: 10 })).toBeNull();
      expect(renderSize({ ...base, displayWidth: 100, rectWidth: 10, rectHeight: bad })).toBeNull();
      expect(renderSize({ ...base, displayWidth: bad, rectWidth: 10, rectHeight: 10 })).toBeNull();
    }
  });

  it('元の画素数が正の有限の値でなければ、頭打ちにしない', () => {
    expect(
      renderSize({
        ...base,
        displayWidth: 100,
        rectWidth: 1,
        rectHeight: 1,
        pixelCap: { width: Number.NaN, height: 0 },
      }),
    ).toEqual({ width: 200, height: 200 });
  });

  it('範囲の幅か高さか表示の幅が 0 以下なら、描かずに null を返す', () => {
    expect(renderSize({ ...base, displayWidth: 100, rectWidth: 0, rectHeight: 10 })).toBeNull();
    expect(renderSize({ ...base, displayWidth: 100, rectWidth: 10, rectHeight: 0 })).toBeNull();
    expect(renderSize({ ...base, displayWidth: 0, rectWidth: 10, rectHeight: 10 })).toBeNull();
  });
});
