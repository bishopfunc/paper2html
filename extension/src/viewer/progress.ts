// 変換の進み具合を、段階と段階の中の割合から全体の百分率（0〜100 の整数）にする（設計書 9 章「変換中の状態」）。
// 画面に依らない計算だけを置き、main.ts が #viewer-progress に反映する。

/** 変換の段階。main.ts の状態の文言の 4 つと、終わり。 */
export type ConversionStage = 'fetch' | 'extract' | 'convert' | 'math' | 'done';

/**
 * 段階ごとの百分率の範囲 [始まり, 終わり]。
 * 取得は通信の速さで、抽出はページの数で時間が大きく変わり、組み立てと数式の描画は短いので、前の 2 つに幅を多く割り当てる。
 */
const STAGE_RANGE: Readonly<Record<ConversionStage, readonly [number, number]>> = {
  fetch: [0, 30],
  extract: [30, 85],
  convert: [85, 95],
  math: [95, 100],
  done: [100, 100],
};

/**
 * 段階と段階の中の割合から、全体の百分率を求める。
 * 取得で割合が分からない（全体のバイト数が分からない）ときは null（進み具合の分からない表示にする）。
 * ほかの段階で割合がなければ、その段階の始まりにする。割合は 0〜1 に収める。
 */
export function stagePercent(stage: ConversionStage, fraction?: number | null): number | null {
  const [start, end] = STAGE_RANGE[stage];
  if (fraction === undefined || fraction === null) return stage === 'fetch' ? null : start;
  const f = Number.isFinite(fraction) ? Math.min(Math.max(fraction, 0), 1) : 0;
  return Math.round(start + (end - start) * f);
}

/** 変換の進み具合。百分率は減らさない（段階の入り直しや、遅れて届いた途中経過で棒が戻らないようにする）。 */
export class ConversionProgress {
  private percent = 0;
  /** 一度でも割合の分かる値を設定したか。 */
  private determinate = false;

  /** 段階と段階の中の割合を設定し、そのあとの値を返す。 */
  set(stage: ConversionStage, fraction?: number | null): number | null {
    const next = stagePercent(stage, fraction);
    // 一度でも割合の分かる表示にしたら、分からない表示（null）には戻さない。
    if (next !== null) {
      this.determinate = true;
      this.percent = Math.max(this.percent, next);
    }
    return this.value();
  }

  /** 全体の百分率（0〜100 の整数）。進み具合が分からないときは null。 */
  value(): number | null {
    return this.determinate ? this.percent : null;
  }
}
