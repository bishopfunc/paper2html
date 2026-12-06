// @vitest-environment jsdom
// viewer の html の許可リストの検査（設計書 5 章「HTML のエスケープと許可するタグ」、14 章「安全性」）。

import { describe, expect, it } from 'vitest';
import { checkHtml } from '../src/viewer/check-html.ts';

describe('checkHtml（セキュリティ）', () => {
  it('コアの出力の形の html を通す', () => {
    const html =
      '<section id="sec-1"><h2 data-testid="viewer-heading"><span class="heading-number">1</span> Intro</h2>' +
      '<p data-testid="viewer-paragraph">a &lt; b<span class="math-inline" data-math="0" data-testid="viewer-math"></span>' +
      '<a href="#bib-1">[1]</a></p>' +
      '<figure id="fig-a-1"><div class="figure-frame" data-figure="0" data-ratio="640/320" data-testid="viewer-figure"></div></figure>' +
      '<table data-testid="viewer-table"><thead><tr><th colspan="2">h</th></tr></thead><tbody><tr><td>a</td><td>b</td></tr></tbody></table>' +
      '</section>';
    const fragment = checkHtml(html, document);
    expect(fragment?.querySelector('p')?.textContent).toBe('a < b[1]');
  });

  it('題名の脚注、本文の脚注の囲み、右肩の記号のリンクの html を通す', () => {
    const html =
      '<div class="title-notes"><p class="footnote" id="fn-1" data-testid="viewer-footnote"><sup class="footnote-mark">∗</sup>Equal.</p></div>' +
      '<section><p data-testid="viewer-paragraph">word<sup class="footnote-ref"><a href="#fn-2">1</a></sup></p>' +
      '<div class="footnotes"><p class="footnote" id="fn-2" data-testid="viewer-footnote"><sup class="footnote-mark">1</sup>Note.</p></div></section>';
    const fragment = checkHtml(html, document);
    expect(fragment?.querySelectorAll('.footnote')).toHaveLength(2);
    expect(checkHtml('<p id="fn-X">a</p>', document)).toBeNull();
    expect(checkHtml('<a href="#fn-">a</a>', document)).toBeNull();
  });

  it('許可リストにないタグを含む html を拒む', () => {
    expect(checkHtml('<p>a</p><script>alert(1)</script>', document)).toBeNull();
    expect(checkHtml('<img src="x">', document)).toBeNull();
    expect(checkHtml('<svg></svg>', document)).toBeNull();
  });

  it('許可リストにない属性を含む html を拒む', () => {
    expect(checkHtml('<p onclick="alert(1)">a</p>', document)).toBeNull();
    expect(checkHtml('<p style="color:red">a</p>', document)).toBeNull();
  });

  it('文書の外を指す href を拒む', () => {
    expect(checkHtml('<a href="https://evil.example/">x</a>', document)).toBeNull();
    expect(checkHtml('<a href="javascript:alert(1)">x</a>', document)).toBeNull();
    expect(checkHtml('<a href="#viewer-title">x</a>', document)).toBeNull();
  });

  it('コアが作った形でない id を拒む（DOM clobbering を防ぐ）', () => {
    expect(checkHtml('<section id="viewer-article"></section>', document)).toBeNull();
    expect(checkHtml('<section id="sec-A"></section>', document)).toBeNull();
  });

  it('一覧にない class と data-testid を拒む', () => {
    expect(checkHtml('<p class="evil">a</p>', document)).toBeNull();
    expect(checkHtml('<p data-testid="viewer-error">a</p>', document)).toBeNull();
  });

  it('列の数を超える colspan を拒む', () => {
    expect(
      checkHtml('<table><tbody><tr><td colspan="3">a</td></tr><tr><td>b</td><td>c</td></tr></tbody></table>', document),
    ).toBeNull();
  });

  it('表の罫線とそろえ方のクラスを空白で並べた class と、縦の結合の rowspan を通す', () => {
    const html =
      '<figure><table class="table-compact frame-thin" data-testid="viewer-table"><tbody>' +
      '<tr><td rowspan="2">L</td><td class="align-right rule-left rule-right rule-below">1</td></tr>' +
      '<tr class="rule-above rule-above-heavy"><td class="align-center rule-below-joined">2</td></tr>' +
      '</tbody></table><figcaption>Table 1</figcaption></figure>';
    const fragment = checkHtml(html, document);
    expect(fragment?.querySelector('td[rowspan]')?.textContent).toBe('L');
  });

  it('縦に結合したセルのある表の列の数は、上の行から続くセルも数えて colspan を確かめる', () => {
    const html =
      '<table><tbody><tr><td rowspan="2">L</td><td colspan="2">a</td></tr>' +
      '<tr><td>b</td><td>c</td></tr><tr><td colspan="3">d</td></tr></tbody></table>';
    expect(checkHtml(html, document)).not.toBeNull();
    expect(
      checkHtml(
        '<table><tbody><tr><td rowspan="2">L</td><td>a</td></tr><tr><td colspan="3">b</td></tr></tbody></table>',
        document,
      ),
    ).toBeNull();
  });

  it('一覧にないクラスを含む class と、行の数を超える rowspan と、td と th のほかの rowspan を拒む', () => {
    expect(checkHtml('<p class="footnote evil">a</p>', document)).toBeNull();
    expect(checkHtml('<p class="footnote  footnote-mark">a</p>', document)).toBeNull();
    expect(
      checkHtml('<table><tbody><tr><td rowspan="3">a</td></tr><tr><td>b</td></tr></tbody></table>', document),
    ).toBeNull();
    expect(
      checkHtml(
        '<table><thead><tr><th rowspan="2">a</th></tr></thead><tbody><tr><td>b</td></tr></tbody></table>',
        document,
      ),
    ).toBeNull();
    expect(checkHtml('<p rowspan="1">a</p>', document)).toBeNull();
  });

  it('href を a のほかで、colspan を td と th のほかで使う html を拒む', () => {
    expect(checkHtml('<p href="#sec-1">a</p>', document)).toBeNull();
    expect(
      checkHtml('<table><tbody><tr><td><p colspan="1">a</p></td><td>b</td></tr></tbody></table>', document),
    ).toBeNull();
  });

  it('コメントを含む html を拒む', () => {
    expect(checkHtml('<p>a</p><!-- x -->', document)).toBeNull();
  });
});
