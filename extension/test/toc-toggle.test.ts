// @vitest-environment jsdom
// 狭い画面の「目次」の開け閉め（設計書 9 章「表示の状態」の目次、6 章「操作」）。

import { afterEach, describe, expect, it } from 'vitest';
import { setupTocToggle, TOC_OPEN_CLASS } from '../src/viewer/toc-toggle.ts';

let dispose: (() => void) | null = null;

function setup() {
  document.body.className = '';
  document.body.innerHTML =
    '<button id="toggle" aria-expanded="false">目次</button><nav id="toc"><ol><li><a href="#sec-1">1 Intro</a></li></ol></nav>';
  const button = document.getElementById('toggle') as HTMLButtonElement;
  const nav = document.getElementById('toc') as HTMLElement;
  dispose = setupTocToggle(button, nav);
  return { button, nav };
}

const isOpen = (): boolean => document.body.classList.contains(TOC_OPEN_CLASS);

describe('setupTocToggle', () => {
  afterEach(() => {
    dispose?.();
    dispose = null;
    document.body.innerHTML = '';
  });

  it('「目次」を押すと開き、もう一度押すと閉じる', () => {
    const { button } = setup();
    button.click();
    expect(isOpen()).toBe(true);
    expect(button.getAttribute('aria-expanded')).toBe('true');
    button.click();
    expect(isOpen()).toBe(false);
    expect(button.getAttribute('aria-expanded')).toBe('false');
  });

  it('項目のリンクを押すと閉じる', () => {
    const { button, nav } = setup();
    button.click();
    nav.querySelector('a')?.dispatchEvent(new MouseEvent('click', { bubbles: true, cancelable: true }));
    expect(isOpen()).toBe(false);
  });

  it('開いているときに Esc キーを押すと閉じ、「目次」にフォーカスを戻す', () => {
    const { button } = setup();
    button.click();
    document.body.focus();
    document.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape' }));
    expect(isOpen()).toBe(false);
    expect(document.activeElement).toBe(button);
  });

  it('閉じているときの Esc キーではフォーカスを動かさない', () => {
    const { button } = setup();
    document.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape' }));
    expect(document.activeElement).not.toBe(button);
  });
});

describe('setupTocToggle の後始末', () => {
  it('返した関数を呼ぶと目次を閉じ、そのあとの操作では開かない', () => {
    const { button } = setup();
    button.click();
    dispose?.();
    dispose = null;
    expect(isOpen()).toBe(false);
    button.click();
    expect(isOpen()).toBe(false);
  });
});
