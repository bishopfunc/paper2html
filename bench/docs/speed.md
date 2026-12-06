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
- viewer の読み込みの開始から、取得を含めて本文と数式を表示し終え、図と画像にする表と数式をすべて描き終えるまで（`pdf2html:complete`）の中央値が 1000 ms を超えた PDF があれば失敗する（ADR-0020、ADR-0024）。
  1 秒の目標はアイコンを押した時点から数えるが、`fixtures/pdf/` の PDF は viewer を直接開くので、押した時刻がない。
  押してからの時間（`pdf2html:complete-since-click`）は、下の「論文ごとの総合」で測る。
- 本文と数式の表示まで（`pdf2html:convert`）、図と画像にする数式をすべて描く時間（`pdf2html:render-all`）、取得を終えてから reader に渡す文書ができるまで（`pdf2html:reader-document`）も出す（ADR-0011）。
  取得を終えてから抽出を終えるまで（`pdf2html:extract`。ADR-0011 のページごとの抽出の並列）も出す。
  この 4 つは 1 秒の目標と比べない。
- bench の画面の `devicePixelRatio` は 1 で、Retina の画面より描く画素数が少ないので、図の描画の時間は短く出る。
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
`--papers` は、利用者が論文をタブで開いてアイコンを押す場面を再現して測る（ADR-0020、ADR-0021。手順の正本は設計書 14 章「速さ」）。

- `run.ts` が `dist/` を一時ディレクトリに写し、その manifest に論文のオリジンだけのホストの権限を足す。
  Playwright ではアイコンを押せず `activeTab` を与えられないので、タブに関数を入れることを許すホストの権限で代える。
  `dist/` そのものは書き換えず、写しは終わったら消す。
- 論文の URL をタブで開く。
  Chrome が本物の回線から取得して PDF ビューアで表示するが、この時間は数えない（利用者が論文を開いていた状態にあたる）。
- service worker の中で、アイコンを押したときと同じく `openerTabId` と `clicked`（`Date.now()`）を付けて viewer のタブを作る。
  viewer はまず論文のタブの中で PDF を読み、読めなければ viewer から取得し直す（設計書 7 章「ワンクリック変換」の 4）。
- この bench では、外への要求を Playwright の route で受けない（`e2e/fixtures.ts` の `routeRequests: false`）。
  route を使うと Playwright が HTTP のキャッシュを使わなくなり、Chrome の PDF ビューアの `chrome://resources` の読み込みも止めてしまうため（Playwright 1.65.2、2026-12-06 の実測）。
  名前の解決は 127.0.0.1 と論文のホスト（`realUrlHosts`）のほかを失敗させるので、ほかの外への要求は届かない。

タブの中で読めずに viewer から取得し直すと、取得の時間は回線しだいで大きく揺れる（Goldsmiths の 6.8 MB を curl で取ると、2026-12-06 の同じ日に 1.3〜5.2 秒）ので、`--papers` は目標を超えても失敗させず、表に「超過」と出す。
表には、論文ごとに総合（押してから、本文と数式を表示し終え、図と画像にする表と数式をすべて描き終えるまで、`pdf2html:complete-since-click`。1 秒の目標と比べる）、取得元（`pdf2html:fetch-source`。`tab` はタブの中、`network` は viewer から）、段階ごとの中央値を出す。
段階は押してから viewer まで（`pdf2html:click-to-viewer`）、起動（`pdf2html:boot`）、取得（`pdf2html:download`）、抽出（`pdf2html:extract`）、WASM の待ち（`pdf2html:wasm-wait`）、変換（`pdf2html:core`）、組み立て（`pdf2html:build`）、描画（`pdf2html:paint`）の順に続くので、足すと本文の表示まで（`pdf2html:since-click`）になる。
図の描画（`pdf2html:render-all`）は本文の最初の描画を待たずに始めるので、総合は、本文の表示までと図の描画の終わりの遅いほうになる（ADR-0024）。

2026-12-06 に MacBook Air（Apple M5、24 GB）、Chromium 159、家庭の回線で、3 回ずつ測った中央値は次のとおりだった。

| 論文 | 総合 | 取得元 | 押してから viewer まで | 起動 | 取得 | 抽出 | WASM の待ち | 変換 | 組み立て | 描画 | 図の描画（目標の外） |
|---|---:|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| Attention Is All You Need | 281.4 ms | tab | 1.9 | 23.8 | 56.1 | 145.0 | 0.0 | 27.1 | 10.5 | 16.9 | 194.5 |
| StrokeStyles（著者版） | 858.8 ms | tab | 1.0 | 18.9 | 145.9 | 438.4 | 0.0 | 142.1 | 22.9 | 27.6 | 1876.4 |

どちらも 1 秒に収まった。
同じ日の変更前（viewer が本物の URL から取得し直す流れ、PR #54 の bench）では、総合が Attention で 950.2 ms（うち取得 738.2 ms）、StrokeStyles で 3994.9 ms（うち取得 3332.5 ms）だった。
残りの段階でいちばん長いのは StrokeStyles の抽出である。
本物の Chrome で、本物のアイコンの操作（`activeTab` だけ）でタブの中で読めることは、まだ確かめていない（設計書 15 章 U20）。
ACM の出版版で測ったときの点とは別の PDF なので比べない（ADR-0019）。

2026-12-07 に、総合を図の描画まで含めた時間にした（ADR-0024）。
同じマシンで別の作業が走って負荷が揺れたので、変更の前後のビルドを交互に 3 巡、5 回ずつ測り、負荷のいちばん低かった 1 巡目の中央値を示す（MacBook Air の Apple M5、Chromium 159、家庭の回線）。
変更前は図の描画を本文の表示のあとに始めていたので、変更前の総合は本文の表示までと図の描画を足した値である。

| 論文 | 変更前の総合 | 変更前の本文の表示まで | 変更前の図の描画 | 変更後の総合 | 変更後の本文の表示まで | 変更後の図の描画 |
|---|---:|---:|---:|---:|---:|---:|
| Attention Is All You Need | 432.6 ms | 261.7 | 170.9 | 405.4 ms | 266.4 | 160.1 |
| StrokeStyles（著者版） | 2854.6 ms | 869.6 | 1985.0 | 1210.9 ms | 744.8 | 493.9 |

StrokeStyles は 1 秒を超える。
変えたことごとの効きと、残りの案は設計書 15 章 U4 に書いた。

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
