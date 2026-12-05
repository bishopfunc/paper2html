# 見た目のベンチマーク：attention

元の PDF と、pdf2html が変換した表示（viewer）が、どれだけ同じに見えるかを、実在の論文 1 本について、細かく分けたケースごとに比べるベンチマーク（ADR-0016、設計書 14 章「見た目」）。
この文書は、何を基準にし、どう評価し、どのケースで何を確かめるかを説明する。

| 知りたいこと | 正本 |
|---|---|
| 流し方、オプション、出力のファイル | [README.md](README.md) |
| 採点の式、重み、しきい値、評価の区切り | [RUBRIC.md](RUBRIC.md) |
| ケースの PDF の範囲と、表示の側のロケーター | [benchmarks/attention.json](benchmarks/attention.json) |
| 評価の方法とケースの意図の説明、基準の点 | この文書 |

式と数値は RUBRIC.md だけに書き、この文書では、それぞれの指標が何を捉えるためにあるかを説明する。
下の「ケース」の表の ID が attention.json とずれると、`benchmark-doc.test.ts` が落ちる。

## 目的

変換の結果の HTML は、行の折り返しと段の幅が PDF と違うので、PDF とページごとに画素で比べても、崩れたのかどうかは分からない。
そこで、崩れ方の種類ごとにケースを切り、ケースの中身に合った比べ方で採点する。
コアか viewer を変えたときに、どのケースの点が上がり、どれが下がったかを見るのが主な使い方になる。

## 基準の論文

- Vaswani ほか「Attention Is All You Need」、arXiv 1706.03762v7（<https://arxiv.org/pdf/1706.03762v7>）。
- 15 ページで、次のものを含む（2026-12-06 に PyMuPDF で確かめた）。
  - 文字：題名、8 人の著者の欄、概要、節と小節の見出し、本文、箇条書き、脚注、参考文献（40 項目）。
  - 数式：別行数式 5 つ（分数と平方根、2 行の式、入れ子の上付きを含む）と、インライン数式を含む 29 段落。
  - 表：4 つ（Table 1〜4）。
  - 図：5 つ。Figure 1 は 1 枚、Figure 2 は 2 枚の埋め込みの画像（ラスター）で、Figure 3〜5 は線と文字の描画（ベクター）。
- 今の変換では、Table 1 と Table 4 を HTML の表に、Table 2 と Table 3 を画像にする（2026-12-06）。
  これは変換の結果で、論文の性質ではないので、変換が変われば変わる。
- PDF は URL と sha256（attention.json の `source`）で固定する。
  取得したときと、キャッシュから読んだときの両方で sha256 を確かめ、合わなければ止まる（`run.ts`）。
  arXiv が同じ版の PDF を作り直して中身が変わっても、黙って別の PDF で採点しない。
- 取得した PDF は、手元では `.cache/bench-visual/` に、CI では actions/cache に置き、コミットしない（第三者の論文のため）。
- 論文の 1 ページ目の許諾は、出典を示すことを条件に、表と図を報道か学術の著作物に転載することだけを認めている。
  報告の HTML と CI の artifact には、表と図のほか本文と数式の切り抜きも入るので、外に公開しない。

## 評価の流れ

`npm run bench:visual` は、`npm run build` のあと、次の順に流す（`run.ts`）。

1. **PDF を用意する。**
   キャッシュになければ取得し、大きさ（100 MB 以下）、先頭の `%PDF-`、sha256 を確かめる。
2. **PDF の切り抜き（`score.py prepare`）と表示の撮影（`capture.spec.ts`）を並列に流す。**
   - 切り抜き：PyMuPDF で、ケースの `clip`（PDF の pt）を拡大率 2（144 dpi）で描き、`pdf.png` にする。
     同じ範囲の文字と語の矩形、字の大きさ（pt）、キャプションの文字を `pdf.json` に書く。
   - 撮影：Playwright で拡張を読み込んだ Chromium の viewer に PDF を開き、変換を待つ。
     ケースごとに要素を探し、遅れて描く図は描き終わるまで待ってから、要素のスクリーンショットを `render.png` にする。
     見える文字、語の矩形、字の大きさ（px）、数式の MathML の文字、表のセルを `render.json` に書く。
   - 大きさをそろえる：viewer は 1 pt を 2 CSS px で表示する（ADR-0014）ので、144 dpi の PDF と `deviceScaleFactor` 1 の撮影は、同じ倍率で比べられる。
3. **ルールで採点する（`score.py score`）。**
   ケースの mode ごとの指標を求め、ルールの点（0〜100）にし、違う部分の矩形を印として画像に描く。
   左に PDF、右に表示を並べた `pair.png` も作る。
4. **VLM で採点する（`judge.ts`）。**
   `pair.png` を、ケースごとに 1 回ずつ `claude -p` に渡し、4 つの観点で採点させる。
   `--no-vlm` ではこの段を飛ばす。
5. **報告を書く（`report.ts`）。**
   ルールの点と VLM の点から総合の点と評価を決め、`results.csv`、`report.html`、`summary.md` を書く。

## 評価の方法

### mode：比べ方を、表示が PDF と同じ形に組まれるかで分ける

| mode | 対象 | 表示との関係 | 比べる物 |
|---|---|---|---|
| `text` | 段落、見出し、題名、著者、脚注、参考文献、インライン数式を含む段落 | 行を組み直すので、形は PDF と違ってよい | 文字列、語、字の大きさ |
| `math` | 別行数式 | KaTeX で組み直すが、式の形は PDF に近くなるはず | 記号の列、インクの形と縦横比 |
| `table` | HTML の表、画像にした表 | HTML の表は組み直し、画像の表は PDF をそのまま描く | セルの文字、行の数、罫線、画素 |
| `raster` | 図 | PDF の範囲を画像に描くので、形は PDF と同じになるはず | 画素、縦横比、キャプションの文字 |

### ルールの採点

ルールの採点は、同じ入力なら同じ点になる（乱数を使わない）。
VLM の点が揺れても、変更の前後をルールの点で比べられるようにするため。

#### text

- **文字の一致（`text_sim`）**：PDF の文字列と表示の文字列を正規化して、文字の単位で比べる。
  落ちた語、増えた語、化けた字、つながった語（「Englishto-German」）、順番の入れ替わりを捉える。
  正規化では、合字（ﬁ）の展開、空白の詰め、PDF の行末のハイフンの扱いをそろえ、大文字と小文字、句読点、ダイアクリティカルマークは区別する。
  行末のハイフンは、同じ語が PDF の行の途中にハイフンつきで出るなら残し（English-to-German）、出ないなら除いてつなぐ（transduc-tion → transduction）。
- **語の一致（`word_f1`）**：語の多重集合で比べる。
  語の順番の入れ替わりには甘く、語の欠けと増えには厳しい。
- **字の大きさ（`font_score`）**：表示の字の大きさ（px）が、PDF の字の大きさ（pt）の 2 倍に近いかを見る。
  ADR-0014 の「PDF を 150% で見たときの大きさ」が守られているかを確かめる。
- **印**：PDF の語と表示の語を `difflib` で突き合わせ、片方にない語を赤、違う語を橙の枠で両方の画像に描く。

#### math

- **記号の一致（`symbol_sim`）**：PDF の字形の列と、表示の KaTeX の MathML の文字（TeX の注釈は除く）に式の番号を足した列を、空白と区切りを除いて比べる。
  記号の欠け（複数行の式の 2 行目が消えるなど）と化けを捉える。
- **形の一致（`shape_sim`）**：両方のインクを外接矩形で切り、PDF の高さに合わせて縮めてから、SSIM で比べる。
  分数の線、平方根、上付きと下付きの位置の崩れを捉える。
  式の番号「(n)」は、段の幅で位置が変わるので、外接矩形から除く。
  1 px の丸めで倍率がずれるのを吸収するため、倍率を少し振って、いちばん合うところで比べる（範囲は RUBRIC.md）。
- **縦横比（`aspect_score`）**：インクの外接矩形の縦横比を比べ、式が横に伸びた、行が増えたことを捉える。
- **印**：位置を合わせた画素の差の輪郭を紫の枠で描く。
- viewer の「TeX をコピー」のボタンは論文の中身ではないので、撮影の間だけ隠し、文字からも除く。

#### table

- **HTML の表**（表示に `<table>` があるとき）
  - **文字**：PDF の語を行に束ね、行ごとに左から読んだ文字列（キャプションを先に置く）と、表示の文字列を比べる。
    PyMuPDF の読み順が列ごとになることがあるため、行に束ね直す。
  - **構造**：PDF の表の行の数と、表示の `tr` の数を比べる。
    PDF でセルの中が折り返した行は、左の列に語がなければ上の行につなげてから数える。
    見出しの行が 2 行に割れた、行が消えたといった崩れを捉える。
  - **見た目**：キャプションを除いた表の本体の縦横比を比べる。
    行の高さが PDF より大きく広がると下がる。
- **画像の表**（表示が表を画像で描くとき）
  - **画素**：キャプションを除いた表の本体だけを、位置を合わせて SSIM で比べる。
    キャプションは、PDF では表の上、表示では下にあることがあり、全体で比べると位置の違いだけで点が下がるため。
  - **構造**：横の罫線の本数を比べる。
  - **文字**：本体の文字は画素で比べるので、文字列はキャプションどうしで比べる。
- **印**：HTML の表は語の違いを赤と橙、画像の表は画素の差を紫で描く。

#### raster

- **画素（`ssim`、`diff_area`）**：図の本体（`visualClip` と `.figure-frame`）を、インクの外接矩形で切ってから大きさを合わせ、位相相関で位置を合わせて比べる。
  SSIM は、白い余白で 1 に近づかないよう、インクの近くだけで平均する。
  `diff_area` は、差の画素の面積を、両方のインクを合わせた面積で割ったもので、図の欠けとはみ出しを捉える。
- **縦横比（`aspect_score`）**：図の範囲が PDF とずれて、縦か横に伸びたことを捉える。
- **キャプション（`caption_sim`）**：キャプションの文字列を比べる。
- **印**：画素の差を紫、キャプションの語の違いを赤と橙で描く。

### VLM の採点（VLM as a Judge）

ルールは「同じか」を数で捉えるが、太字や書体の違い、レイアウトのまとまりの崩れのような、人が見て分かる違いは捉えにくい。
そこを VLM で補う。

- **入力**：左に PDF、右に表示を並べた 1 枚の画像（`pair.png`）。
  2 枚を別々に渡すより、1 回の呼び出しで見比べさせるほうが速く、左右の取り違えも起きない。
- **観点**：内容（content）、構造（structure）、字の形（typography）、細部（fidelity）の 4 つを、1〜5 の整数で採点させる。
  各段階の基準は RUBRIC.md「VLM の採点」の表にあり、`judge.ts` は実行のたびにその節を読んでプロンプトに入れる（基準を書き写さない）。
- **前提として伝えること**：表示は HTML なので、行の折り返しの位置と段の幅が違うのは減点しない。
  mode ごとに、何を見るか（数式なら記号と位置、表なら行と列）の一言も添える。
- **出力**：`--json-schema` で形を決めた JSON（4 つの点と、減点の理由を日本語で 1〜2 文）。
  点は 4 つの平均を 0〜100 に直して VLM の点にする。
- **呼び方**：`claude -p` を、リポジトリの外の空のディレクトリで、ツール、MCP、設定ファイル、スラッシュコマンドを読まずに起こし、画像は標準入力の stream-json で直接渡す。
  リポジトリの CLAUDE.md と MCP のツールを読ませると、1 回の入力が約 11 万トークンに増えて遅く高くなるため（2026-12-06 に測定）。
- **並列と失敗**：既定で 16 件ずつ並列に呼ぶ。
  53 ケースを 8 件ずつにすると VLM だけで 45 秒かかり、全体が 1 分の目標に近づいたため（2026-12-06）。
  1 回 45 秒で打ち切り、1 回だけやり直し、失敗したケースはルールの点だけで総合の点を決めて `vlm_status` に理由を書く。
- **モデル**：既定は sonnet。
  haiku は速くならず、同じ画像への点の揺れが大きかった（2026-12-06）。

### 総合の点と評価

- 総合の点は、ルールの点と VLM の点を同じ重みで合わせる。
  表示に見つからないケースは 0 点にする。
- 評価は A〜D の 4 段階にする。
- ベンチマーク全体の点は、カテゴリごとに平均してから、カテゴリについて平均する。
  ケースの多い文字のカテゴリに全体の点が引っ張られないようにするため。
- 式、重み、評価の区切り、丸め方は RUBRIC.md「総合の点と評価」にある。

### 報告の読み方

- `report.html` の先頭に、全体の点、カテゴリごとの点、ケースの一覧を出す。
- ケースごとに、総合、ルール、VLM の点、VLM の 4 つの観点、指標の値、VLM の減点の理由、注記を出し、PDF（左）と表示（右）の画像を並べる。
- 上の「違う部分の印を表示」で、印を付けた画像と付けない画像を切り替える。
- まず点の低いケースを開き、印と VLM の理由から、崩れの場所を見る。
  ルールの点と VLM の点が大きく違うケースは、どちらかが崩れを見落としている（または見誤っている）ので、画像で確かめる。

## ケース

カテゴリは文字（11）、数式（33）、表（4）、図（5）の 53 ケース。

対象の決め方：

- **図、表、数式はすべてケースにする。**
  図は 5 つ（Figure 1〜5）、表は 4 つ（Table 1〜4）、別行数式は 5 つ（2 行の式を 1 つと数える）すべて。
  インライン数式は、数式の字形（CMMI、CMSY、CMEX、MSBM のフォント）を含む本文の段落と脚注を PyMuPDF で数え上げ、すべての段落をケースにした（28 件）。
  著者の欄の記号（∗†‡）と、表のセルの中の数式は、それぞれ著者の欄と表のケースで確かめるので除いた。
- **文章は主要な内容だけをケースにする。**
  題名、著者、概要、見出し、本文の段落、箇条書き、脚注、参考文献から、それぞれ崩れ方の違う代表を選んだ（11 件）。
  インライン数式のケースも本文の段落なので、本文の多くは数式のケースでも確かめている。

1 つのケースで 1 つの崩れ方を確かめられるように切る。
たとえば段落は、行末のハイフン、引用の番号、段落の頭の太字、インライン数式を、別のケースにする。
インライン数式は、行を組み直す段落の中にあるので、カテゴリは数式でも mode は `text` にする。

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

| ID | 表示の探し方 | 捉えたい崩れ |
|---|---|---|
| `text-title` | 上部の題名（`viewer-doc-title`） | 題名の取り違え（ページの上の許諾の文を題名にする）、字の大きさと太さ |
| `text-authors` | 上部の著者の欄（`viewer-doc-authors`） | 8 人の名前、所属、メールが、人ごとのまとまりを失って 1 つの段落に流れる。上付きの記号（∗†‡）の扱い |
| `text-abstract` | 概要の `p`（「The dominant sequence transduction」） | 行末のハイフンで分けた語の結合（「English-to-German」を「Englishto-German」にしない） |
| `text-heading-section` | `h2`（「Introduction」） | 節の番号と見出しの文字、見出しの深さ |
| `text-heading-subsubsection` | `h3` か `h4`（「Scaled Dot-Product Attention」） | 3 段の番号（3.2.1）の見出しの深さ |
| `text-paragraph-body` | `p`（「Recurrent neural networks, long short-term memory」） | 引用の番号（[13]、[7]、[35, 2, 5]）が落ちない、括弧が分かれない |
| `text-paragraph-run-in` | `p`（「The encoder is composed of a stack of」） | 段落の頭の太字の見出し（Encoder:）と、段落の中のインライン数式（N = 6、dmodel = 512） |
| `text-bullet-list` | `p` か `li`（「encoder-decoder attention」） | 箇条書きの記号と字下げ、項目が前後の段落とつながらない |
| `text-footnote` | `p`、`li`、`aside`（「TFLOPS for K80」） | 脚注の番号の上付きと、脚注が本文に混ざらない |
| `text-reference-item` | 参考文献の `li`（「Layer normalization」） | 項目の番号、斜体（arXiv preprint）、2 行目の字下げ |
| `text-reference-diacritics` | 参考文献の `li`（「Junyoung Chung」） | ダイアクリティカルマーク（Çaglar Gülçehre）が化けない、落ちない |

### 数式

| ID | 表示の探し方 | 捉えたい崩れ |
|---|---|---|
| `math-display-attention` | `div.equation`（「Attention」） | 分数の中の転置と平方根（QK^T / √d_k）、式の番号 (1) |
| `math-display-multihead` | `div.equation` か `p`（「MultiHead」） | 2 行の式（MultiHead の行と where head_i の行）の 2 行目が欠けない、添字と上付きの重なり（W_i^Q）。表示が別行数式にできず `p` になっても採点する |
| `math-display-ffn` | `div.equation`（「FFN」） | 下付き（W_1、b_1）と max、式の番号 (2) |
| `math-display-pe` | `div.equation`（「PE」） | 2 行の式と、入れ子の上付き（10000^{2i/d_model}）、添字の中のカンマ |
| `math-display-lrate` | `div.equation`（「lrate」） | 負の指数（d^{−0.5}）、アンダースコアを含む変数名、min、式の番号 (3) |
| `math-inline-projections` | `p`（「Where the projections are parameter matrices」） | 段落の中の集合（∈ ℝ^{d_model×d_k}）と、添字と上付きを組み合わせた記号。段落が次の段落とつながらない |
| `math-inline-scaling` | `p`（「The two most commonly used attention functions」） | 段落の中の分数と平方根（1/√d_k） |
| `math-inline-hidden-states` | `p,li`（「Recurrent models typically factor computation」） | 隠れ状態の添字（h_t、h_{t−1}）が落ちず、化けず、段落が前後の段落とつながらない |
| `math-inline-sequences` | `p,li`（「Most competitive neural sequence transduction models」） | 列の記法（x_1, ..., x_n）が落ちず、化けず、段落が前後の段落とつながらない |
| `math-inline-decoder` | `p,li`（「The decoder is also composed of a stack of」） | 段落の頭の太字（Decoder:）と位置の添字（i）が落ちず、化けず、段落が前後の段落とつながらない |
| `math-inline-dimensions` | `p,li`（「We call our particular attention」） | 次元の添字と平方根（d_k、√d_k）が落ちず、化けず、段落が前後の段落とつながらない |
| `math-inline-matrices` | `p,li`（「In practice, we compute the attention function」） | 行列の名前（Q、K、V）が落ちず、化けず、段落が前後の段落とつながらない |
| `math-inline-large-dk` | `p,li`（「the two mechanisms perform similarly」） | 添字と平方根の分数（1/√d_k）が落ちず、化けず、段落が前後の段落とつながらない |
| `math-inline-projection-dims` | `p,li`（「Instead of performing a single attention function」） | 下付きの単語（d_model）と添字（ページをまたぐ段落）が落ちず、化けず、段落が前後の段落とつながらない |
| `math-inline-footnote-sum` | `p,li`（「To illustrate why the dot products get large」） | 脚注の中の総和（Σ_{i=1}^{d_k} q_i k_i）と内積が落ちず、化けず、段落が前後の段落とつながらない |
| `math-inline-heads` | `p,li`（「parallel attention layers, or heads」） | 分数の添字（d_k = d_v = d_model/h）が落ちず、化けず、段落が前後の段落とつながらない |
| `math-inline-masking` | `p,li`（「Similarly, self-attention layers in the decoder」） | 箇条書きの中の −∞が落ちず、化けず、段落が前後の段落とつながらない |
| `math-inline-ffn-dims` | `p,li`（「While the linear transformations are the same」） | 下付きの単語（d_ff）が落ちず、化けず、段落が前後の段落とつながらない |
| `math-inline-embedding-scale` | `p,li`（「Similarly to other sequence transduction models, we use learned embeddings」） | 平方根（√d_model）が落ちず、化けず、段落が前後の段落とつながらない |
| `math-inline-positional` | `p,li`（「Since our model contains no recurrence and no convolution」） | 下付きの単語（d_model）が落ちず、化けず、段落が前後の段落とつながらない |
| `math-inline-wavelengths` | `p,li`（「is the position and」） | 関数の記法（PE_{pos+k}）、π、波長の範囲が落ちず、化けず、段落が前後の段落とつながらない |
| `math-inline-why-self-attention` | `p,li`（「In this section we compare various aspects」） | 列の記法と集合（x_i, z_i ∈ ℝ^d）が落ちず、化けず、段落が前後の段落とつながらない |
| `math-inline-complexity` | `p,li`（「A single convolutional layer with kernel width」） | 計算量の記法（O(n/k)、O(log_k(n))、O(k·n·d²)）が落ちず、化けず、段落が前後の段落とつながらない |
| `math-inline-adam` | `p,li`（「We used the Adam optimizer」） | ギリシャ文字の添字と負の指数（β_1、ϵ = 10^{−9}）が落ちず、化けず、段落が前後の段落とつながらない |
| `math-inline-warmup` | `p,li`（「This corresponds to increasing the learning rate linearly」） | 下付きの単語（warmup_steps）と負の指数が落ちず、化けず、段落が前後の段落とつながらない |
| `math-inline-dropout` | `p,li`（「We apply dropout」） | 段落の頭の太字（Residual Dropout）と P_dropが落ちず、化けず、段落が前後の段落とつながらない |
| `math-inline-label-smoothing` | `p,li`（「we employed label smoothing of value」） | 段落の頭の太字（Label Smoothing）と ϵ_lsが落ちず、化けず、段落が前後の段落とつながらない |
| `math-inline-en-fr` | `p,li`（「our big model achieves a BLEU score of 41.0」） | P_drop と分数（1/4）が落ちず、化けず、段落が前後の段落とつながらない |
| `math-inline-beam-alpha` | `p,li`（「For the base models, we used a single model」） | ギリシャ文字（α = 0.6）が落ちず、化けず、段落が前後の段落とつながらない |
| `math-inline-path-length` | `p,li`（「As noted in Table 1, a self-attention layer」） | 文字の変数（n、d）（ページをまたぐ段落）が落ちず、化けず、段落が前後の段落とつながらない |
| `math-inline-beam-length` | `p,li`（「We performed only a small number of experiments」） | ギリシャ文字（α）（ページをまたぐ段落）が落ちず、化けず、段落が前後の段落とつながらない |
| `math-inline-key-size` | `p,li`（「we observe that reducing the attention key size」） | 添字（d_k）が落ちず、化けず、段落が前後の段落とつながらない |
| `math-inline-parsing-model` | `p,li`（「We trained a 4-layer transformer with」） | 下付きの単語（d_model = 1024）が落ちず、化けず、段落が前後の段落とつながらない |

### 表

| ID | 表示の探し方 | 捉えたい崩れ |
|---|---|---|
| `table-1-html` | `figure#tab-1` | セルの中の数式（O(n²·d)、O(log_k(n))）、見出しのセルの折り返し（Sequential Operations）が別の行にならない |
| `table-2` | `figure#tab-2` の `.figure-frame` | 2 段の見出し（BLEU と Training Cost の下に EN-DE と EN-FR）、罫線、数値と指数（2.3 · 10^19） |
| `table-3` | `figure#tab-3` の `.figure-frame` | 行のまとまり（(A)〜(E)）と空のセル、最後の行（big）まで表の範囲に入る |
| `table-4-html` | `figure#tab-4` | 引用のリンクを含むセル、まとまりの間の罫線 |

### 図

| ID | 表示の探し方 | 捉えたい崩れ |
|---|---|---|
| `figure-1` | `figure#fig-1` の `.figure-frame` | PDF に埋め込まれたラスターの画像の範囲、キャプション |
| `figure-2` | `figure#fig-2` の `.figure-frame` | 2 枚の画像と、その上の見出しの文字（Scaled Dot-Product Attention、Multi-Head Attention）を 1 つの図にまとめる |
| `figure-3` | `figure#fig-3` の `.figure-frame` | 文字と線の多いベクターの図。図の上の節の見出し（Attention Visualizations）を図に入れない |
| `figure-4` | `figure#fig-4` の `.figure-frame` | 上下 2 段のベクターの図の範囲 |
| `figure-5` | `figure#fig-5` の `.figure-frame` | 細い線の多いベクターの図。ほかのページの文字を図に入れない |

### ケースの切り方の決まり

- PDF の範囲（`clip`）は、確かめる要素の全体が入り、隣の段落や見出しが入らないように、PDF の pt で決める。
  座標は PyMuPDF の文字のブロックと描画の範囲から求めた。
- 図と画像の表は、画素で比べる部分（`visualClip`）を、キャプションと見出しを除いた本体だけにする。
- 表示の側は、CSS のセレクターと、要素が含む文字（`hasText`）で探す。
  コアの出力に PDF の座標を足さずに済み、コアを変えてもロケーターが壊れにくいため（ADR-0016）。
- 表示に見つからないケースは 0 点にする。
  変換が崩れたのか、ロケーターが古くなったのかは、報告の注記（「表示に見つからない」とその理由）で見分ける。
- 次のページへ続く段落は、続きの部分を `continuation`（ページと範囲）に書き、PDF の切り抜きを上下に積んで 1 枚にする。
  表示では 1 つの段落なので、片方のページだけを切ると、表示にだけ文字が多いように見えて点が下がるため。
  `math-inline-projection-dims`、`math-inline-path-length`、`math-inline-beam-length` がこれにあたる。
- ケースを足すときは、attention.json に足し、この文書の表に行を足す（手順は README.md「ケースを足す」）。

## 再現性

| 固定するもの | どう固定するか |
|---|---|
| 論文の PDF | URL と sha256 |
| 採点のスクリプトの依存 | `score.py` の PEP 723 の宣言（Python 3.13、PyMuPDF、OpenCV、NumPy の版） |
| 表示 | `npm ci` の Playwright の Chromium、viewport 1280 × 800、`deviceScaleFactor` 1、配色はライト、動きを減らす設定 |
| 採点の基準 | RUBRIC.md の版。`run.json` に残る |
| VLM | モデルの名前を `vlm.json` と `run.json` に残す |

- ルールの点は、同じ機械と同じ commit なら同じになる。
- VLM の点は、同じ入力でも実行のたびに少し変わる。
- viewer はフォントを同梱しないので、CI（ubuntu-latest）と macOS では本文の字の形が違い、ルールの点も違う。
  点は同じ機械で、変更の前後を比べる。

## 時間

1 回の実行の目標は 1 分以内（設計書 14 章「見た目」）。
2026-12-06 に macOS の手元で、53 ケースの `npm run bench:visual` の全体（ビルドを含む）が 41.2 秒だった。

| 段 | 時間 |
|---|---:|
| PDF の切り抜き（撮影と並列） | 2.0 秒 |
| 表示の撮影 | 8.9 秒 |
| ルールの採点 | 0.6 秒 |
| VLM（53 件、同時 16） | 30.0 秒 |
| 報告 | 0.1 秒 |

ケースが増えて 1 分を超えそうなら、`--concurrency` を上げる前に、同じ崩れ方を確かめるケースをまとめる。

初回だけ、PDF の取得と、`uv` の依存の取得（約 100 MB）の時間が足される。

## 基準の点

2026-12-06 に、PR #42 の作業中の commit（53 ケース）で、macOS の手元で測った点（RUBRIC.md 版 2、VLM は sonnet、同時 16）。

| | 総合の点 | 評価 | ケース |
|---|---:|:---:|---:|
| 全体 | 80.5 | B | 53 |
| 文字 | 84.6 | B | 11 |
| 数式 | 86.9 | B | 33 |
| 表 | 77.7 | B | 4 |
| 図 | 72.6 | C | 5 |

点の低いケースと、同じ日の report.html の印と VLM の理由から見えた崩れ。

| ID | 総合の点 | 見えた崩れ |
|---|---:|---|
| `math-display-multihead` | 26.1 | 2 行目の「where head_i = …」が表示にない |
| `text-authors` | 48.4 | 著者、所属、メールが 1 つの段落に続けて並ぶ |
| `figure-5` | 57.7 | 図の上に、1 ページ目の著者の欄の断片が入る |
| `figure-3` | 58.8 | 図の枠に節の見出し「Attention Visualizations」が入り、図の位置がずれる |
| `math-inline-projections` | 59.2 | 次の段落（In this work we employ h = 8 …）が同じ段落につながる |

ほかに、次の崩れが見えている。

- `text-abstract`：「English-to-German」が「Englishto-German」になる。
- `table-3`：表の画像に最後の行（big）がない。
- `math-inline-dimensions`、`math-inline-embedding-scale`：インライン数式の平方根の記号が消え、上の線だけになる。
- `math-inline-wavelengths`：文の最後の「PE_pos」が表示にない。
- `math-inline-footnote-sum`、`text-footnote`：脚注の番号が上付きにならない。

## 限界

- 論文は 1 本で、2 段組みの論文、和文の論文、スキャンした PDF は含まない。
- ケースの範囲は人が決めたもので、ケースの外の崩れ（ケースにしていない段落の欠けなど）は捉えない。
  ページ全体の崩れは `npm run e2e:real` の表示の崩れの検査で見る。
- `text` のケースは、行を組み直すので、行間と段落の間隔は比べない。
- VLM の点は揺れ、見誤ることもある（ないはずの差を理由に書くことがある）。
  点だけで判断せず、印と画像で確かめる。
