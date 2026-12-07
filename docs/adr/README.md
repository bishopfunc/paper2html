# ADR

ADR（Architecture Decision Record）には、決めたことと、その理由と、採らなかった案を残す。
今の仕様は設計書に書き、ADR には「なぜそう決めたか」を書く。
仕様は後から変わっても、決めたときの理由と捨てた案は、同じ議論を繰り返さないために残しておく必要があるため。

## ADR を書くとき

次のどれかに当たるときに書く。

- 外から見える振る舞い、データの形式、保存の場所を決める、または変える。
- 依存（ライブラリ、外部サービス、実行環境）を足す、または替える。
- セキュリティの境界（何を信用するか、権限の範囲）を決める、または変える。
- 2 つ以上の案を比べて、1 つを選んだ。
- 本物で測った結果を受けて、前の決定を変える。

迷ったら書く。
書かなかった決定は、後からコードを読んでも理由が分からないため。

## 書き方

1. [0000-template.md](0000-template.md) を写し、`NNNN-<英語のスラッグ>.md` の名前で保存する。
   番号は 4 桁の連番で、欠番を作らない。
2. タイトルは、決めたことを 1 文で書く（「同期は、片方で丸ごと上書きする」）。
   見出しに結論を書かないという [writing.md](../dev/writing.md) の決まりの例外で、一覧の表から決定を読めるようにするため。
3. 各節を書く。
   - **背景**：何が問題だったかを、実際に起きたことか測った事実で書く。
     測った事実には日付を付け、推測と分ける。
   - **決定**：決めたことを書く。
     決定がいくつかに分かれるなら、箇条書きの先頭に太字の見出しを付ける。
   - **結果**：決定で何がよくなり、何を受け入れるかを書く。
     増える呼び出し、残る隙間、既知の制限も書く。
   - **検討した代替案**：案ごとに、採らなかった理由を書く。
4. 下の一覧の表に 1 行足す。
5. 設計書を直したなら、改訂履歴の内容に ADR の番号を書く。

## 前の ADR を変えるとき

- 前の ADR の本文を書き換えない。
  新しい ADR を書き、状態に「承認（ADR-00xx を置き換える）」か「承認（ADR-00xx を補う）」と書く。
- 置き換えられた ADR の状態を「置き換え（ADR-00yy）」に直し、一覧の表も直す。
  状態の行と表だけは、前の ADR でも書き換えてよい。
- 前の ADR に後から事実を足すだけのときは、該当の箇所に「追記（YYYY-MM-DD）：」として足し、関係する ADR へリンクする。

## 状態

| 状態 | 意味 |
|---|---|
| 提案 | 書いたが、まだ決めていない |
| 承認 | 決めた。補う、置き換える ADR があれば括弧に書く |
| 置き換え（ADR-NNNN） | 別の ADR に置き換えられた |
| 廃止 | 対象の機能をなくした |

## 一覧

| # | タイトル | 状態 |
|---|---|---|
| [0001](0001-convert-in-browser-only.md) | 変換はブラウザの中だけで行い、PDF を外に送らない | 承認（ADR-0008、ADR-0015 が補う） |
| [0002](0002-pdfjs-extract-rust-layout.md) | PDF の読み込みは pdf.js が、段組みの解析から HTML の組み立てまでは Rust/WASM が受け持つ | 承認 |
| [0003](0003-toolbar-action-and-minimal-permissions.md) | ツールバーのアイコンを起点にし、Chrome Web Store に出せる最小の権限にする | 承認（ADR-0007 が補う） |
| [0004](0004-math-to-tex-with-katex.md) | 数式は字形の位置とフォントから TeX を組み立て、KaTeX で描く | 承認 |
| [0005](0005-image-size-optimization.md) | 画像は表示の大きさに合わせて縮め、WebP にして埋め込む | 承認（devicePixelRatio が 2 より小さい画面での幅を ADR-0027 が置き換える） |
| [0006](0006-verifiable-core-with-h5i.md) | Rust のコアを Aeneas が扱える書き方にし、h5i で性質を証明する | 提案 |
| [0007](0007-file-urls-via-optional-permission.md) | file:// の PDF は、optional_host_permissions の file:///* を viewer のボタンで求めてから読む | 承認（ADR-0003 を補う） |
| [0008](0008-reader-page-on-github-pages.md) | 変換した論文を、GitHub Pages の表示用のページにブラウザの中で渡して開けるようにする | 承認（ADR-0001 を補う。起点を ADR-0009 が、URL を ADR-0012 が置き換える） |
| [0009](0009-open-reader-automatically.md) | 変換を終えたら、ボタンを押さなくても GitHub Pages の reader を自動で開く | 承認（ADR-0008 の「渡し方」の起点を置き換える。viewer のタブを残す決定を ADR-0010 が置き換える） |
| [0010](0010-close-viewer-after-reader-shows.md) | reader が論文を表示したら、viewer のタブを自分で閉じる | 承認（ADR-0009 の viewer のタブを残す決定を置き換える） |
| [0011](0011-parallel-workers.md) | 図の描画とページの抽出を、複数の抽出 Worker で並列にする | 承認 |
| [0012](0012-rename-repository-paper2html.md) | リポジトリ名を paper2html にし、reader の URL を https://bishopfunc.github.io/paper2html/reader/ にする | 承認（ADR-0008 の reader の URL を置き換える） |
| [0013](0013-sizes-like-pdf-at-125-percent.md) | 本文、図、表、数式、キャプションを、Chrome で PDF を 125% で見たときの大きさにする | 承認（倍率を ADR-0014 が置き換える） |
| [0014](0014-sizes-like-pdf-at-150-percent.md) | 本文、図、表、数式、キャプションの基準の倍率を、PDF を 150% で見たときにする | 承認（倍率を ADR-0023 が置き換える） |
| [0015](0015-search-reference-on-google-scholar.md) | 参考文献のカードから、利用者が押したときだけ、項目の文で Google Scholar を検索する | 承認（ADR-0001 を補う） |
| [0016](0016-quality-benchmark.md) | 見た目の忠実さを、実在の論文の切り抜きと viewer の表示をケースごとに並べ、ルールの点と VLM の点で採点して測る | 承認（PDF を描く dpi を ADR-0023 が置き換え、図の比べ方を ADR-0026 が補う） |
| [0017](0017-speed-per-paper-and-papers-cache.md) | 変換の速さは実在の論文 2 本の 1 本ごとの総合で示し、論文の PDF はリポジトリの外のキャッシュに置く | 承認（ADR-0016 の PDF の置き場を置き換える） |
| [0018](0018-papers-in-private-repo.md) | ベンチマークの論文の PDF を非公開のリポジトリに置き、キャッシュにないときはそこから取得する | 置き換え（ADR-0019） |
| [0019](0019-papers-from-public-urls.md) | ベンチマークの論文の PDF は公開の URL からだけ取得し、非公開のリポジトリを使わない | 承認（ADR-0018 を置き換える） |
| [0020](0020-one-second-from-icon-click.md) | 1 秒の目標を、アイコンを押してから本文と数式を表示し終えるまでにし、PDF の実 URL からの取得を含める | 承認 |
| [0021](0021-fetch-pdf-in-clicked-tab.md) | アイコンを押したタブの中で PDF を取得するため、`scripting` の権限を足す | 承認（ADR-0003 の権限に `scripting` を足す） |
| [0022](0022-extract-work-stealing.md) | ページごとの抽出で、手の空いた Worker がほかの Worker のまだ始めていないページを引き取る | 承認（ADR-0011 のかたまりの割り振りに足す） |
| [0023](0023-sizes-like-pdf-at-125-percent-again.md) | 本文、図、表、数式、キャプションの基準の倍率を、PDF を 125% で見たときに戻す | 承認（ADR-0014 の倍率を置き換える） |
| [0024](0024-table-rubric-caption-order-and-group-rows.md) | HTML の表のルールの採点で、キャプションを PDF の位置に置き、左端の列だけが空の行を表の行に数える | 承認（ADR-0016 の rubric を版 3 にする） |
| [0025](0025-math-shape-by-local-tiles.md) | 別行数式の形の点を、区画ごとにずらして比べる形にし、式の番号を語の位置で除く | 提案（ADR-0016 の `math` の採点を変える） |
| [0026](0026-raster-ssim-same-scale.md) | 見た目のベンチマークの図の `ssim` は、外接矩形の比で伸ばす場合と等倍の場合の大きいほうをとる | 承認（ADR-0016 の図の比べ方を補う） |
| [0027](0027-render-figures-at-least-2x.md) | 図と画像にする表と数式は、devicePixelRatio が 2 より小さい画面でも表示の幅の 2 倍の画素数で描く | 承認（ADR-0005 のラスター画像の幅を置き換える） |
| [0028](0028-vlm-ignores-generated-reference-labels.md) | 見た目のベンチマークの VLM は、参考文献の項目の先頭の作ったラベルを減点しない | 承認（ADR-0016 の VLM の採点を補う） |

新しい ADR は [0000-template.md](0000-template.md) を写して作る。
