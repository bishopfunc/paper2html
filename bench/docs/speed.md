# bench

変換の時間を、拡張を読み込んだ Chromium の viewer で測る。
何を測るかは設計書 14 章「速さ」が決める。
表示が元の PDF とどれだけ同じに見えるかを採点する見た目のベンチマーク（`npm run bench:quality`）は [quality.md](quality.md) に書く。

```sh
npm run bench                                   # fixtures/pdf/ の各 PDF を測る
npm run bench -- --runs 10                      # 1 つの PDF を開く回数を変える（既定は 5 回、1〜50）
npm run bench -- ~/papers/Kim18a.pdf            # 手元の PDF も測る（コミットしない第三者の論文など）
npm run bench -- --out outputs/speed            # 結果の表（speed.md）と speed.json も書く
```

- 最初に、日付、機種、Node の版、測り方を出す。
  各 PDF の行には Chromium の版、1 回ごとの時間、中央値、最小、最大、1 回目、viewer が記録したほかの measure の中央値を出す。
- 取得を終えてから本文と数式を表示し終えるまで（`pdf2html:after-fetch`）の中央値が 1000 ms を超えた PDF があれば失敗する。
- reader に渡す前に図と画像にする数式をすべて描く時間（`pdf2html:render-all`）と、取得を終えてから reader に渡す文書ができるまで（`pdf2html:reader-document`）も出す（ADR-0011）。
  取得を終えてから抽出を終えるまで（`pdf2html:extract`。ADR-0011 のページごとの抽出の並列）も出す。
  この 3 つは 1 秒の目標と比べない。
  1 回ごとに、変換を終えて reader に渡す文書ができるまで待つ。
- 手元の PDF は、パスが普通のファイルで、100 MB 以下で、先頭の 1024 バイトに `%PDF-` を含むときだけ受け付ける。
  ローカルの HTTP サーバーは、ファイル名ではなく `local-<番号>.pdf` のパスで配る。
- `--out <ディレクトリ>` を渡すと、PDF ごとの結果を `results/` に、まとめた表を `speed.md` に、機種と日付と結果を `speed.json` に書く。
  目標を超えた PDF があって失敗したときも、書けた結果はまとめる。
  見た目のベンチマークの報告（`report.ts --speed`）と、CI の PR のコメントがこれを使う（[quality.md](quality.md)「CI」）。
- 結果は、機種と日付とともに PR の本文に書く（[docs/dev/testing.md](../../docs/dev/testing.md)「変更の種類ごとに足すテスト」）。

| ファイル | 役割 |
|---|---|
| [speed/run.ts](../speed/run.ts) | `npm run bench` の入口。引数を確かめ、機種と日付を出し、Playwright を起こす |
| [speed/options.ts](../speed/options.ts) | 引数の検査、入口から bench へ渡す環境変数の形、中央値 |
| [speed/options.test.ts](../speed/options.test.ts) | 引数と環境変数の検査の単体テスト（`npm run check` の Vitest が流す） |
| [speed/convert.bench.ts](../speed/convert.bench.ts) | 各 PDF を開いて時間を読み、目標と比べる |
| [speed/playwright.config.ts](../speed/playwright.config.ts) | bench の Playwright の設定（並列にしない） |
