// コアと viewer の統合のあとに通るべき E2E の一覧（docs/dev/e2e.md「まだ通らない流れ」、docs/dev/testing.md）。
// 値が文字列の機能のテストは、今は通らないことを test.fail で宣言して毎回流す。
// 通るようになると Playwright が「失敗するはずが通った」として落とすので、skip と違って黙って残らない。
// 統合の担当は、機能が main に入ったら、その行の値を false にする（落ちたら、その機能はまだ通らないということ）。
// すべて false になったら、このファイルと expectPending の呼び出しを消してよい。

import { test } from '@playwright/test';

/** 統合を待つ機能。 */
export type Feature = 'headings' | 'readingOrder' | 'math' | 'figures' | 'tables' | 'references';

export const PENDING: Readonly<Record<Feature, string | false>> = {
  /** 題名、著者、見出し、目次（設計書 7 章「目次と見出し」）。 */
  headings: 'コアの見出しと題名の判定（crates/pdf2html-core/src/headings.rs）が仮の実装',
  /** 2 段組みの読み順と段落（設計書 7 章「段組みと読み順の復元」）。 */
  readingOrder: 'コアの段組みと読み順と段落（layout.rs、order.rs、paragraph.rs）が仮の実装',
  /** 数式の KaTeX での描画と「TeX をコピー」（設計書 7 章「数式の TeX 化」）。 */
  math: 'コアの数式の判定と TeX の組み立て（math.rs）が仮の実装',
  /** 図の範囲とキャプション（設計書 7 章「図と画像の最適化」）。 */
  figures: 'コアの図の範囲（figures.rs）が仮の実装',
  /** HTML の表（設計書 7 章「表」）。 */
  tables: 'コアの表の範囲と HTML の表（tables.rs）が仮の実装',
  /** 参考文献と、引用、図、表、数式、節への参照のリンク（設計書 7 章「参考文献と相互参照のリンク」）。 */
  references: 'コアの参考文献と相互参照（refs.rs）が仮の実装',
};

/**
 * 機能 feature がまだ統合されていなければ、このテストは失敗するはずだと宣言する。
 * テストの本体の最初で呼ぶ。
 */
export function expectPending(feature: Feature): void {
  const reason = PENDING[feature];
  test.fail(reason !== false, `統合待ち：${reason === false ? '' : reason}`);
}
