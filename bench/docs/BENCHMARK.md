# 見た目のベンチマーク：attention

実在の論文 1 本を細かいケースに分け、元の PDF と pdf2html で変換した表示（viewer）がどれだけ同じに見えるかを比べるベンチマークである（ADR-0016、設計書 14 章「見た目」）。
この文書では、評価の基準と方法、および各ケースで確認する内容を説明する。

| 知りたいこと | 正本 |
|---|---|
| 実行方法、オプション、出力ファイル | [quality.md](quality.md) |
| 採点式、重み、しきい値、評価の区切り | [RUBRIC.md](RUBRIC.md) |
| 各ケースの PDF 範囲と表示側のロケーター | [quality/benchmarks/attention.json](../quality/benchmarks/attention.json) |
| 評価方法、ケースの意図、基準の点 | この文書 |

式と数値は RUBRIC.md だけに書き、この文書では各指標が何を捉えるためのものかを説明する。
下の「ケース」の表にある ID が attention.json と一致しないと、`benchmark-doc.test.ts` が失敗する。

## ベンチマークの一覧

評価の流れと方法（この文書の「評価の流れ」「評価の方法」）はどのベンチマークにも共通で、論文、ケース、基準の点だけをベンチマークごとの文書に書く。

| 名前（`--benchmark`） | 論文 | 主に確かめること | 文書 |
|---|---|---|---|
| `attention`（既定） | Attention Is All You Need（arXiv 1706.03762v7、1 段組み） | 別行数式とインライン数式、画像にした表、ラスターとベクターの図 | この文書 |
| `llama` | LLaMA: Open and Efficient Foundation Language Models（arXiv 2302.13971v1、2 段組み） | 2 段組みの読み順、段をまたぐ段落と参考文献、段の中の表と図、著者と年の参考文献 | [BENCHMARK-llama.md](BENCHMARK-llama.md) |
| `dpo` | Direct Preference Optimization（arXiv 2305.18290v3、1 段組み） | 大きな別行数式（入れ子の分数、下の括弧）、上付きと下付きの重なったインライン数式、本文が回り込む表と図 | [BENCHMARK-dpo.md](BENCHMARK-dpo.md) |
| `rememsplat` | Feed-Forward Long Sequence Streaming 3D Gaussian Splatting with Token Memory Retrieval（arXiv 2612.17335v1、2 段組み） | 新しい TeX Live の CMEX の ToUnicode（異体字セレクター）、太字のベクトルの添字、行と同じ高さにない式の番号 | [BENCHMARK-rememsplat.md](BENCHMARK-rememsplat.md) |
| `nemotron` | Nemotron-Cascade（arXiv 2512.13607v2、1 段組み、60 ページ） | 刷られた目次のある論文の見出し、cmap パッケージの ToUnicode の数式、場合分け、キャプションのないグラフ、小さい字の大きな表 | [BENCHMARK-nemotron.md](BENCHMARK-nemotron.md) |

llama と dpo は、1 本の論文だけでは捉えられない崩れ方（2 段組み、数式の多さ、回り込み）を捉えるために足した（issue #87）。
rememsplat と nemotron は、[cases/](../../cases/README.md) に記録した崩れを捉えるために足した。
ベンチマークどうしの点は論文が違うので比べず、ベンチマークごとに変更の前後を比べる。

## 目的

変換後の HTML は行の折り返しや段幅が PDF と異なるため、ページ単位で画素を比べても表示が崩れたかどうかは判定できない。
そこで、崩れ方の種類ごとにケースを切り出し、内容に合った方法で採点する。
主な用途は、コアや viewer を変更した際に、どのケースの点が上がり、どれが下がったかを確認することである。

## 基準の論文

- Vaswani ほか「Attention Is All You Need」、arXiv 1706.03762v7（<https://arxiv.org/pdf/1706.03762v7>）。
- 全 15 ページで、次の要素を含む（2026-12-06 に PyMuPDF で確認した）。
  - 文字：題名、8 人の著者欄、概要、節と小節の見出し、本文、箇条書き、脚注、参考文献（40 項目）。
  - 数式：別行数式 5 つ（分数と平方根、2 行の式、入れ子の上付きを含む）と、インライン数式を含む 29 段落。
  - 表：4 つ（Table 1〜4）。
  - 図：5 つ。
    Figure 1 は 1 枚、Figure 2 は 2 枚の埋め込み画像（ラスター）であり、Figure 3〜5 は線と文字による描画（ベクター）である。
- 現在の変換では、Table 1 と Table 4 を HTML の表に、Table 2 と Table 3 を画像に変換する（2026-12-06）。
  これは論文の性質ではなく変換の結果なので、変換が変われば変わり得る。
- PDF は URL と sha256（attention.json の `source`）で固定する。
  取得時とキャッシュ読み込み時の両方で sha256 を検証し、一致しなければ処理を止める（`run.ts`）。
  arXiv が同じ版の PDF を再生成して中身が変わっても、別の PDF のまま採点が進むことはない。
- 取得した PDF は、手元とセルフホストのランナーでは `~/.cache/paper2html/papers/` に、GitHub のランナーでは actions/cache に保存し、リポジトリにはコミットしない（第三者の論文のため）。
- 論文 1 ページ目の許諾は、出典を明記することを条件に、表と図を報道または学術著作物へ転載することだけを認めている。
  報告の HTML と CI の artifact には、表と図に加えて本文や数式の切り抜きも含まれるため、外部には公開しない。

## 評価の流れ

`npm run bench:quality` は、`npm run build` の完了後に次の手順を順に実行する（`run.ts`）。

1. **PDF を用意する。**
   キャッシュになければ取得し、ファイルサイズ（100 MB 以下）、先頭の `%PDF-`、sha256 を確認する。
2. **PDF の切り抜き（`score.py prepare`）と表示の撮影（`capture.spec.ts`）を並列に実行する。**
   - 切り抜き：PyMuPDF でケースの `clip`（PDF の pt 単位）を 1.25 × 96/72 倍（120 dpi）で描画し、`pdf.png` として保存する。
     同じ範囲の文字と語の矩形、文字サイズ（pt）、キャプションの文字を `pdf.json` に書き出す。
   - 撮影：拡張を読み込んだ Chromium を Playwright で起動し、viewer で PDF を開いて変換を待つ。
     ケースごとに対応する要素を探し、後から描画される図は描画が終わるまで待ってから、その要素のスクリーンショットを `render.png` として保存する。
     画面上に見える文字、語の矩形、文字サイズ（px）、数式の MathML の文字、表のセルを `render.json` に書き出す。
   - 縮尺の統一：viewer は 1 pt を 1.25 × 96/72 CSS px で表示するため（ADR-0023）、120 dpi で描画した PDF と `deviceScaleFactor` 1 で撮影した画像は同じ倍率で比較できる。
3. **ルールで採点する（`score.py score`）。**
   ケースの mode ごとに各指標を算出してルールの点（0〜100）を求め、差分のある矩形を印として画像に描き込む。
   左に PDF、右に表示を並べた `pair.png` も生成する。
4. **VLM で採点する（`judge.ts`）。**
   ケースごとに `pair.png` を 1 回ずつ VLM の CLI（既定は `agy -p`、`--judge claude` なら `claude -p`）に渡し、4 つの観点で採点させる。
   `--no-vlm` を指定した場合はこの段階を飛ばす。
5. **報告を書く（`report.ts`）。**
   ルールの点と VLM の点から総合点と評価を算出し、`results.csv`、`report.html`、`summary.md` を出力する。

## 評価の方法

### mode：比べ方を、表示が PDF と同じ形に組まれるかで分ける

| mode | 対象 | 表示との関係 | 比較する対象 |
|---|---|---|---|
| `text` | 段落、見出し、題名、著者、脚注、参考文献、インライン数式を含む段落 | 行を組み直すため、見た目の形は PDF と異なってよい | 文字列、語、文字サイズ |
| `math` | 別行数式 | KaTeX で組み直すが、式の形は PDF に近くなる想定 | 記号列、インクの形、縦横比 |
| `table` | HTML の表、画像化した表 | HTML の表は組み直し、画像の表は PDF をそのまま描画する | セルの文字、行数、罫線、画素 |
| `raster` | 図 | PDF の該当範囲を画像として描画するため、形は PDF と同じになる想定 | 画素、縦横比、キャプションの文字 |

### ルールの採点

ルール採点では乱数を使わないため、同じ入力からは常に同じ点が得られる。
VLM の点が揺れても、変更前後をルールの点で比較できるようにするためである。

#### text

- **文字の一致（`text_sim`）**：PDF と表示の文字列をそれぞれ正規化し、文字単位で比較する。
  語の欠落や増加、文字化け、語の連結（「Englishto-German」）、順序の入れ替わりを捉える。
  正規化では合字（ﬁ）の展開、空白の圧縮、PDF 行末のハイフン処理を統一する一方、大文字と小文字、句読点、ダイアクリティカルマークは区別する。
  行末のハイフンは、同じ語が PDF の行途中にハイフン付きで現れるなら残し（English-to-German）、現れなければ除いてつなぐ（transduc-tion → transduction）。
- **語の一致（`word_f1`）**：語の多重集合で比較する。
  語順の入れ替わりには寛容である一方、語の欠落や増加には厳しい。
- **文字サイズ（`font_score`）**：表示の文字サイズ（px）が、PDF の文字サイズ（pt）の 1.25 × 96/72 倍に近いかを評価する。
  ADR-0023 の「PDF を 125% で見たときの大きさ」が守られているかを確かめる。
- **印**：PDF と表示の語を `difflib` で照合し、片方にしか存在しない語を赤、異なる語を橙の枠で両方の画像に描き込む。

#### math

- **記号の一致（`symbol_sim`）**：PDF の字形列と、表示側 KaTeX の MathML の文字（TeX の注釈を除く）に式番号を加えた列から、空白と区切りを除いて比較する。
  複数行の式で 2 行目が消えるといった記号の欠落や文字化けを捉える。
- **形の一致（`shape_sim`）**：両方のインク領域を外接矩形で切り出し、表示を PDF 側と同じ幅と高さに拡縮してから、区画ごとに少しずらして SSIM で比較する（区画の大きさとずらす量は RUBRIC.md、ADR-0025）。
  分数線、平方根、上付きと下付きの位置崩れと、行の欠けを捉える。
  KaTeX と TeX の字の間の空きの違いで字が数 px ずれることは、区画ごとにずらして吸収する。
  式番号「(n)」は段幅によって位置が変わるため、語の位置から見つけて外接矩形の対象から除く。
- **縦横比（`aspect_score`）**：インクの外接矩形における縦横比を比較し、式の横伸びや行数の増加を捉える。
- **印**：位置合わせした画素差分の輪郭を紫の枠で描く。
- viewer の「TeX をコピー」ボタンは論文の内容ではないため、撮影中だけ非表示にし、抽出する文字からも除く。

#### table

- **HTML の表**（表示に `<table>` がある場合）
  - **文字**：PDF の語を行単位にまとめ、各行を左から読んだ文字列（キャプションを先頭に置く）と表示側の文字列を比較する。
    PyMuPDF の読み順が列単位になることがあるため、行単位に並べ直す。
  - **構造**：PDF 側の表の行数と、表示側の `tr` の数を比較する。
    PDF でセル内が折り返された行は、左列に語がなければ上の行に結合してから数える。
    見出し行が 2 行に割れたり行が欠落したりする崩れを捉える。
  - **見た目**：キャプションを除いた表本体の縦横比を比較する。
    行の高さが PDF より大きく広がると点が下がる。
- **画像の表**（表を画像として描画する場合）
  - **画素**：キャプションを除いた表本体だけを位置合わせして SSIM で比較する。
    キャプションは PDF では表の上、表示では下に配置されることがあり、全体で比較すると位置の違いだけで点が下がるためである。
  - **構造**：横罫線の本数を比較する。
  - **文字**：本体の文字は画素で比較するため、文字列はキャプション同士で比較する。
- **印**：HTML の表では語の差分を赤と橙、画像の表では画素の差分を紫で描く。

#### raster

- **画素（`ssim`、`diff_area`）**：図の本体（`visualClip` と `.figure-frame`）をインクの外接矩形で切り出して大きさをそろえ、位相相関で位置合わせしてから比較する。
  SSIM は白い余白によって 1 に近づかないよう、インク付近だけで平均をとる。
  `diff_area` は差分画素の面積を、両方のインクを合わせた（どちらかにインクがある）面積で割った値であり、図の欠けやはみ出しを捉える。
- **縦横比（`aspect_score`）**：図の範囲が PDF とずれて縦または横に引き伸ばされた状態を捉える。
- **キャプション（`caption_sim`）**：キャプションの文字列を比較する。
- **印**：画素の差分を紫、キャプションの語の差分を赤と橙で描く。

### VLM の採点（VLM as a Judge）

ルール採点は一致度を数値で測れる一方、太字や書体の違い、レイアウトのまとまりの崩れなど、人が見れば分かる差異は捉えにくい。
その部分を VLM で補う。

- **入力**：左に PDF、右に表示を並べた 1 枚の画像（`pair.png`）を渡す。
  2 枚を別々に渡すより 1 回の呼び出しで見比べさせるほうが速く、左右の取り違えも防げる。
- **観点**：内容（content）、構造（structure）、字の形（typography）、細部（fidelity）の 4 観点を 1〜5 の整数で採点させる。
  各段階の基準は RUBRIC.md「VLM の採点」の表に定義しており、`judge.ts` は実行のたびにその節を読み込んでプロンプトに組み込む（基準を別箇所に書き写さない）。
- **前提として伝えること**：表示は HTML であるため、行の折り返し位置や段幅の違いは減点しないよう指示する。
  あわせて、mode ごとに着目すべき点（数式なら記号と位置、表なら行と列）を短く添える。
- **出力**：`--json-schema` で構造を定めた JSON（4 観点の点と、日本語 1〜2 文の減点理由）を返させる。
  4 つの点の平均を 0〜100 に換算し、VLM の点とする。
- **呼び出し方**：どちらの CLI も、リポジトリ外の空ディレクトリを作業ディレクトリにして起動し、リポジトリの AGENTS.md や CLAUDE.md を読み込ませない。
  - `agy -p`：画像は埋め込まず、プロンプトに `pair.png` のパスを書き、`--add-dir` でそのケースのディレクトリだけを見せて、agy のファイルを読むツールで読ませる。
    agy の stream-json の入力は claude と形が異なり（`event` の項目が要る）、画像を同じ方法で渡せないためである（2026-12-06 に agy 1.5.25 で確認）。
    agy には `--system-prompt` がないので、RUBRIC.md「VLM の採点」の節はプロンプトの先頭に置く。
    `--sandbox` でコマンドの実行を制限し、`--disable-slash-commands` を付け、`--output-format json` の 1 つの JSON（`status`、`response`、`structured_output` など）から結果を読む。
  - `claude -p`：ツール、MCP、設定ファイル、スラッシュコマンドを読み込ませず、画像を標準入力の stream-json で直接渡す。
    リポジトリの CLAUDE.md や MCP ツールを読み込ませると、1 回の入力が約 11 万トークンに膨らみ、実行時間とコストが増えるためである（2026-12-06 に測定）。
- **並列実行と失敗時の扱い**：agy は既定で 64 件まで同時に呼び出し、53 ケースをすべて一度に呼ぶ。
  2026-12-06 に手元の Mac で測ったところ、agy の 1 回の呼び出しは 18〜24 秒かかったが、16 件を同時に呼んでも 20 秒、53 件を同時に呼んでも 26 秒で全件が返ったためである。
  1 回の呼び出しは約 420 MB のメモリーを使うので、53 件を同時に呼ぶと約 22 GB になる。
  メモリーの少ない機械では `--concurrency` を下げる。
  claude は既定で 16 件ずつ並列に呼び出す。
  53 ケースを 8 件並列にすると VLM だけで 45 秒かかり、全体の目標である 1 分に近づいたためである（2026-12-06）。
  1 回の呼び出しは agy なら 90 秒、claude なら 45 秒で打ち切り、1 回だけ再試行する。
  それでも失敗したケースはルールの点だけで総合点を決め、`vlm_status` に理由を記録する。
- **モデル**：agy の既定は gemini-4-hydrogen-low、claude の既定は sonnet とする。
  2026-12-06 に agy の 1 回の呼び出しを測ると、gemini-4-hydrogen-low が 18 秒、gemini-4-neon-low が 20 秒、gemini-4-neon-medium が 24 秒で、gemini-4-hydrogen-low が最も速かった。
  claude で sonnet にしたのは、haiku は処理速度が改善せず、同じ画像に対する点の揺れも大きかったためである（2026-12-06）。

### 総合の点と評価

- 総合点は、ルールの点と VLM の点を同じ重みで組み合わせる。
  表示側で見つからないケースは 0 点とする。
- 評価は A〜D の 4 段階とする。
- ベンチマーク全体の点は、まずカテゴリごとに平均を求め、さらにカテゴリ間で平均して算出する。
  ケース数の多い文字カテゴリに全体の点が引っ張られないようにするためである。
- 計算式、重み、評価の区切り、丸め方は RUBRIC.md「総合の点と評価」に記載している。

### 報告の読み方

- `report.html` の先頭には、全体の点、カテゴリごとの点、ケース一覧を表示する。
- 各ケースでは、総合点、ルールの点、VLM の点、VLM の 4 観点、各指標の値、VLM の減点理由、注記を示し、PDF（左）と表示（右）の画像を並べて配置する。
- 上部の「違う部分の印を表示」で、印付きの画像と印なしの画像を切り替えられる。
- まず点の低いケースを開き、画像の印と VLM の減点理由から崩れた箇所を確認する。
  ルールの点と VLM の点が大きく食い違うケースは、どちらか一方が崩れを見落としているか見誤っているため、実際の画像で確かめる。

## ケース

カテゴリは文字（11）、数式（33）、表（4）、図（5）の 53 ケース。

対象の選定方針は次のとおりである。

- **図、表、数式はすべてケースにする。**
  図 5 つ（Figure 1〜5）、表 4 つ（Table 1〜4）、別行数式 5 つ（2 行の式を 1 つと数える）のすべてを対象とした。
  インライン数式については、数式用字形（CMMI、CMSY、CMEX、MSBM のフォント）を含む本文の段落と脚注を PyMuPDF で洗い出し、該当するすべての段落をケースにした（28 件）。
  著者欄の記号（∗†‡）と表セル内の数式は、それぞれ著者欄と表のケースで確認するため除いた。
- **文章は主要な要素だけをケースにする。**
  題名、著者、概要、見出し、本文の段落、箇条書き、脚注、参考文献から、崩れ方の異なる代表例を選んだ（11 件）。
  インライン数式のケースも本文の段落であるため、本文の多くは数式ケースでも併せて確認している。

1 つのケースで 1 種類の崩れ方を確認できるよう切り分ける。
たとえば段落では、行末のハイフン、引用番号、段落先頭の太字、インライン数式を別々のケースに分けている。
インライン数式は行を組み直す段落の中に含まれるため、カテゴリは数式でも mode は `text` とする。

| ID | ページ | mode | 確かめること |
|---|---|---|---|
| `text-title` | 1 | text | 題名 |
| `text-authors` | 1 | text | 著者の欄（名前、所属、メールのまとまり） |
| `text-abstract` | 1 | text | 概要の段落（行末のハイフンを含む） |
| `text-heading-section` | 2 | text | 節の見出し |
| `text-heading-subsubsection` | 4 | text | 小小節の見出し |
| `text-paragraph-body` | 2 | text | 本文の段落（引用の番号を含む） |
| `text-paragraph-run-in` | 3 | text | 段落の頭の太字の見出し（Encoder:）とインライン数式 |
| `text-bullet-list` | 5 | text | 箇条書きの項目 |
| `text-footnote` | 8 | text | 脚注 |
| `text-reference-item` | 10 | text | 参考文献の項目（斜体を含む） |
| `text-reference-diacritics` | 11 | text | 参考文献の項目（ダイアクリティカルマーク） |
| `math-display-attention` | 4 | math | 別行数式（分数、平方根、上付き、式の番号） |
| `math-display-multihead` | 5 | math | 複数行の別行数式（添字と上付きの重なり、番号なし） |
| `math-display-ffn` | 5 | math | 別行数式（下付き、式の番号） |
| `math-display-pe` | 6 | math | 2 行の別行数式（入れ子の上付き） |
| `math-display-lrate` | 7 | math | 別行数式（負の指数、min、式の番号） |
| `math-inline-projections` | 5 | text | インライン数式（集合、添字と上付きの組み合わせ） |
| `math-inline-scaling` | 4 | text | インライン数式（分数と平方根） |
| `math-inline-hidden-states` | 2 | text | インライン数式：隠れ状態の添字（h_t、h_{t−1}） |
| `math-inline-sequences` | 2 | text | インライン数式：列の記法（x_1, ..., x_n） |
| `math-inline-decoder` | 3 | text | インライン数式：段落の頭の太字（Decoder:）と位置の添字（i） |
| `math-inline-dimensions` | 4 | text | インライン数式：次元の添字と平方根（d_k、√d_k） |
| `math-inline-matrices` | 4 | text | インライン数式：行列の名前（Q、K、V） |
| `math-inline-large-dk` | 4 | text | インライン数式：添字と平方根の分数（1/√d_k） |
| `math-inline-projection-dims` | 4〜5 | text | インライン数式：下付きの単語（d_model）と添字（ページをまたぐ段落） |
| `math-inline-footnote-sum` | 4 | text | インライン数式：脚注の中の総和（Σ_{i=1}^{d_k} q_i k_i）と内積 |
| `math-inline-heads` | 5 | text | インライン数式：分数の添字（d_k = d_v = d_model/h） |
| `math-inline-masking` | 5 | text | インライン数式：箇条書きの中の −∞ |
| `math-inline-ffn-dims` | 5 | text | インライン数式：下付きの単語（d_ff） |
| `math-inline-embedding-scale` | 5 | text | インライン数式：平方根（√d_model） |
| `math-inline-positional` | 6 | text | インライン数式：下付きの単語（d_model） |
| `math-inline-wavelengths` | 6 | text | インライン数式：関数の記法（PE_{pos+k}）、π、波長の範囲 |
| `math-inline-why-self-attention` | 6 | text | インライン数式：列の記法と集合（x_i, z_i ∈ ℝ^d） |
| `math-inline-complexity` | 7 | text | インライン数式：計算量の記法（O(n/k)、O(log_k(n))、O(k·n·d²)） |
| `math-inline-adam` | 7 | text | インライン数式：ギリシャ文字の添字と負の指数（β_1、ϵ = 10^{−9}） |
| `math-inline-warmup` | 7 | text | インライン数式：下付きの単語（warmup_steps）と負の指数 |
| `math-inline-dropout` | 8 | text | インライン数式：段落の頭の太字（Residual Dropout）と P_drop |
| `math-inline-label-smoothing` | 8 | text | インライン数式：段落の頭の太字（Label Smoothing）と ϵ_ls |
| `math-inline-en-fr` | 8 | text | インライン数式：P_drop と分数（1/4） |
| `math-inline-beam-alpha` | 8 | text | インライン数式：ギリシャ文字（α = 0.6） |
| `math-inline-path-length` | 6〜7 | text | インライン数式：文字の変数（n、d）（ページをまたぐ段落） |
| `math-inline-beam-length` | 9〜10 | text | インライン数式：ギリシャ文字（α）（ページをまたぐ段落） |
| `math-inline-key-size` | 9 | text | インライン数式：添字（d_k） |
| `math-inline-parsing-model` | 9 | text | インライン数式：下付きの単語（d_model = 1024） |
| `table-1-html` | 6 | table | HTML の表（セルの中の数式） |
| `table-2` | 8 | table | 罫線と多段の見出しの表 |
| `table-3` | 9 | table | 行のまとまりと空のセルが多い表 |
| `table-4-html` | 10 | table | HTML の表（引用のリンク、区切りの行） |
| `figure-1` | 3 | raster | ラスター画像の図（構成図）とキャプション |
| `figure-2` | 4 | raster | 2 枚の画像と見出しの文字を組み合わせた図 |
| `figure-3` | 13 | raster | ベクターの図（文字と線が多い注意の可視化） |
| `figure-4` | 14 | raster | ベクターの図（上下 2 段） |
| `figure-5` | 15 | raster | ベクターの図（上下 2 段、細い線） |

### 文字

| ID | 表示側の探し方 | 捉えたい崩れ |
|---|---|---|
| `text-title` | 上部の題名（`viewer-doc-title`） | 題名の取り違え（ページ上部の許諾文を題名とする）、文字サイズと太さ |
| `text-authors` | 上部の著者欄（`viewer-doc-authors`） | 8 人の名前、所属、メールが人ごとのまとまりを失って 1 つの段落に流れる崩れ、上付き記号（∗†‡）の扱い |
| `text-abstract` | 概要の `p`（「The dominant sequence transduction」） | 行末ハイフンで分断された語の結合（「English-to-German」を「Englishto-German」にしない） |
| `text-heading-section` | `h2`（「Introduction」） | 節番号と見出し文字、見出しの階層 |
| `text-heading-subsubsection` | `h3` または `h4`（「Scaled Dot-Product Attention」） | 3 段番号（3.2.1）における見出しの階層 |
| `text-paragraph-body` | `p`（「Recurrent neural networks, long short-term memory」） | 引用番号（[13]、[7]、[35, 2, 5]）の欠落や括弧の分断がないこと |
| `text-paragraph-run-in` | `p`（「The encoder is composed of a stack of」） | 段落先頭の太字見出し（Encoder:）と段落内のインライン数式（N = 6、dmodel = 512） |
| `text-bullet-list` | `p` または `li`（「encoder-decoder attention」） | 箇条書きの記号と字下げ、項目が前後の段落と結合しないこと |
| `text-footnote` | `p`、`li`、`aside`（「TFLOPS for K80」） | 脚注番号の上付き表現、脚注が本文に混入しないこと |
| `text-reference-item` | 参考文献の `li`（「Layer normalization」） | 項目番号、斜体（arXiv preprint）、2 行目の字下げ |
| `text-reference-diacritics` | 参考文献の `li`（「Junyoung Chung」） | ダイアクリティカルマーク（Çaglar Gülçehre）が文字化けや欠落を起こさないこと |

### 数式

| ID | 表示側の探し方 | 捉えたい崩れ |
|---|---|---|
| `math-display-attention` | `div.equation`（「Attention」） | 分数内の転置と平方根（QK^T / √d_k）、式番号 (1) |
| `math-display-multihead` | `div.equation` または `p`（「MultiHead」） | 2 行の式（MultiHead の行と where head_i の行）で 2 行目が欠けないこと、添字と上付きの重なり（W_i^Q）。別行数式にならず `p` になっても採点する |
| `math-display-ffn` | `div.equation`（「FFN」） | 下付き（W_1、b_1）と max、式番号 (2) |
| `math-display-pe` | `div.equation`（「PE」） | 2 行の式、入れ子の上付き（10000^{2i/d_model}）、添字内のカンマ |
| `math-display-lrate` | `div.equation`（「lrate」） | 負の指数（d^{−0.5}）、アンダースコアを含む変数名、min、式番号 (3) |
| `math-inline-projections` | `p`（「Where the projections are parameter matrices」） | 段落内の集合（∈ ℝ^{d_model×d_k}）および添字と上付きを組み合わせた記号、次の段落と結合しないこと |
| `math-inline-scaling` | `p`（「The two most commonly used attention functions」） | 段落内の分数と平方根（1/√d_k） |
| `math-inline-hidden-states` | `p,li`（「Recurrent models typically factor computation」） | 隠れ状態の添字（h_t、h_{t−1}）に欠落や文字化けがなく、前後の段落と結合しないこと |
| `math-inline-sequences` | `p,li`（「Most competitive neural sequence transduction models」） | 列の記法（x_1, ..., x_n）に欠落や文字化けがなく、前後の段落と結合しないこと |
| `math-inline-decoder` | `p,li`（「The decoder is also composed of a stack of」） | 段落先頭の太字（Decoder:）と位置の添字（i）に欠落や文字化けがなく、前後の段落と結合しないこと |
| `math-inline-dimensions` | `p,li`（「We call our particular attention」） | 次元の添字と平方根（d_k、√d_k）に欠落や文字化けがなく、前後の段落と結合しないこと |
| `math-inline-matrices` | `p,li`（「In practice, we compute the attention function」） | 行列の名前（Q、K、V）に欠落や文字化けがなく、前後の段落と結合しないこと |
| `math-inline-large-dk` | `p,li`（「the two mechanisms perform similarly」） | 添字と平方根の分数（1/√d_k）に欠落や文字化けがなく、前後の段落と結合しないこと |
| `math-inline-projection-dims` | `p,li`（「Instead of performing a single attention function」） | 下付きの単語（d_model）と添字（ページをまたぐ段落）に欠落や文字化けがなく、前後の段落と結合しないこと |
| `math-inline-footnote-sum` | `p,li`（「To illustrate why the dot products get large」） | 脚注内の総和（Σ_{i=1}^{d_k} q_i k_i）と内積に欠落や文字化けがなく、前後の段落と結合しないこと |
| `math-inline-heads` | `p,li`（「parallel attention layers, or heads」） | 分数の添字（d_k = d_v = d_model/h）に欠落や文字化けがなく、前後の段落と結合しないこと |
| `math-inline-masking` | `p,li`（「Similarly, self-attention layers in the decoder」） | 箇条書き内の −∞ に欠落や文字化けがなく、前後の段落と結合しないこと |
| `math-inline-ffn-dims` | `p,li`（「While the linear transformations are the same」） | 下付きの単語（d_ff）に欠落や文字化けがなく、前後の段落と結合しないこと |
| `math-inline-embedding-scale` | `p,li`（「Similarly to other sequence transduction models, we use learned embeddings」） | 平方根（√d_model）に欠落や文字化けがなく、前後の段落と結合しないこと |
| `math-inline-positional` | `p,li`（「Since our model contains no recurrence and no convolution」） | 下付きの単語（d_model）に欠落や文字化けがなく、前後の段落と結合しないこと |
| `math-inline-wavelengths` | `p,li`（「is the position and」） | 関数の記法（PE_{pos+k}）、π、波長の範囲に欠落や文字化けがなく、前後の段落と結合しないこと |
| `math-inline-why-self-attention` | `p,li`（「In this section we compare various aspects」） | 列の記法と集合（x_i, z_i ∈ ℝ^d）に欠落や文字化けがなく、前後の段落と結合しないこと |
| `math-inline-complexity` | `p,li`（「A single convolutional layer with kernel width」） | 計算量の記法（O(n/k)、O(log_k(n))、O(k·n·d²)）に欠落や文字化けがなく、前後の段落と結合しないこと |
| `math-inline-adam` | `p,li`（「We used the Adam optimizer」） | ギリシャ文字の添字と負の指数（β_1、ϵ = 10^{−9}）に欠落や文字化けがなく、前後の段落と結合しないこと |
| `math-inline-warmup` | `p,li`（「This corresponds to increasing the learning rate linearly」） | 下付きの単語（warmup_steps）と負の指数に欠落や文字化けがなく、前後の段落と結合しないこと |
| `math-inline-dropout` | `p,li`（「We apply dropout」） | 段落先頭の太字（Residual Dropout）と P_drop に欠落や文字化けがなく、前後の段落と結合しないこと |
| `math-inline-label-smoothing` | `p,li`（「we employed label smoothing of value」） | 段落先頭の太字（Label Smoothing）と ϵ_ls に欠落や文字化けがなく、前後の段落と結合しないこと |
| `math-inline-en-fr` | `p,li`（「our big model achieves a BLEU score of 41.0」） | P_drop と分数（1/4）に欠落や文字化けがなく、前後の段落と結合しないこと |
| `math-inline-beam-alpha` | `p,li`（「For the base models, we used a single model」） | ギリシャ文字（α = 0.6）に欠落や文字化けがなく、前後の段落と結合しないこと |
| `math-inline-path-length` | `p,li`（「As noted in Table 1, a self-attention layer」） | 文字の変数（n、d）（ページをまたぐ段落）に欠落や文字化けがなく、前後の段落と結合しないこと |
| `math-inline-beam-length` | `p,li`（「We performed only a small number of experiments」） | ギリシャ文字（α）（ページをまたぐ段落）に欠落や文字化けがなく、前後の段落と結合しないこと |
| `math-inline-key-size` | `p,li`（「we observe that reducing the attention key size」） | 添字（d_k）に欠落や文字化けがなく、前後の段落と結合しないこと |
| `math-inline-parsing-model` | `p,li`（「We trained a 4-layer transformer with」） | 下付きの単語（d_model = 1024）に欠落や文字化けがなく、前後の段落と結合しないこと |

### 表

| ID | 表示側の探し方 | 捉えたい崩れ |
|---|---|---|
| `table-1-html` | `figure#tab-1` | セル内の数式（O(n²·d)、O(log_k(n))）、見出しセルの折り返し（Sequential Operations）が別行に分割されないこと |
| `table-2` | `figure#tab-2` の `.figure-frame` | 2 段の見出し（BLEU と Training Cost の下に EN-DE と EN-FR）、罫線、数値と指数（2.3 · 10^19） |
| `table-3` | `figure#tab-3` の `.figure-frame` | 行のまとまり（(A)〜(E)）と空セル、最終行（big）まで表の範囲に収まること |
| `table-4-html` | `figure#tab-4` | 引用リンクを含むセル、まとまり間の罫線 |

### 図

| ID | 表示側の探し方 | 捉えたい崩れ |
|---|---|---|
| `figure-1` | `figure#fig-1` の `.figure-frame` | PDF に埋め込まれたラスター画像の範囲、キャプション |
| `figure-2` | `figure#fig-2` の `.figure-frame` | 2 枚の画像とその上にある見出し文字（Scaled Dot-Product Attention、Multi-Head Attention）が 1 つの図にまとまること |
| `figure-3` | `figure#fig-3` の `.figure-frame` | 文字と線が多いベクター図。図の上にある節見出し（Attention Visualizations）が図に混入しないこと |
| `figure-4` | `figure#fig-4` の `.figure-frame` | 上下 2 段からなるベクター図の範囲 |
| `figure-5` | `figure#fig-5` の `.figure-frame` | 細い線の多いベクター図。別ページの文字が図に混入しないこと |

### ケースの切り方の決まり

- PDF 側の範囲（`clip`）は、対象要素の全体が収まり、かつ隣接する段落や見出しが入らないよう PDF の pt 単位で指定する。
  座標は PyMuPDF の文字ブロックと描画範囲から求めた。
- 図および画像の表では、画素比較の対象範囲（`visualClip`）をキャプションと見出しを除いた本体のみとする。
- 表示側は CSS セレクターと要素内の文字列（`hasText`）で特定する。
  コアの出力に PDF 座標を埋め込まずに済み、コアを変更してもロケーターが壊れにくいためである（ADR-0016）。
- 表示側で見つからないケースは 0 点とする。
  変換が崩れたのかロケーターが古くなったのかは、報告の注記（「表示に見つからない」とその理由）から見分ける。
- 次のページへまたがる段落は、続きの部分を `continuation`（ページと範囲）に記述し、PDF の切り抜き画像を上下に連結して 1 枚にする。
  表示側では 1 つの段落として扱われるため、片方のページだけを切り抜くと表示側にだけ文字が多いと判定されて点が下がってしまうためである。
  `math-inline-projection-dims`、`math-inline-path-length`、`math-inline-beam-length` が該当する。
  2 段組みの論文で左の段から右の段へ続く段落と、表や図の横に回り込む段落も、同じページの 2 つの範囲を `continuation` に書いて 1 枚にする（llama と dpo）。
- 新たにケースを追加する場合は、そのベンチマークの JSON に定義を追記し、そのベンチマークの文書の表にも行を追加する（手順は quality.md「ケースを足す」）。

## 再現性

| 固定する対象 | 固定方法 |
|---|---|
| 論文の PDF | URL と sha256 |
| 採点スクリプトの依存関係 | `score.py` の PEP 723 宣言（Python 3.13、PyMuPDF、OpenCV、NumPy の版） |
| 表示環境 | `npm ci` で入る Playwright の Chromium、viewport 1280 × 800、`deviceScaleFactor` 1、ライト配色、動きを減らす設定 |
| 採点基準 | RUBRIC.md の版（`run.json` に記録） |
| VLM | CLI とモデル名を `run.json` に、モデル名を `vlm.json` に記録 |

- ルールの点は、同じマシンかつ同じ commit であれば常に一致する。
- VLM の点は、同じ入力であっても実行ごとに多少変動する。
- viewer はフォントを同梱しないため、CI（ubuntu-latest）と macOS では本文の字形が異なり、ルールの点にも差が出る。
  点の比較は同じマシン上で変更前後を並べて行う。

## 時間

1 回の実行時間は 1 分以内を目標とする（設計書 14 章「見た目」）。
2026-12-06 に手元の macOS 環境で、53 ケースに対して既定の設定（agy、gemini-4-hydrogen-low）で `npm run bench:quality` を計測したところ、ビルドの後の全体（`run.json` の `timingsMs.total`）は 34.2 秒だった。

| 段階 | 時間 |
|---|---:|
| PDF の切り抜き（撮影と並列） | 1.8 秒 |
| 表示の撮影 | 8.4 秒 |
| ルール採点 | 0.7 秒 |
| VLM（53 件、agy、同時 53） | 23.5 秒 |
| 報告生成 | 0.1 秒 |

同じ日に `--judge claude`（sonnet、同時 16）で計測したときは、VLM の段が 30.0 秒だった。

ケースが増えて 1 分を超えそうであれば、`--concurrency` を上げる前に、同じ崩れ方を確認するケースを統合する。

初回実行時のみ、PDF の取得と `uv` の依存パッケージ取得（約 100 MB）にかかる時間が加わる。

## 基準の点

以下は、2026-12-06 に PR #42 の作業中 commit（53 ケース）を手元の macOS 環境で計測した基準の点である（RUBRIC.md 版 2、VLM は agy の gemini-4-hydrogen-low、同時 64）。
この点は、撮影で上部のバー（`.topbar`）を隠す前（8abff72 より前）のものである。
上部のバーが要素の上端を覆うケースは、今の撮影では点が変わりうるので、比べるときは同じ撮影で測り直す。

| | 総合点 | 評価 | ケース数 |
|---|---:|:---:|---:|
| 全体 | 86.8 | B | 53 |
| 文字 | 92.0 | A | 11 |
| 数式 | 92.3 | A | 33 |
| 表 | 84.0 | B | 4 |
| 図 | 78.8 | B | 5 |

同じ日に `--judge claude`（sonnet、同時 16）で計測した全体の点は 80.5（B）だった。
VLM の点が CLI とモデルで変わるので、比べる 2 回は CLI とモデルをそろえる。

点の低いケースと、同日の report.html における印および VLM の減点理由から確認できた崩れは次のとおりである。
agy も claude も、multihead の 2 行目の欠落、著者欄の結合、平方根の崩れ、PE_pos の欠落、Table 3 の最終行の欠落を減点理由に挙げた。

| ID | 総合点 | 確認できた崩れ |
|---|---:|---|
| `math-display-multihead` | 26.1 | 2 行目の「where head_i = …」が表示されない |
| `text-authors` | 54.6 | 著者、所属、メールが 1 つの段落に連続して並ぶ |
| `figure-3` | 65.0 | 図の枠内に節見出し「Attention Visualizations」が入り、図の位置がずれる |
| `math-inline-projections` | 65.4 | 次の段落（In this work we employ h = 8 …）が同じ段落に結合される |
| `figure-5` | 67.1 | 図の上部に 1 ページ目の著者欄の断片が混入する |

そのほか、次の崩れが確認されている。

- `text-abstract`：「English-to-German」が「Englishto-German」になる。
- `table-3`：表の画像から最終行（big）が欠落する。
- `math-inline-dimensions`、`math-inline-embedding-scale`：インライン数式の平方根記号が消え、上の線だけが残る。
- `math-inline-wavelengths`：文末の「PE_pos」が表示されない。
- `math-inline-footnote-sum`、`text-footnote`：脚注番号が上付きにならない。

## 限界

- 対象は英文の 5 本の論文（上の「ベンチマークの一覧」）に限られており、和文論文とスキャンされた PDF は含まない。
  2 段組みは llama と rememsplat の 2 本だけである。
- ケースの範囲は手動で決めているため、ケース外の崩れ（対象に含めていない段落の欠落など）は捉えられない。
  ページ全体の崩れは、`npm run e2e:real` による表示崩れ検査で確認する。
- `text` のケースでは行を組み直すため、行間や段落の間隔は比較しない。
- VLM の点は揺れるうえに見誤ることもある（実際にはない差異を減点理由に挙げることがある）。
  点だけで判断せず、印と実際の画像で確認する。
