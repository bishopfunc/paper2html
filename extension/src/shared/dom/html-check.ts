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
 * 表の列の数の見積もり：行ごとに、行のセルの数と、上の行から縦に結合したセル（rowspan）の数を足した値の最大値。
 * 表の担当への約束：すべての行に列にまたがるセルがある表では列の数より小さくなり、colspan を拒みうる。
 * そういう表を HTML の表にするときは、この見積もりを列の数の決め方に合わせて直す。
 */
function maxCellsInRow(table: Element): number {
  let max = 0;
  // 上の行から続く縦の結合の、残りの行の数（行ごとに 1 ずつ減らす）。rowspan の値を確かめる前に呼ばれうるので、
  // 1 以上の整数でない値は 1 とみなす。
  let carried: number[] = [];
  for (const row of table.querySelectorAll('tr')) {
    const cells = [...row.querySelectorAll(':scope > td, :scope > th')];
    max = Math.max(max, cells.length + carried.length);
    carried = carried.map((n) => n - 1).filter((n) => n > 0);
    for (const c of cells) {
      const rows = Number(c.getAttribute('rowspan') ?? '1');
      if (Number.isInteger(rows) && rows > 1) carried.push(rows - 1);
    }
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
    if ((attr.name === 'colspan' || attr.name === 'rowspan') && tag !== 'td' && tag !== 'th') {
      return false;
    }
    if (attr.name === 'colspan') {
      const table = el.closest('table');
      if (table === null || Number(attr.value) > maxCellsInRow(table)) return false;
    }
    if (attr.name === 'rowspan') {
      // 縦の結合は、セルの行から、その行のある thead か tbody の最後の行までに収める。
      const row = el.closest('tr');
      const section = row?.parentElement;
      if (row === null || row === undefined || section === null || section === undefined) {
        return false;
      }
      const rows = [...section.children].filter((c) => c.localName === 'tr');
      if (Number(attr.value) > rows.length - rows.indexOf(row)) return false;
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
