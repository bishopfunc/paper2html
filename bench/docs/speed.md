# bench

変換の時間を、拡張を読み込んだ Chromium の viewer で測る。
何を測るかは設計書 14 章「速さ」が決める。
表示が元の PDF とどれだけ同じに見えるかを採点する見た目のベンチマーク（`npm run bench:quality`）は [quality.md](quality.md) に書く。

```sh
npm run bench                                   # fixtures/pdf/ の各 PDF を測る
npm run bench -- --runs 10                      # 1 つの PDF を開く回数を変える（既定は 5 回、1〜50）
npm run bench -- ~/papers/Kim18a.pdf            # 手元の PDF も測る（コミットしない第三者の論文など）
npm run bench -- --out outputs/speed/cases      # 結果の表（speed.md）と speed.json も書く
npm run bench -- --papers --out outputs/speed/papers  # bench/speed/papers.json の論文だけを測り、論文ごとの総合と内訳を書く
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

## 論文ごとの総合

`--papers` を渡すと、fixtures/pdf/ の PDF の代わりに、[bench/speed/papers.json](../speed/papers.json) の論文だけを測る。
論文は題名、ファイル名、sha256 で固定し、リポジトリの外の `~/.cache/paper2html/papers/` に置く（環境変数 `PDF2HTML_PAPERS_DIR` で変えられる）。
今は次の 2 本を測る（2026-12-06）。

| 論文 | リンク | 取り方 |
|---|---|---|
| StrokeStyles: Stroke-based Segmentation and Stylization of Fonts（ACM TOG 2022） | https://doi.org/10.1145/3505246 | 出版社の PDF なので URL から取得せず、非公開のリポジトリ `bishopfunc/paper2html-papers` から取得する |
| Attention Is All You Need（arXiv 1706.03762v7） | https://arxiv.org/abs/1706.03762v7 | arXiv の URL から取得し、取れなければ非公開のリポジトリから取得する（見た目のベンチマークと同じ PDF） |

キャッシュにない PDF の取得は `bench/shared/pinned-pdf.ts` が受け持ち、非公開のリポジトリからは `gh` の login で取得する（ADR-0018）。
リポジトリを読めない人は、手元の PDF をキャッシュに置く。
どこから取得しても、PDF の sha256 が papers.json の値と合わなければ止まる。
表には、論文ごとに総合（`pdf2html:after-fetch`、1 秒の目標と比べる）と、段階ごとの中央値を出す。
段階ごとの値は起点が違い、足しても総合にならない。
開いてから表示まで（`pdf2html:convert`）と取得（`pdf2html:fetch`）は viewer を開いたときから、抽出（`pdf2html:extract`）と reader に渡す文書まで（`pdf2html:reader-document`）は取得し終えたときから、図の描画（`pdf2html:render-all`）は描き始めたときから測る。

2026-12-06 に MacBook Air（Apple M5、24 GB）で 5 回ずつ測ると、総合の中央値は StrokeStyles が 403.4 ms、Attention が 169.8 ms で、どちらも目標以内だった。

CI の作者の Mac のランナーは、論文ごとの総合を `outputs/speed/papers/` に、fixtures の個別ケースを `outputs/speed/cases/` に分けて書く（[quality.md](quality.md)「CI」）。

| ファイル | 役割 |
|---|---|
| [speed/papers.json](../speed/papers.json) | `--papers` で測る論文の題名、ファイル名、sha256、取得の URL、論文のリンク |
| [speed/pinned-pdf.test.ts](../speed/pinned-pdf.test.ts) | 固定した論文の設定（ファイル名、sha256、URL、リポジトリの名前、キャッシュの場所）の検査の単体テスト |
| [shared/pinned-pdf.ts](../shared/pinned-pdf.ts) | sha256 で固定した論文の PDF を、キャッシュに用意する（速さと見た目のベンチマークが共通に使う） |
| [speed/run.ts](../speed/run.ts) | `npm run bench` の入口。引数を確かめ、機種と日付を出し、Playwright を起こす |
| [speed/options.ts](../speed/options.ts) | 引数の検査、入口から bench へ渡す環境変数の形、中央値 |
| [speed/options.test.ts](../speed/options.test.ts) | 引数と環境変数の検査の単体テスト（`npm run check` の Vitest が流す） |
| [speed/convert.bench.ts](../speed/convert.bench.ts) | 各 PDF を開いて時間を読み、目標と比べる |
| [speed/playwright.config.ts](../speed/playwright.config.ts) | bench の Playwright の設定（並列にしない） |
