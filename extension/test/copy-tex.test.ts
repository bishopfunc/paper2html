// @vitest-environment jsdom
// 「TeX をコピー」の結果の知らせ方（設計書 9 章「表示の状態」の数式、docs/dev/ui.md「文言」）。

import { describe, expect, it, vi } from 'vitest';
import { COPIED_LABEL, COPY_FAILED_LABEL, COPY_FEEDBACK_MS, createCopyTex } from '../src/viewer/copy-tex.ts';
import { COPY_TEX_LABEL } from '../src/viewer/render-math.ts';

/** 動いている時計を記録し、テストが fire() で進める時計。 */
function fakeClock() {
  const timers = new Map<number, () => void>();
  const delays: number[] = [];
  let next = 1;
  return {
    delays,
    setTimeout: (fn: () => void, ms: number): unknown => {
      timers.set(next, fn);
      delays.push(ms);
      next += 1;
      return next - 1;
    },
    clearTimeout: (h: unknown): void => {
      timers.delete(h as number);
    },
    fire(): void {
      const fns = [...timers.values()];
      timers.clear();
      for (const fn of fns) fn();
    },
    size: () => timers.size,
  };
}

function button(): HTMLButtonElement {
  const b = document.createElement('button');
  b.textContent = COPY_TEX_LABEL;
  return b;
}

describe('createCopyTex', () => {
  it('TeX をクリップボードに書き、「コピーしました」を 1.5 秒だけ出して元の文言に戻す', async () => {
    const written: string[] = [];
    const clock = fakeClock();
    const copy = createCopyTex({ writeText: async (t) => void written.push(t), ...clock });
    const b = button();
    await copy('a^2', b);
    expect(written).toEqual(['a^2']);
    expect(b.textContent).toBe(COPIED_LABEL);
    expect(clock.delays).toEqual([COPY_FEEDBACK_MS]);
    clock.fire();
    expect(b.textContent).toBe(COPY_TEX_LABEL);
  });

  it('クリップボードに書けなければ「コピーできませんでした」を出し、TeX をコンソールに出さない', async () => {
    const warn = vi.spyOn(console, 'warn').mockImplementation(() => undefined);
    const clock = fakeClock();
    const copy = createCopyTex({ writeText: () => Promise.reject(new Error('denied')), ...clock });
    const b = button();
    await copy('\\secret', b);
    expect(b.textContent).toBe(COPY_FAILED_LABEL);
    expect(warn.mock.calls.flat().join(' ')).not.toContain('secret');
    clock.fire();
    expect(b.textContent).toBe(COPY_TEX_LABEL);
  });

  it('続けて押されたら前の時計を止め、最後に押してから 1.5 秒後に元の文言に戻す', async () => {
    const clock = fakeClock();
    const copy = createCopyTex({ writeText: async () => undefined, ...clock });
    const b = button();
    await copy('x', b);
    await copy('x', b);
    expect(clock.size()).toBe(1);
    clock.fire();
    expect(b.textContent).toBe(COPY_TEX_LABEL);
  });
});
