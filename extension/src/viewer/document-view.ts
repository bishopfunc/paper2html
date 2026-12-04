// ConvertOutput から、差し込む本文と目次を組み立てる（設計書 5 章「HTML のエスケープと許可するタグ」、
// 7 章「KaTeX での描画とコピー」、9 章「表示の状態」）。
// 本文は html を許可リストで確かめ、数式を描き、図の枠を整えてから、まだ文書に入れていない DocumentFragment で返す。

import type { ConvertOutput, TocOutput } from '../shared/convert.ts';
import { SECTION_ID } from '../shared/html-allowlist.ts';
import { checkHtml } from './check-html.ts';
import { collectTargets, type RegionTarget } from './regions.ts';
import { renderMath } from './render-math.ts';

export interface Article {
  fragment: DocumentFragment;
  /** 画面に近づいたら描く図、画像にする表と数式。 */
  targets: RegionTarget[];
}

/**
 * 本文を組み立てる。html が許可リストを通らなければ null（13 章「WASM の読み込みか実行の失敗」にする）。
 * @param onCopy 「TeX をコピー」が押されたときに呼ぶ関数。
 */
export function buildArticle(
  output: ConvertOutput,
  doc: Document,
  onCopy: (tex: string, button: HTMLButtonElement) => void,
): Article | null {
  const fragment = checkHtml(output.html, doc);
  if (fragment === null) return null;
  const { failed } = renderMath(fragment, output.math, onCopy);
  const targets = collectTargets(fragment, output, failed);
  return { fragment, targets };
}

/** 目次の深さ（1〜3）。範囲の外は近いほうにそろえる。 */
export function tocLevel(level: number): number {
  return Number.isInteger(level) ? Math.min(3, Math.max(1, level)) : 1;
}

/**
 * 目次の一覧を作る。項目がなければ null。
 * ID は ^sec-[a-z0-9-]+$ に合うものだけを使い、見出しは textContent で入れる（設計書 5 章）。
 */
export function buildToc(toc: readonly TocOutput[], doc: Document): HTMLOListElement | null {
  const list = doc.createElement('ol');
  list.className = 'toc-list';
  for (const entry of toc) {
    if (!SECTION_ID.test(entry.id)) continue;
    const item = doc.createElement('li');
    item.className = `toc-item toc-level-${String(tocLevel(entry.level))}`;
    const link = doc.createElement('a');
    link.className = 'toc-link';
    link.href = `#${entry.id}`;
    if (entry.number !== '') {
      const number = doc.createElement('span');
      number.className = 'toc-number';
      number.textContent = entry.number;
      link.append(number, ' ');
    }
    link.append(entry.text);
    item.append(link);
    list.append(item);
  }
  return list.childElementCount === 0 ? null : list;
}
