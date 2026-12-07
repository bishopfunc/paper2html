// @vitest-environment jsdom
// ConvertOutput から本文と目次を組み立てる（設計書 5 章「HTML のエスケープと許可するタグ」、7 章「KaTeX での描画とコピー」、9 章）。

import { describe, expect, it } from 'vitest';
import { buildArticle, buildToc } from '../src/viewer/document-view.ts';
import { fakeFigure, fakeOutput } from './viewer-fake-output.ts';

describe('buildArticle', () => {
  it('html を確かめて数式を描き、画像にする数式と図を描く対象として返す', () => {
    const article = buildArticle(fakeOutput(), document, () => undefined);
    expect(article).not.toBeNull();
    const f = article?.fragment;
    expect(f?.querySelector('[data-math="0"] annotation')?.textContent).toBe('x = 1');
    expect(f?.querySelector('[data-math="2"] annotation')?.textContent).toBe('a^2 + b^2 \\ge 2ab');
    expect(article?.targets.map((t) => [t.kind, t.label, t.index])).toEqual([
      ['figure', 'figure', 0],
      ['figure', 'table', 1],
      ['math', 'math', 1],
    ]);
  });

  it('別行数式の右に「TeX をコピー」を置き、式の番号の前に並べる', () => {
    const f = buildArticle(fakeOutput(), document, () => undefined)?.fragment;
    const equation = f?.querySelector('.equation');
    expect([...(equation?.children ?? [])].map((c) => c.className || c.textContent)).toEqual([
      'math-display',
      'copy-tex',
      'equation-number',
    ]);
    expect(equation?.querySelector('button')?.textContent).toBe('TeX をコピー');
  });

  it('許可リストの外の要素があれば、差し込まずに null を返す（セキュリティ）', () => {
    expect(buildArticle(fakeOutput({ html: '<p>a</p><img src="x" onerror="alert(1)">' }), document, () => undefined)).toBeNull();
    expect(buildArticle(fakeOutput({ html: '<p id="viewer-title">a</p>' }), document, () => undefined)).toBeNull();
  });

  it('図の枠の縦横の比を data-ratio から決め、幅を図の範囲の幅（px）までにする', () => {
    const article = buildArticle(fakeOutput(), document, () => undefined);
    const frame = article?.targets[0]?.frame;
    // 縦横の比は、最大の幅とそれに data-ratio の比を掛けて四捨五入した高さ（CSS px の整数）の比にする（設計書 7 章「描く画素数」）。
    expect(frame?.style.aspectRatio).toBe('500 / 250');
    // 19200 / 64 pt = 300 pt。PDF を 125% で見たときの 1 pt = 1.25 × 96/72 px で 500 px（設計書 9 章「字と図の大きさ」）
    expect(frame?.style.maxWidth).toBe('500px');
  });

  it('図の範囲の幅（px）に端数があれば、枠の最大の幅を整数に切り捨て、高さを四捨五入した整数にする', () => {
    // 19300 / 64 pt を 1 pt = 5/3 px で直すと 502.6 px。高さは 502 × 9600 / 19300 = 249.7 で 250 px。
    const html =
      '<figure id="fig-1"><div class="figure-frame" data-figure="0" data-ratio="19300/9600" data-testid="viewer-figure"></div></figure>';
    const article = buildArticle(fakeOutput({ html, figures: [fakeFigure(0, { w: 19300 })] }), document, () => undefined);
    const frame = article?.targets[0]?.frame;
    expect(frame?.style.maxWidth).toBe('502px');
    expect(frame?.style.aspectRatio).toBe('502 / 250');
  });

  it('data-ratio がなければ、図の範囲の幅と高さから縦横の比を決める', () => {
    const html =
      '<figure id="fig-1"><div class="figure-frame" data-figure="0" data-testid="viewer-figure"></div></figure>';
    const article = buildArticle(fakeOutput({ html, figures: [fakeFigure(0, { h: 4800 })] }), document, () => undefined);
    expect(article?.targets[0]?.frame.style.aspectRatio).toBe('500 / 125');
  });

  it('図の範囲の幅か高さが 0 以下なら、0 px の枠にせず「図を描けませんでした。」にする', () => {
    const article = buildArticle(
      fakeOutput({ figures: [fakeFigure(0, { w: 0 }), fakeFigure(1, { kind: 'table', h: -64 })] }),
      document,
      () => undefined,
    );
    expect(article?.targets.map((t) => t.kind)).toEqual(['math']);
    const failed = [...(article?.fragment.querySelectorAll<HTMLElement>('.is-failed') ?? [])];
    expect(failed.map((e) => e.textContent)).toEqual(['図を描けませんでした。', '表を描けませんでした。']);
    expect(failed.map((e) => e.style.maxWidth)).toEqual(['', '']);
  });

  it('figures に番号のない図の枠は、その場で「図を描けませんでした。」にし、描く対象に入れない', () => {
    const article = buildArticle(fakeOutput({ figures: [] }), document, () => undefined);
    expect(article?.targets.map((t) => t.kind)).toEqual(['math']);
    const failed = [...(article?.fragment.querySelectorAll('.is-failed') ?? [])].map((e) => e.textContent);
    expect(failed).toEqual(['図を描けませんでした。', '図を描けませんでした。']);
  });
});

describe('buildToc', () => {
  it('番号と見出しを textContent で入れ、節の ID へのリンクにする', () => {
    const list = buildToc(fakeOutput().toc, document);
    const links = [...(list?.querySelectorAll('a') ?? [])];
    expect(links.map((a) => a.getAttribute('href'))).toEqual(['#sec-1', '#sec-1-1']);
    expect(links.map((a) => a.textContent)).toEqual(['1 Introduction', '1.1 Setting']);
    expect([...(list?.children ?? [])].map((li) => li.className)).toEqual([
      'toc-item toc-level-1',
      'toc-item toc-level-2',
    ]);
  });

  it('見出しに HTML があっても要素にせず、文字として出す（セキュリティ）', () => {
    const list = buildToc([{ id: 'sec-1', level: 1, number: '', text: '<img src=x onerror=alert(1)>' }], document);
    expect(list?.querySelector('img')).toBeNull();
    expect(list?.querySelector('a')?.textContent).toBe('<img src=x onerror=alert(1)>');
  });

  it('^sec-[a-z0-9-]+$ に合わない ID の項目は出さず、項目がなければ null を返す（セキュリティ）', () => {
    expect(
      buildToc(
        [
          { id: 'javascript:alert(1)', level: 1, number: '1', text: 'a' },
          { id: 'viewer-title', level: 1, number: '2', text: 'b' },
        ],
        document,
      ),
    ).toBeNull();
    expect(buildToc([], document)).toBeNull();
  });

  it('深さが範囲の外なら 1〜3 にそろえる', () => {
    const list = buildToc(
      [
        { id: 'sec-a', level: 0, number: '', text: 'a' },
        { id: 'sec-b', level: 9, number: '', text: 'b' },
      ],
      document,
    );
    expect([...(list?.children ?? [])].map((li) => li.className)).toEqual([
      'toc-item toc-level-1',
      'toc-item toc-level-3',
    ]);
  });
});
