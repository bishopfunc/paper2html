// アイコンを押した時刻（URL の clicked）の検査（extension/src/viewer/click-time.ts、ADR-0020）。

import { describe, expect, it } from 'vitest';
import { MAX_CLICK_AGE_MS, clickToViewerMs } from '../src/viewer/click-time.ts';

const origin = 1_765_000_000_000;

describe('clickToViewerMs', () => {
  it('押した時刻から viewer の読み込みの開始までの ms を返す', () => {
    expect(clickToViewerMs(String(origin - 35), origin)).toBe(35);
  });

  it('時計の分解能の差で 1 ms 先に見える値は 0 にし、それより未来の値は使わない', () => {
    expect(clickToViewerMs(String(origin + 1), origin)).toBe(0);
    expect(clickToViewerMs(String(origin + 2), origin)).toBeNull();
  });

  it('古すぎる値（再読み込みで残った値など）は使わない', () => {
    expect(clickToViewerMs(String(origin - MAX_CLICK_AGE_MS), origin)).toBe(MAX_CLICK_AGE_MS);
    expect(clickToViewerMs(String(origin - MAX_CLICK_AGE_MS - 1), origin)).toBeNull();
  });

  it('整数でない値と、ない値は使わない', () => {
    for (const v of [null, '', '1.5', '-3', '1e12', 'abc', '12345678901234567']) expect(clickToViewerMs(v, origin), String(v)).toBeNull();
  });
});
