// @vitest-environment jsdom
// 題名の見出しの著者の欄の格子（設計書 9 章「表示の状態」の題名の見出し、5 章「変換の出力」の authorRows）。

import { afterEach, describe, expect, it } from 'vitest';
import type { AuthorRowOutput } from '../src/shared/convert.ts';
import { AUTHOR_MARK_CLASS, renderAuthorGrid } from '../src/shared/dom/author-grid.ts';

function container(): HTMLElement {
  document.body.innerHTML = '<div id="authors"></div>';
  return document.getElementById('authors') as HTMLElement;
}

afterEach(() => {
  document.body.innerHTML = '';
});

const ROWS: AuthorRowOutput[] = [
  {
    cells: [
      {
        lines: [
          { bold: true, italic: false, mono: false, parts: [{ text: 'Ann Ash', mark: false }, { text: '∗', mark: true }] },
          { bold: false, italic: true, mono: false, parts: [{ text: 'Lab One', mark: false }] },
          { bold: false, italic: false, mono: true, parts: [{ text: 'ann@lab.org', mark: false }] },
        ],
      },
      { lines: [{ bold: true, italic: false, mono: false, parts: [{ text: 'Ben Bay', mark: false }] }] },
    ],
  },
  { cells: [{ lines: [{ bold: true, italic: false, mono: false, parts: [{ text: '<b>Cy</b>', mark: false }] }] }] },
];

describe('renderAuthorGrid', () => {
  it('段ごとにセルを並べ、セルの中に行を上から並べ、書体を class で、記号を上付きで出す', () => {
    const el = container();
    renderAuthorGrid(el, ROWS, 'ignored', 'viewer');
    const rows = Array.from(el.querySelectorAll(':scope > .author-row'));
    expect(rows.map((r) => r.querySelectorAll(':scope > .author-cell').length)).toEqual([2, 1]);
    const lines = Array.from(rows[0]?.querySelectorAll('.author-cell:first-child > .author-line') ?? []);
    expect(lines.map((l) => [l.textContent, l.className])).toEqual([
      ['Ann Ash∗', 'author-line author-line-bold'],
      ['Lab One', 'author-line author-line-italic'],
      ['ann@lab.org', 'author-line author-line-mono'],
    ]);
    expect(el.querySelector(`sup.${AUTHOR_MARK_CLASS}`)?.textContent).toBe('∗');
    expect(el.querySelectorAll('[data-testid="viewer-author-cell"]')).toHaveLength(3);
  });

  it('段、セル、行の間に改行を置き、textContent で名前と所属をつなげない', () => {
    const el = container();
    renderAuthorGrid(el, ROWS, '', 'viewer');
    expect(el.textContent).toBe('Ann Ash∗\nLab One\nann@lab.org\nBen Bay\n<b>Cy</b>');
  });

  it('PDF から来た文字列を HTML として読まない', () => {
    const el = container();
    renderAuthorGrid(el, ROWS, '', 'reader');
    expect(el.querySelector('b')).toBeNull();
    expect(el.textContent).toContain('<b>Cy</b>');
  });

  it('段がなければ、著者の文字列をそのまま入れる（authorRows を送らない前の版の拡張からの中身）', () => {
    const el = container();
    el.innerHTML = '<div class="author-row"></div>';
    renderAuthorGrid(el, [], 'Alice Example, Bob Example', 'reader');
    expect(el.children).toHaveLength(0);
    expect(el.textContent).toBe('Alice Example, Bob Example');
  });
});
