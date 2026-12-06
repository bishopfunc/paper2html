// 題名の見出しの著者の欄を、コアの authorRows から、段ごとにセルを横に並べた格子にする（設計書 9 章「表示の状態」の題名の見出し、
// 5 章「変換の出力」の authorRows）。文字列は PDF から来た生の文字列なので、textContent と DOM のプロパティだけで入れる。
// viewer と GitHub Pages の reader が同じ組み方にするため、shared/dom に置く（ADR-0008）。

import type { AuthorRowOutput } from '../convert.ts';

/** 段の class。shared/dom/author-notes.ts が、格子か、前の版の著者の文字列かをこれで見分ける。 */
export const AUTHOR_ROW_CLASS = 'author-row';
/** 右肩の記号の部分の class。shared/dom/author-notes.ts が、この要素の中の記号を題名の脚注へのリンクにする。 */
export const AUTHOR_MARK_CLASS = 'author-mark';

/**
 * el の中身を著者の欄にする。rows が空なら（authorRows を送らない前の版の拡張からの中身）、authors を文字列のまま入れる。
 * prefix は data-testid の接頭辞（viewer か reader）。
 */
export function renderAuthorGrid(
  el: HTMLElement,
  rows: readonly AuthorRowOutput[],
  authors: string,
  prefix: 'viewer' | 'reader',
): void {
  if (rows.length === 0) {
    el.textContent = authors;
    return;
  }
  const doc = el.ownerDocument;
  // 段、セル、行の間に改行の文字を置く。ブロックの間の空白は描かれないが、textContent（検索、ほかの拡張が読む文字列）で
  // 名前と所属がつながらないようにするため。
  const nl = (): Text => doc.createTextNode('\n');
  const nodes: Node[] = [];
  for (const row of rows) {
    const r = doc.createElement('div');
    r.className = AUTHOR_ROW_CLASS;
    r.setAttribute('data-testid', `${prefix}-author-row`);
    for (const cell of row.cells) {
      if (r.childNodes.length > 0) r.append(nl());
      const c = doc.createElement('div');
      c.className = 'author-cell';
      c.setAttribute('data-testid', `${prefix}-author-cell`);
      for (const line of cell.lines) {
        if (c.childNodes.length > 0) c.append(nl());
        const l = doc.createElement('div');
        l.className = 'author-line';
        l.setAttribute('data-testid', `${prefix}-author-line`);
        if (line.bold) l.classList.add('author-line-bold');
        if (line.italic) l.classList.add('author-line-italic');
        if (line.mono) l.classList.add('author-line-mono');
        for (const part of line.parts) {
          if (part.mark) {
            const sup = doc.createElement('sup');
            sup.className = AUTHOR_MARK_CLASS;
            sup.setAttribute('data-testid', `${prefix}-author-mark`);
            sup.textContent = part.text;
            l.append(sup);
          } else {
            l.append(doc.createTextNode(part.text));
          }
        }
        c.append(l);
      }
      r.append(c);
    }
    if (nodes.length > 0) nodes.push(nl());
    nodes.push(r);
  }
  el.replaceChildren(...nodes);
}
