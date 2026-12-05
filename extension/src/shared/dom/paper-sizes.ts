// 決めた字の大きさを、本文の列の CSS 変数にする（設計書 9 章「字と図の大きさ」、ADR-0013）。viewer と reader が使う。
// viewer.css は、本文、キャプション、HTML の表の字と、画像にするインライン数式の枠を、この変数から決める。

import type { PaperSizes } from '../paper-sizes.ts';

export function applyPaperSizes(el: HTMLElement, sizes: PaperSizes): void {
  el.style.setProperty('--paper-font-size', `${String(sizes.body)}px`);
  el.style.setProperty('--paper-caption-ratio', String(sizes.caption));
  el.style.setProperty('--paper-table-ratio', String(sizes.table));
}
