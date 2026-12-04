// コアの html を <template> に入れて読み、すべての要素と属性が許可リストの中にあることを確かめる
// （設計書 5 章「HTML のエスケープと許可するタグ」。コアのエスケープに誤りがあっても viewer で止める多層の防御）。

import { ALLOWED_TAGS, isAllowedAttribute } from '../shared/html-allowlist.ts';

function maxCellsInRow(table: Element): number {
  let max = 0;
  for (const row of table.querySelectorAll('tr')) {
    max = Math.max(max, row.querySelectorAll(':scope > td, :scope > th').length);
  }
  return max;
}

/**
 * html を確かめ、通れば差し込める DocumentFragment を返す。許可リストの外のものがあれば null。
 * template の中身は不活性なので、確かめる前にスクリプトが動くことはない。
 */
export function checkHtml(html: string, doc: Document): DocumentFragment | null {
  const template = doc.createElement('template');
  template.innerHTML = html;
  const fragment = template.content;
  const walker = doc.createTreeWalker(fragment, NodeFilter.SHOW_ALL);
  for (let node = walker.nextNode(); node !== null; node = walker.nextNode()) {
    if (node.nodeType === Node.TEXT_NODE) continue;
    if (node.nodeType !== Node.ELEMENT_NODE || !(node instanceof Element)) return null;
    const tag = node.localName;
    if (node.namespaceURI !== 'http://www.w3.org/1999/xhtml' || !ALLOWED_TAGS.has(tag)) return null;
    for (const attr of node.attributes) {
      if (!isAllowedAttribute(attr.name, attr.value)) return null;
      if (attr.name === 'colspan') {
        const table = node.closest('table');
        if (table === null || Number(attr.value) > maxCellsInRow(table)) return null;
      }
    }
  }
  return fragment;
}
