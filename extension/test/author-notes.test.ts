// @vitest-environment jsdom
// 著者名の右肩の記号から題名の脚注へのリンク（設計書 7 章「右肩の記号とリンク」、9 章「表示の状態」の題名の見出し）。

import { afterEach, describe, expect, it } from 'vitest';
import type { AuthorCellOutput } from '../src/shared/convert.ts';
import { renderAuthorGrid } from '../src/shared/dom/author-grid.ts';
import { AUTHOR_NOTE_LINK_CLASS, linkAuthorMarks, markPositions, titleNoteMarks } from '../src/shared/dom/author-notes.ts';

const ARTICLE = `
<div class="title-notes">
  <p class="footnote" id="fn-1"><sup class="footnote-mark">∗</sup>Equal contribution.</p>
  <p class="footnote" id="fn-2"><sup class="footnote-mark">†</sup>Work done elsewhere.</p>
  <p class="footnote" id="fn-3">A conference.</p>
  <p class="footnote" id="fn-4"><sup class="footnote-mark">1</sup>Example Lab.</p>
</div>
<div class="footnotes"><p class="footnote" id="fn-5"><sup class="footnote-mark">2</sup>A body note.</p></div>`;

function setup(authors: string) {
  document.body.innerHTML = `<p id="authors"></p><article id="article">${ARTICLE}</article>`;
  const el = document.getElementById('authors') as HTMLElement;
  el.textContent = authors;
  return { el, article: document.getElementById('article') as HTMLElement };
}

/** 名前（太字、右肩の記号つき）とメール（等幅、`user1@x.org`）の 2 行のセル。 */
function cell(name: string, mark: string): AuthorCellOutput {
  return {
    lines: [
      { bold: true, italic: false, mono: false, parts: [{ text: name, mark: false }, { text: mark, mark: true }] },
      { bold: false, italic: false, mono: true, parts: [{ text: 'user1@x.org', mark: false }] },
    ],
  };
}

afterEach(() => {
  document.body.innerHTML = '';
});

describe('titleNoteMarks と markPositions', () => {
  it('題名の脚注のうち記号のあるものだけを、記号と ID の組にする（本文の脚注は含めない）', () => {
    const { article } = setup('');
    expect(titleNoteMarks(article)).toEqual([
      { label: '∗', id: 'fn-1' },
      { label: '†', id: 'fn-2' },
      { label: '1', id: 'fn-4' },
    ]);
  });

  it('記号の文字はどこに現れても当て、数字は直前が英字か記号か , で、直後が終わりか空白か , か記号のときだけ当てる', () => {
    expect(markPositions('Ann∗ Bo ∗', '∗')).toEqual([3, 8]);
    expect(markPositions('Ann1, Bo1,2 Cy∗1 user1@x.org 2021 Dee1', '1')).toEqual([3, 8, 15, 37]);
    expect(markPositions('a1b', '1')).toEqual([]);
    expect(markPositions('Ann x', 'x')).toEqual([]);
  });

  it('記号の部分の中では、数字は直前が始まりか記号か , で、直後が終わりか空白か , か記号のときだけ当てる', () => {
    expect(markPositions('1', '1', true)).toEqual([0]);
    expect(markPositions('1,2', '2', true)).toEqual([2]);
    expect(markPositions('∗1', '1', true)).toEqual([1]);
    expect(markPositions('12', '1', true)).toEqual([]);
    expect(markPositions('21', '1', true)).toEqual([]);
  });
});

describe('linkAuthorMarks', () => {
  it('著者の文字列の記号を題名の脚注へのリンクにし、文字列は変えない', () => {
    const { el, article } = setup('Alice Example∗ Bob Example∗ Carol Example† Dan1, user1@example.org');
    linkAuthorMarks(el, article);
    expect(el.textContent).toBe('Alice Example∗ Bob Example∗ Carol Example† Dan1, user1@example.org');
    const links = Array.from(el.querySelectorAll<HTMLAnchorElement>(`a.${AUTHOR_NOTE_LINK_CLASS}`));
    expect(links.map((a) => [a.textContent, a.getAttribute('href')])).toEqual([
      ['∗', '#fn-1'],
      ['∗', '#fn-1'],
      ['†', '#fn-2'],
      ['1', '#fn-4'],
    ]);
  });

  it('格子の記号の部分（sup.author-mark）だけをリンクにし、名前やメールの数字には当てない', () => {
    const { el, article } = setup('');
    renderAuthorGrid(el, [{ cells: [cell('Ann Ash', '∗†'), cell('Bo Bay1', '1')] }], '', 'viewer');
    linkAuthorMarks(el, article);
    const links = Array.from(el.querySelectorAll<HTMLAnchorElement>(`sup.author-mark a.${AUTHOR_NOTE_LINK_CLASS}`));
    expect(links.map((a) => [a.textContent, a.getAttribute('href')])).toEqual([
      ['∗', '#fn-1'],
      ['†', '#fn-2'],
      ['1', '#fn-4'],
    ]);
    expect(el.querySelectorAll('a')).toHaveLength(3);
  });

  it('記号の部分のない格子では、名前の数字に当てず、格子を崩さない', () => {
    const { el, article } = setup('');
    const plain = (text: string) => ({ lines: [{ bold: true, italic: false, mono: false, parts: [{ text, mark: false }] }] });
    renderAuthorGrid(el, [{ cells: [plain('Ann1'), plain('Bob')] }], '', 'viewer');
    linkAuthorMarks(el, article);
    expect(el.querySelector('a')).toBeNull();
    expect(el.querySelectorAll('[data-testid="viewer-author-cell"]')).toHaveLength(2);
  });

  it('題名の脚注がなければ何もせず、返した関数でリンクを外して元に戻す', () => {
    const { el, article } = setup('Alice Example∗');
    const undo = linkAuthorMarks(el, article);
    expect(el.querySelector('a')).not.toBeNull();
    undo();
    expect(el.querySelector('a')).toBeNull();
    expect(el.textContent).toBe('Alice Example∗');

    article.replaceChildren();
    linkAuthorMarks(el, article);
    expect(el.querySelector('a')).toBeNull();
  });
});
