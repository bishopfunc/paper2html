// html を <template> に入れて読み、すべての要素と属性が許可リストの中にあることを確かめる
// （設計書 5 章「HTML のエスケープと許可するタグ」、ADR-0008「reader での検査」）。
// viewer（コアの html）と GitHub Pages の reader（viewer から受け取った html）が同じ検査を使うため、shared に置く。
// reader は、コアの許可リストに足す分（数式の data-tex と、画像の img）を AllowlistExtension で渡す。

import { ALLOWED_TAGS, isAllowedAttribute } from '../html-allowlist.ts';

const XHTML_NS = 'http://www.w3.org/1999/xhtml';

/** コアの許可リストに足す規則。どちらも、許すときだけ true を返す。 */
export interface AllowlistExtension {
  /**
   * コアの許可リストの外のタグの要素を許すか。
   * 許すなら、その要素の属性はここで確かめ終えたものとし、コアの属性の検査にはかけない。
   */
  allowsElement(el: Element): boolean;
  /** コアの許可リストのタグの要素に、コアの許可リストの外の属性を許すか。 */
  allowsAttribute(el: Element, name: string, value: string): boolean;
}

const NO_EXTENSION: AllowlistExtension = {
  allowsElement: () => false,
  allowsAttribute: () => false,
};

/**
 * 表の列の数の見積もり：行の中のセルの数の最大値。
 * 表の担当への約束：すべての行に結合したセルがある表では列の数より小さくなり、colspan を拒みうる。
 * そういう表を HTML の表にするときは、この見積もりを列の数の決め方に合わせて直す。
 */
function maxCellsInRow(table: Element): number {
  let max = 0;
  for (const row of table.querySelectorAll('tr')) {
    max = Math.max(max, row.querySelectorAll(':scope > td, :scope > th').length);
  }
  return max;
}

/** コアの許可リストのタグの要素の属性を確かめる。 */
function checkCoreAttributes(el: Element, extension: AllowlistExtension): boolean {
  const tag = el.localName;
  for (const attr of el.attributes) {
    if (!isAllowedAttribute(attr.name, attr.value)) {
      if (extension.allowsAttribute(el, attr.name, attr.value)) continue;
      return false;
    }
    if (attr.name === 'href' && tag !== 'a') return false;
    if (attr.name === 'colspan' && tag !== 'td' && tag !== 'th') return false;
    if (attr.name === 'colspan') {
      const table = el.closest('table');
      if (table === null || Number(attr.value) > maxCellsInRow(table)) return false;
    }
  }
  return true;
}

/**
 * html を確かめ、通れば差し込める DocumentFragment を返す。許可リストの外のものがあれば null。
 * template の中身は不活性なので、確かめる前にスクリプトが動くことはない。
 */
export function checkAllowedHtml(
  html: string,
  doc: Document,
  extension: AllowlistExtension = NO_EXTENSION,
): DocumentFragment | null {
  const template = doc.createElement('template');
  template.innerHTML = html;
  const fragment = template.content;
  const walker = doc.createTreeWalker(fragment, NodeFilter.SHOW_ALL);
  for (let node = walker.nextNode(); node !== null; node = walker.nextNode()) {
    if (node.nodeType === Node.TEXT_NODE) continue;
    if (node.nodeType !== Node.ELEMENT_NODE || !(node instanceof Element)) return null;
    if (node.namespaceURI !== XHTML_NS) return null;
    if (ALLOWED_TAGS.has(node.localName)) {
      if (!checkCoreAttributes(node, extension)) return null;
    } else if (!extension.allowsElement(node)) {
      return null;
    }
  }
  return fragment;
}
