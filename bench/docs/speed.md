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
- viewer の読み込みの開始から、取得を含めて本文と数式を表示し終えるまで（`pdf2html:convert`）の中央値が 1000 ms を超えた PDF があれば失敗する（ADR-0020）。
  1 秒の目標はアイコンを押した時点から数えるが、Playwright ではアイコンを押せないので、押してから viewer の読み込みまでは本物の Chrome で手で確かめる（`pdf2html:click-to-viewer`、`pdf2html:since-click`）。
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

| 論文 | リンク（取得の URL） |
|---|---|
| StrokeStyles: Stroke-based Segmentation and Stylization of Fonts（ACM TOG 2022、著者版、20 ページ） | https://research.gold.ac.uk/id/eprint/31944/1/strokestyles-opt.pdf |
| Attention Is All You Need（arXiv 1706.03762v7、見た目のベンチマークと同じ PDF） | https://arxiv.org/abs/1706.03762v7（取得は https://arxiv.org/pdf/1706.03762v7） |

キャッシュにない PDF は、公開の URL から取得する（`bench/shared/pinned-pdf.ts`、ADR-0019）。
どちらの PDF も公開元が再配布を認めていない（Goldsmiths は「Not for redistribution」、arXiv は配布の権利を arXiv にだけ与える）ので、このリポジトリにはコミットしない。
URL に届かないときは、手元の PDF をキャッシュに置く。
PDF の sha256 が papers.json の値と合わなければ止まる。
`--papers` は、論文を本物の URL から取得する（ADR-0020）。
bench は viewer の要求を Playwright の `page.route` で受け、`route.fetch` で本物の回線から取りに行き、`Access-Control-Allow-Origin: *` を足して返す。
本番では、アイコンを押したときの `activeTab` がこの許可にあたる（Goldsmiths は CORS の許可を返さない）。
ブラウザのキャッシュは通らないので、毎回、回線から取得し直す時間を測る。
取得の時間は回線しだいで大きく揺れる（Goldsmiths の 6.8 MB を curl で取ると、2026-12-06 の同じ日に 1.3〜5.2 秒）ので、`--papers` は目標を超えても失敗させず、表に「超過」と出す。
表には、論文ごとに総合（`pdf2html:convert`、1 秒の目標と比べる）と、段階ごとの中央値を出す。
段階は起動（`pdf2html:boot`）、取得（`pdf2html:download`）、抽出（`pdf2html:extract`）、WASM の待ち（`pdf2html:wasm-wait`）、変換（`pdf2html:core`）、組み立て（`pdf2html:build`）、描画（`pdf2html:paint`）の順に続くので、足すと総合になる。
図の描画（`pdf2html:render-all`）は 1 秒の目標の外なので、表の後ろに参考として出す。

2026-12-06 に MacBook Air（Apple M5、24 GB）で、本物の URL から 3 回ずつ取得して測った中央値は次のとおりだった（家庭の回線）。

| 論文 | 総合 | 起動 | 取得 | 抽出 | WASM の待ち | 変換 | 組み立て | 描画 | 図の描画（目標の外） |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| Attention Is All You Need | 950.2 ms | 43.9 | 738.2 | 148.7 | 0.1 | 26.8 | 10.4 | 16.6 | 231.8 |
| StrokeStyles（著者版） | 3994.9 ms | 59.8 | 3332.5 | 415.0 | 0.0 | 139.4 | 21.7 | 26.5 | 1717.7 |

どちらも取得がいちばん長く、StrokeStyles は取得だけで 1 秒を超える。
Chrome がタブで取得した PDF を拡張のページは使い回せない（設計書 15 章 U20）ので、取得の時間を縮めるには、アイコンを押したタブの中で取得する必要がある。
ACM の出版版で測ったときの点とは別の PDF なので比べない（ADR-0019）。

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
