// 数式を KaTeX で描き、別行数式に「TeX をコピー」を足す（設計書 7 章「KaTeX での描画とコピー」、ADR-0004）。
// 描くのは、html を確かめたあと、viewer の文書に差し込む前の DocumentFragment の中にする。
// katex.renderToString の結果を innerHTML に入れる書き方はしない（docs/dev/security.md「読み込む PDF の中身」）。

import katex from 'katex';
import type { MathOutput } from '../shared/convert.ts';
import { createCopyTexButton } from '../shared/dom/copy-tex.ts';

export { COPY_TEX_LABEL } from '../shared/dom/copy-tex.ts';

/** KaTeX の設定（ADR-0004、設計書 7 章）。macros は数式ごとに新しいオブジェクトを渡す。 */
export function katexOptions(display: boolean): katex.KatexOptions {
  return {
    displayMode: display,
    output: 'htmlAndMathml',
    throwOnError: true,
    trust: false,
    strict: 'error',
    maxSize: 10,
    maxExpand: 1000,
    macros: {},
  };
}

/** 本文のフォントサイズを 1000 とした整数を、本文の字の大きさを 1 とした値に直す係数（設計書 5 章「変換の出力」の math）。 */
const EM_PER_UNIT = 1 / 1000;

/**
 * 本文の字の大きさを 1 とした値を CSS の長さにする。
 * 周りの字（キャプションや表では本文より小さい）ではなく、本文の字の大きさ（shared/dom/paper-sizes.ts の
 * --paper-font-size）を基準にする（設計書 7 章「KaTeX での描画とコピー」）。変数がなければ周りの字の大きさにする。
 */
function bodyLength(v: number): string {
  return `calc(var(--paper-font-size, 1em) * ${String(v)})`;
}

/**
 * 画像にする数式の枠の大きさを決める（設計書 7 章「KaTeX での描画とコピー」）。
 * インライン数式は inline-block にして幅と高さを本文の字の大きさを基準に決め、範囲の下端からベースラインまでの高さだけ下げる。
 * 別行数式は幅を同じく決め、列より広ければ縦横の比を保って縮める。
 * 空の要素のままでは幅と高さが 0 になり、本文のベースラインにもそろわないため。
 */
export function sizeMathFrame(el: HTMLElement, item: MathOutput): void {
  el.classList.add('math-frame');
  // 幅か高さが 0 以下なら、範囲の縦横の比で高さ 1em の枠にする（片方だけ使うと縦横の比が崩れるため）。
  const sized = item.width > 0 && item.height > 0;
  const ratio = item.w > 0 && item.h > 0 ? item.w / item.h : 1;
  const width = sized ? item.width * EM_PER_UNIT : ratio;
  const height = sized ? item.height * EM_PER_UNIT : 1;
  el.style.width = bodyLength(width);
  if (item.display) {
    el.style.aspectRatio = `${String(width)} / ${String(height)}`;
  } else {
    el.style.height = bodyLength(height);
    el.style.verticalAlign = bodyLength(-Math.max(0, item.depth) * EM_PER_UNIT);
  }
}

/** 描いた結果。failed は TeX がないか KaTeX が例外を投げた数式の番号（画像にするもの）。 */
export interface MathRenderResult {
  failed: number[];
}

/**
 * fragment の中の [data-math] の要素に数式を描く。
 * @param onCopy 「TeX をコピー」が押されたときに呼ぶ関数。
 */
export function renderMath(
  fragment: DocumentFragment,
  math: readonly MathOutput[],
  onCopy: (tex: string, button: HTMLButtonElement) => void,
): MathRenderResult {
  const failed: number[] = [];
  for (const el of fragment.querySelectorAll<HTMLElement>('[data-math]')) {
    const index = Number(el.dataset['math']);
    const item = math[index];
    if (item === undefined) continue;
    const tex = item.tex;
    if (tex === null) {
      sizeMathFrame(el, item);
      failed.push(index);
      continue;
    }
    try {
      katex.render(tex, el, katexOptions(item.display));
    } catch {
      // 1 つの数式の失敗で変換を止めず、その数式だけ画像にする（設計書 13 章）。
      el.replaceChildren();
      sizeMathFrame(el, item);
      failed.push(index);
      continue;
    }
    if (item.display) el.after(createCopyTexButton(el.ownerDocument, tex, onCopy));
  }
  return { failed };
}
