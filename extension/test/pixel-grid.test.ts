// @vitest-environment jsdom
// 図の画像の左上を画面の画素の格子に合わせる（設計書 7 章「描く画素数」）。
// jsdom は layout をしないので、getBoundingClientRect をこのファイルの値に差し替える（docs/dev/testing.md「モック」）。

import { describe, expect, it, vi } from 'vitest';
import { createPixelGrid, gridOffset } from '../src/shared/dom/pixel-grid.ts';

describe('gridOffset', () => {
  it('位置の端数だけ左か上へずらし、devicePixelRatio を掛けた画素の格子に合わせる', () => {
    expect(gridOffset(456.5, 1)).toBeCloseTo(-0.5);
    expect(gridOffset(8075.25, 1)).toBeCloseTo(-0.25);
    // devicePixelRatio が 2 なら 0.5 CSS px ごとの格子に合わせる。
    expect(gridOffset(10.75, 2)).toBeCloseTo(-0.25);
    expect(gridOffset(10.5, 2)).toBe(0);
  });

  it('格子の上にあれば（1/1000 画素より小さい端数を含む）ずらさない', () => {
    expect(gridOffset(450, 1)).toBe(0);
    expect(gridOffset(450.0004, 1)).toBe(0);
    expect(gridOffset(449.9996, 1)).toBe(0);
  });

  it('devicePixelRatio が 0 以下か有限でなければ 1 とみなし、位置が有限でなければずらさない', () => {
    expect(gridOffset(3.5, 0)).toBeCloseTo(-0.5);
    expect(gridOffset(3.5, Number.NaN)).toBeCloseTo(-0.5);
    expect(gridOffset(Number.NaN, 1)).toBe(0);
  });
});

/** 位置を決めた img を作る。ずらし（left と top）を入れると、読む位置もその分だけ動く。 */
function placedImage(pos: { x: number; y: number }): HTMLImageElement {
  const img = document.createElement('img');
  img.getBoundingClientRect = () => {
    const left = pos.x + (Number.parseFloat(img.style.left) || 0);
    const top = pos.y + (Number.parseFloat(img.style.top) || 0);
    return { left, top, x: left, y: top, width: 10, height: 10, right: left + 10, bottom: top + 10, toJSON: () => ({}) };
  };
  return img;
}

describe('createPixelGrid', () => {
  it('加えた画像を left と top で格子に合わせ、位置が変われば合わせ直し、格子の上ならずらしを外す', () => {
    const root = document.createElement('div');
    document.body.append(root);
    const pos = { x: 456.5, y: 100.25 };
    const img = placedImage(pos);
    root.append(img);
    const grid = createPixelGrid(root);
    grid.add([img]);
    expect(img.style.left).toBe('-0.5px');
    expect(img.style.top).toBe('-0.25px');
    // 画面の幅が変わって枠が動いたら、いまのずらしを引いた位置から合わせ直す。
    pos.x = 460.75;
    pos.y = 101;
    grid.realign();
    expect(img.style.left).toBe('-0.75px');
    expect(img.style.top).toBe('');
    grid.dispose();
    root.remove();
  });

  it('文書から外れた画像は、合わせ直す対象から除く', () => {
    const root = document.createElement('div');
    document.body.append(root);
    const pos = { x: 0.5, y: 0 };
    const img = placedImage(pos);
    root.append(img);
    const grid = createPixelGrid(root);
    grid.add([img]);
    img.remove();
    pos.x = 0.25;
    grid.realign();
    expect(img.style.left).toBe('-0.5px');
    grid.dispose();
    root.remove();
  });

  it('root の大きさが変わらなくても、画面の resize で合わせ直し、dispose のあとは合わせ直さない', () => {
    // 広い画面では列が中央に置かれ、画面の幅が奇数の px だけ変わると、列の大きさは変わらずに位置だけが 0.5 px 動く。
    const frames: FrameRequestCallback[] = [];
    const raf = vi.spyOn(window, 'requestAnimationFrame').mockImplementation((fn) => {
      frames.push(fn);
      return frames.length;
    });
    const root = document.createElement('div');
    document.body.append(root);
    const pos = { x: 100, y: 0 };
    const img = placedImage(pos);
    root.append(img);
    const grid = createPixelGrid(root);
    grid.add([img]);
    expect(img.style.left).toBe('');
    pos.x = 100.5;
    window.dispatchEvent(new Event('resize'));
    for (const fn of frames.splice(0)) fn(0);
    expect(img.style.left).toBe('-0.5px');
    grid.dispose();
    pos.x = 100.25;
    window.dispatchEvent(new Event('resize'));
    for (const fn of frames.splice(0)) fn(0);
    expect(img.style.left).toBe('-0.5px');
    raf.mockRestore();
    root.remove();
  });
});
