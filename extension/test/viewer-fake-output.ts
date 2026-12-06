// viewer の単体テストで使う、決まった型に合う作り物の ConvertOutput（設計書 5 章「変換の出力」）。
// コアの仮の実装に頼らず、図、画像にする表、数式、目次のある出力で画面の組み立てを確かめるため。

import type { ConvertOutput, FigureOutput, MathOutput } from '../src/shared/convert.ts';

export function fakeMath(index: number, tex: string | null, display: boolean): MathOutput {
  return {
    index,
    tex,
    display,
    page: 0,
    x: 640,
    y: 1280,
    w: 1280,
    h: 640,
    width: 2000,
    height: 1000,
    depth: 200,
  };
}

export function fakeFigure(index: number, overrides: Partial<FigureOutput> = {}): FigureOutput {
  return {
    index,
    kind: 'figure',
    page: 1,
    x: 6400,
    y: 12800,
    w: 19200,
    h: 9600,
    pixelWidth: null,
    pixelHeight: null,
    alt: `Figure ${String(index + 1)}: caption`,
    ...overrides,
  };
}

export const FAKE_HTML =
  '<section class="abstract"><p data-testid="viewer-paragraph">Abstract text.</p></section>' +
  '<section id="sec-1"><h2 data-testid="viewer-heading"><span class="heading-number">1</span>Introduction</h2>' +
  '<p data-testid="viewer-paragraph">We write <span class="math-inline" data-math="0" data-testid="viewer-math"></span>' +
  ' and <span class="math-inline" data-math="1" data-testid="viewer-math"></span>.</p>' +
  '<div class="equation" id="eq-1"><div class="math-display" data-math="2" data-testid="viewer-math"></div>' +
  '<span class="equation-number">(1)</span></div>' +
  '<figure id="fig-1"><div class="figure-frame" data-figure="0" data-ratio="19200/9600" data-testid="viewer-figure"></div>' +
  '<figcaption>Figure 1: caption</figcaption></figure>' +
  '<figure id="tab-1"><div class="figure-frame" data-figure="1" data-ratio="2/1" data-testid="viewer-figure"></div>' +
  '<figcaption>Table 1: caption</figcaption></figure>' +
  '</section>';

export function fakeOutput(overrides: Partial<ConvertOutput> = {}): ConvertOutput {
  return {
    html: FAKE_HTML,
    title: 'A Fake Paper',
    authors: 'Alice Example, Bob Example',
    authorRows: [],
    math: [fakeMath(0, 'x = 1', false), fakeMath(1, null, false), fakeMath(2, 'a^2 + b^2 \\ge 2ab', true)],
    figures: [fakeFigure(0), fakeFigure(1, { kind: 'table', pixelWidth: 64, pixelHeight: 32 })],
    toc: [
      { id: 'sec-1', level: 1, number: '1', text: 'Introduction' },
      { id: 'sec-1-1', level: 2, number: '1.1', text: 'Setting' },
    ],
    // 10 pt の本文と、9 pt のキャプションと表（1/64 pt）。
    fontSizes: { body: 640, caption: 576, table: 576 },
    stats: {
      glyphs: 0,
      excluded: 0,
      paragraphs: 0,
      headings: 0,
      displayMath: 1,
      inlineMath: 2,
      figures: 1,
      tables: 1,
      references: 0,
      mathFailed: 1,
    },
    ...overrides,
  };
}
