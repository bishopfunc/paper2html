// @vitest-environment jsdom
// 数式を KaTeX で描き、別行数式に「TeX をコピー」を足す（設計書 7 章「KaTeX での描画とコピー」、13 章、ADR-0004）。

import { describe, expect, it } from 'vitest';
import type { MathOutput } from '../src/shared/convert.ts';
import { checkHtml } from '../src/viewer/check-html.ts';
import { COPY_TEX_LABEL, katexOptions, renderMath, sizeMathFrame } from '../src/viewer/render-math.ts';

function math(index: number, tex: string | null, display: boolean): MathOutput {
  return { index, tex, display, page: 0, x: 0, y: 0, w: 64, h: 64, width: 100, height: 100, depth: 0 };
}

function fragment(html: string): DocumentFragment {
  const f = checkHtml(html, document);
  if (f === null) throw new Error('検査を通らない html');
  return f;
}

const HTML =
  '<p data-testid="viewer-paragraph">a<span class="math-inline" data-math="0" data-testid="viewer-math"></span></p>' +
  '<div class="equation"><div class="math-display" data-math="1" data-testid="viewer-math"></div></div>';

describe('katexOptions', () => {
  it('設計書 7 章の設定にし、macros は呼ぶたびに別のオブジェクトにする', () => {
    const a = katexOptions(true);
    const b = katexOptions(false);
    expect(a).toMatchObject({
      displayMode: true,
      output: 'htmlAndMathml',
      throwOnError: true,
      trust: false,
      strict: 'error',
      maxSize: 10,
      maxExpand: 1000,
    });
    expect(b.displayMode).toBe(false);
    expect(a.macros).toEqual({});
    expect(a.macros).not.toBe(b.macros);
  });
});

describe('renderMath', () => {
  it('インライン数式と別行数式を描き、TeX を MathML の注釈に入れる', () => {
    const f = fragment(HTML);
    const result = renderMath(f, [math(0, 'x', false), math(1, 'y^2', true)], () => undefined);
    expect(result.failed).toEqual([]);
    const annotations = [...f.querySelectorAll('annotation')].map((a) => a.textContent);
    expect(annotations).toEqual(['x', 'y^2']);
    expect(f.querySelector('.math-display .katex-display')).not.toBeNull();
  });

  it('別行数式にだけ「TeX をコピー」を足し、押されたらその数式の TeX を渡す', () => {
    const f = fragment(HTML);
    const copied: string[] = [];
    renderMath(f, [math(0, 'x', false), math(1, 'y^2', true)], (tex) => copied.push(tex));
    const buttons = [...f.querySelectorAll('button')];
    expect(buttons.map((b) => b.textContent)).toEqual([COPY_TEX_LABEL]);
    buttons[0]?.click();
    expect(copied).toEqual(['y^2']);
  });

  it('TeX のない数式と KaTeX が例外を投げた数式は failed に入れ、コピーのボタンを出さない', () => {
    const f = fragment(HTML);
    const result = renderMath(f, [math(0, null, false), math(1, '\\frac{', true)], () => undefined);
    expect(result.failed).toEqual([0, 1]);
    expect(f.querySelectorAll('button').length).toBe(0);
    expect(f.querySelector('[data-math="1"]')?.childNodes.length).toBe(0);
  });

  it('trust: false なので \\href はリンクにならない', () => {
    const f = fragment(HTML);
    const result = renderMath(f, [math(0, '\\href{https://example.com}{x}', false), math(1, 'y', true)], () => undefined);
    expect(f.querySelector('a')).toBeNull();
    expect(f.querySelector('[data-math="1"] annotation')?.textContent).toBe('y');
    expect(result.failed).not.toContain(1);
  });
});

describe('sizeMathFrame', () => {
  it('インライン数式の枠は、幅と高さを本文の字の大きさを基準に決め、範囲の下端からベースラインまでの高さだけ下げる', () => {
    const el = document.createElement('span');
    sizeMathFrame(el, { ...math(0, null, false), width: 2500, height: 1200, depth: 300 });
    expect(el.classList.contains('math-frame')).toBe(true);
    // キャプションや表の中でも本文の字を基準にするので、em ではなく --paper-font-size を掛ける（設計書 7 章）。
    expect(el.style.width).toBe('calc(var(--paper-font-size, 1em) * 2.5)');
    expect(el.style.height).toBe('calc(var(--paper-font-size, 1em) * 1.2)');
    expect(el.style.verticalAlign).toBe('calc(var(--paper-font-size, 1em) * -0.3)');
  });

  it('別行数式の枠は、幅を本文の字の大きさを基準に決め、縦横の比を固定する', () => {
    const el = document.createElement('div');
    sizeMathFrame(el, { ...math(0, null, true), width: 8000, height: 2000 });
    expect(el.style.width).toBe('calc(var(--paper-font-size, 1em) * 8)');
    expect(el.style.aspectRatio).toBe('8 / 2');
    expect(el.style.height).toBe('');
  });

  it('幅か高さの片方でも 0 以下なら、範囲の縦横の比で、高さが本文の字の大きさの枠にする', () => {
    const el = document.createElement('span');
    // 範囲は 1280 × 640（2:1）
    sizeMathFrame(el, { ...math(0, null, false), w: 1280, h: 640, width: 3000, height: 0, depth: 0 });
    expect(el.style.width).toBe('calc(var(--paper-font-size, 1em) * 2)');
    expect(el.style.height).toBe('calc(var(--paper-font-size, 1em) * 1)');
  });

  it('TeX のない数式は、描いたときに枠の大きさを決める', () => {
    const f = fragment(HTML);
    renderMath(f, [{ ...math(0, null, false), width: 1000, height: 1000, depth: 0 }, math(1, 'y', true)], () => undefined);
    expect(f.querySelector<HTMLElement>('[data-math="0"]')?.style.width).toBe('calc(var(--paper-font-size, 1em) * 1)');
  });
});

