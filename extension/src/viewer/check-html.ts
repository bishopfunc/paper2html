// コアの html を <template> に入れて読み、すべての要素と属性が許可リストの中にあることを確かめる
// （設計書 5 章「HTML のエスケープと許可するタグ」。コアのエスケープに誤りがあっても viewer で止める多層の防御）。
// 検査の本体は、GitHub Pages の reader と共有するため shared/dom/html-check.ts に置く（ADR-0008「reader での検査」）。

import { checkAllowedHtml } from '../shared/dom/html-check.ts';

/**
 * html を確かめ、通れば差し込める DocumentFragment を返す。許可リストの外のものがあれば null。
 * template の中身は不活性なので、確かめる前にスクリプトが動くことはない。
 */
export function checkHtml(html: string, doc: Document): DocumentFragment | null {
  return checkAllowedHtml(html, doc);
}
