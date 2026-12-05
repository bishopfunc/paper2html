// 上限を超えたことを表す例外（設計書 6 章「上限」）。
// 抽出 Worker（extract/）と、viewer でかたまりをつなぐ処理（shared/merge-extracted.ts）の両方が投げるので、shared/ に置く
// （viewer から extract/ を import しないため。AGENTS.md「コード」）。

/** 上限を超えた（抽出 Worker は failed の limit を返し、viewer は 13 章の上限の失敗にする）。 */
export class LimitError extends Error {
  readonly item: string;
  readonly limit: number;
  constructor(item: string, limit: number) {
    // 文言に PDF の中身を入れない（docs/dev/security.md「秘密情報」）。
    super(`上限を超えた: ${item}`);
    this.item = item;
    this.limit = limit;
  }
}
