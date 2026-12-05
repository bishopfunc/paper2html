// 変換の進み具合の百分率（設計書 9 章「変換中の状態」）。

import { describe, expect, it } from 'vitest';
import { ConversionProgress, stagePercent } from '../src/viewer/progress.ts';

describe('stagePercent', () => {
  it('取得は 0〜30、抽出は 30〜85、組み立ては 85〜95、数式の描画は 95〜100 に割合を当て、整数に丸める', () => {
    expect(stagePercent('fetch', 0)).toBe(0);
    expect(stagePercent('fetch', 0.5)).toBe(15);
    expect(stagePercent('fetch', 1)).toBe(30);
    expect(stagePercent('extract', 1 / 3)).toBe(48);
    expect(stagePercent('extract', 1)).toBe(85);
    expect(stagePercent('convert', 0.5)).toBe(90);
    expect(stagePercent('math', 0.5)).toBe(98);
    expect(stagePercent('done')).toBe(100);
  });

  it('割合がなければ、取得では null にし、ほかの段階では始まりの値にする', () => {
    expect(stagePercent('fetch')).toBeNull();
    expect(stagePercent('fetch', null)).toBeNull();
    expect(stagePercent('extract')).toBe(30);
    expect(stagePercent('convert')).toBe(85);
    expect(stagePercent('math')).toBe(95);
  });

  it('0〜1 の外の割合と有限でない割合は、0〜1 に収める', () => {
    expect(stagePercent('extract', 2)).toBe(85);
    expect(stagePercent('extract', -1)).toBe(30);
    expect(stagePercent('extract', Number.NaN)).toBe(30);
  });
});

describe('ConversionProgress', () => {
  it('取得の全体のバイト数が分かるまでは null を返す', () => {
    const progress = new ConversionProgress();
    expect(progress.value()).toBeNull();
    expect(progress.set('fetch')).toBeNull();
    expect(progress.set('fetch', 0.5)).toBe(15);
  });

  it('全体のバイト数が分からないまま取得を終えても、抽出に入れば 30 にする', () => {
    const progress = new ConversionProgress();
    progress.set('fetch', null);
    expect(progress.set('extract')).toBe(30);
    expect(progress.set('extract', 0.5)).toBe(58);
  });

  it('百分率を減らさず、一度割合の分かる表示にしたら null に戻さない', () => {
    const progress = new ConversionProgress();
    progress.set('fetch', 0.5);
    expect(progress.set('fetch', null)).toBe(15);
    progress.set('extract', 1);
    expect(progress.set('extract', 0.5)).toBe(85);
    expect(progress.set('convert')).toBe(85);
    expect(progress.set('math')).toBe(95);
    expect(progress.set('done')).toBe(100);
  });
});
