// @vitest-environment jsdom
// 著者名の右肩の記号から題名の脚注へのリンク（設計書 7 章「右肩の記号とリンク」、9 章「表示の状態」の題名の見出し）。

import { afterEach, describe, expect, it } from 'vitest';
import { AUTHOR_NOTE_LINK_CLASS, linkAuthorMarks, markPositions, placeAuthorGrid, titleNoteMarks } from '../src/shared/dom/author-notes.ts';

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

describe('placeAuthorGrid', () => {
  const GRID =
    '<div class="authors"><div class="author-row"><div class="author"><span class="author-line"><b>Ann</b><sup>∗†</sup></span> ' +
    '<span class="author-line"><span class="mono">ann1@x.org</span></span></div></div></div>';

  it('本文の先頭の著者の格子を著者の欄に移し、上付きの記号を題名の脚注へのリンクにし、返した関数で元に戻す', () => {
    document.body.innerHTML = `<div id="authors">Ann∗†, ann1@x.org</div><article id="article">${GRID}${ARTICLE}</article>`;
    const el = document.getElementById('authors') as HTMLElement;
    const article = document.getElementById('article') as HTMLElement;
    expect(placeAuthorGrid(el, article)).toBe(true);
    expect(article.firstElementChild?.classList.contains('title-notes')).toBe(true);
    expect(el.querySelector(':scope > .authors')).not.toBeNull();
    const undo = linkAuthorMarks(el, article);
    const links = Array.from(el.querySelectorAll<HTMLAnchorElement>(`sup > a.${AUTHOR_NOTE_LINK_CLASS}`));
    expect(links.map((a) => [a.textContent, a.getAttribute('href')])).toEqual([
      ['∗', '#fn-1'],
      ['†', '#fn-2'],
    ]);
    expect(el.textContent).toBe('Ann∗† ann1@x.org');
    undo();
    expect(el.querySelector('a')).toBeNull();
    expect(el.querySelector('sup')?.textContent).toBe('∗†');
  });

  // 格子では右肩の数字が `sup` の中の文字のノードだけになり、直前に英字がない（PR #91 の Codex のレビュー）。
  it('格子の上付きの中の数字の記号も題名の脚注へのリンクにし、上付きの外の数字はリンクにしない', () => {
    const grid =
      '<div class="authors"><div class="author-row"><div class="author"><span class="author-line"><b>Ann</b><sup>1,∗</sup></span> ' +
      '<span class="author-line">Lab 1</span></div></div></div>';
    document.body.innerHTML = `<div id="authors">Ann</div><article id="article">${grid}${ARTICLE}</article>`;
    const el = document.getElementById('authors') as HTMLElement;
    const article = document.getElementById('article') as HTMLElement;
    expect(placeAuthorGrid(el, article)).toBe(true);
    linkAuthorMarks(el, article);
    const links = Array.from(el.querySelectorAll<HTMLAnchorElement>(`a.${AUTHOR_NOTE_LINK_CLASS}`));
    expect(links.map((a) => [a.parentElement?.tagName, a.textContent, a.getAttribute('href')])).toEqual([
      ['SUP', '1', '#fn-4'],
      ['SUP', '∗', '#fn-1'],
    ]);
  });

  it('本文の先頭が著者の格子でなければ、著者の欄に触らない', () => {
    document.body.innerHTML = `<div id="authors">Ann</div><article id="article">${ARTICLE}${GRID}</article>`;
    const el = document.getElementById('authors') as HTMLElement;
    expect(placeAuthorGrid(el, document.getElementById('article') as HTMLElement)).toBe(false);
    expect(el.textContent).toBe('Ann');
  });
});
