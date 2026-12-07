# 見た目のベンチマーク：dpo

大きな別行数式と、上付きと下付きの重なったインライン数式の多い論文で、元の PDF と viewer の表示がどれだけ同じに見えるかを比べるベンチマークである（ADR-0016、設計書 14 章「見た目」、issue #87）。
評価の流れ、採点の方法、ケースの切り方の決まりは attention と同じで、[BENCHMARK.md](BENCHMARK.md) に書く。
この文書には、論文、ケース、基準の点だけを書く。

| 知りたいこと | 正本 |
|---|---|
| 評価の流れと方法、ケースの切り方 | [BENCHMARK.md](BENCHMARK.md) |
| 採点式、重み、評価の区切り | [RUBRIC.md](RUBRIC.md) |
| 各ケースの PDF 範囲と表示側のロケーター | [quality/benchmarks/dpo.json](../quality/benchmarks/dpo.json) |

下の「ケース」の表が dpo.json と一致しないと、`benchmark-doc.test.ts` が失敗する。

```sh
npm run bench:quality -- --benchmark dpo
```

## 基準の論文

- Rafailov ほか「Direct Preference Optimization: Your Language Model is Secretly a Reward Model」、arXiv 2305.18290v3（<https://arxiv.org/pdf/2305.18290v3>）。
- US Letter（612 × 792 pt）の 27 ページで、NeurIPS の 1 段組みである（2026-12-07 に PyMuPDF で確認した）。
  - 文字：3 列 2 段に並ぶ著者欄、節と小節の見出し、段落の頭の太字の見出し、定義と定理の段落、番号の参考文献。
  - 数式：本文（3〜6 ページ）に、番号つきの別行数式 10 個と番号のない別行数式 1 個がある。
    大きな丸括弧と角括弧、入れ子の分数、総和の下の添字、下の波括弧と説明の文字（underbrace）を含む。
    インライン数式も、集合の記法に上付きと下付きが重なるもの（{x^(i), y_w^(i), y_l^(i)}_{i=1}^N）と、log の中の分数が多い。
  - 表：本文に 2 つ（Table 1、2）で、どちらも本文が左に回り込む小さな表である。
    付録の Table 3〜10 は、生成の例を並べた文字の表である。
  - 図：5 つ。
    Figure 1 と 5 はラスター画像、Figure 2〜4 はベクターのグラフで、Figure 5 は本文が左に回り込む。
- PDF は URL と sha256（dpo.json の `source`）で固定し、取得とキャッシュは attention と同じく `~/.cache/paper2html/papers/` に置いてコミットしない。
  報告の HTML には論文の切り抜きが入るので、外部には公開しない。

## ケース

カテゴリは文字（15）、数式（21）、表（2）、図（5）の 43 ケース。

対象の選定方針は次のとおりである。

- **本文の別行数式はすべてケースにする。**
  番号つきの 10 個と、番号のない勾配の式（下の波括弧が 3 つある 2 行の式）である。
- **インライン数式は、崩れ方の違う段落を選ぶ。**
  上付きと下付きの重なり、log の中の分数、アクセント（r̂）、総和を含む exp、定理の中の分数を、別々のケースに分けた（10 件）。
- **回り込みとページをまたぐ段落を捉える。**
  表の左に回り込む段落（`text-paragraph-wrap-table`、`text-paragraph-wrap-table-2`）は、矩形 1 つで囲めないので、同じページの 2 つの範囲を `continuation` に書いて 1 枚にする。
  図をまたいで次のページへ続く段落（`text-paragraph-body`、`text-paragraph-cross-page`）も 2 つの範囲で書く。
- **表と図は、本文のものをすべてケースにし、付録の図を 2 つ足す。**
  付録の文字の表は、生成の例であり、本文の表と崩れ方が違うので入れていない。

| ID | ページ | mode | 確かめること |
|---|---|---|---|
| `text-title` | 1 | text | 2 行の題名 |
| `text-authors` | 1 | text | 著者の欄（横に並ぶ名前、所属の記号、メール） |
| `text-abstract` | 1 | text | 概要の段落 |
| `text-heading-section` | 1 | text | 節の見出し |
| `text-heading-subsection` | 5 | text | 小節の見出し |
| `text-heading-question` | 8 | text | 疑問符で終わる小節の見出し |
| `text-paragraph-body` | 1〜2 | text | 本文の段落（番号の引用、図をまたいで次のページへ続く） |
| `text-paragraph-run-in` | 3 | text | 段落の頭の太字の見出し（Reward Modelling Phase:） |
| `text-paragraph-cross-page` | 7〜8 | text | 図をまたいで次のページへ続く段落（Evaluation.） |
| `text-paragraph-wrap-table` | 9 | text | 右に表を回り込む段落（Table 1 の左） |
| `text-paragraph-wrap-table-2` | 10 | text | 途中から右に表を回り込む段落（Table 2 の左） |
| `text-definition` | 5 | text | 定義の段落（Definition 1.） |
| `text-footnote` | 1 | text | 脚注 |
| `text-reference-item` | 11 | text | 参考文献の項目（番号、斜体の誌名） |
| `text-reference-diacritics` | 11 | text | 参考文献の項目（ダイアクリティカルマーク、URL） |
| `math-display-bt` | 3 | math | 別行数式（分数、≻、式の番号） |
| `math-display-reward-loss` | 3 | math | 別行数式（添字の組、大きな角括弧、式の番号） |
| `math-display-rl-objective` | 3 | math | 別行数式（max の下の添字、KL、式の番号） |
| `math-display-optimal-policy` | 4 | math | 別行数式（1/Z(x)、大きな丸括弧の中の分数） |
| `math-display-reparam` | 4 | math | 別行数式（log の中の分数） |
| `math-display-bt-policy` | 4 | math | 別行数式（入れ子の分数、exp） |
| `math-display-dpo-loss` | 4 | math | 別行数式（DPO の目的関数、σ の中の 2 つの分数） |
| `math-display-gradient` | 5 | math | 別行数式（下の括弧と説明の文字、2 行、番号なし） |
| `math-display-projection` | 6 | math | 別行数式（総和の下の添字、exp の中の分数） |
| `math-display-partition` | 6 | math | 別行数式（下の括弧と説明の文字、= 1） |
| `math-display-ppo` | 6 | math | 別行数式（下の括弧 2 つ、max の下の添字） |
| `math-inline-dataset` | 3 | text | インライン数式：集合の記法と上付きと下付きの重なり（{x^(i), y_w^(i), y_l^(i)}_{i=1}^N） |
| `math-inline-logistic` | 3 | text | インライン数式：ギリシャ文字の添字と期待値（r_ϕ、E_{x,y∼D}） |
| `math-inline-kl-constraint` | 4 | text | インライン数式：下付きの単語（π_ref、π_SFT）（別行数式の後の段落） |
| `math-inline-partition` | 4 | text | インライン数式：総和と分数を含む exp（Z(x) = Σ_y …） |
| `math-inline-reward-hat` | 5 | text | インライン数式：アクセント（r̂_θ）と log の中の分数 |
| `math-inline-dpo-outline` | 5 | text | インライン数式：集合の記法、arg max、∼ |
| `math-inline-reparam` | 5 | text | インライン数式：log の中の分数（行の高さを超える） |
| `math-inline-theorem` | 6 | text | インライン数式：定理の段落の中の分数（Theorem 1.） |
| `math-inline-projection` | 6 | text | インライン数式：関数の記法と log の中の分数（f(r; π_ref, β)） |
| `math-inline-tasks` | 7 | text | インライン数式：集合の記法と不等式（p(positive \| x, y_w) > …） |
| `table-1` | 9 | table | 本文が左に回り込む小さな表（2 段の見出し） |
| `table-2` | 10 | table | 本文が左に回り込む小さな表（行のまとまり、- のセル） |
| `figure-1` | 2 | raster | ラスター画像の図（流れ図）と長いキャプション |
| `figure-2` | 7 | raster | ベクターの図（左右 2 つのグラフ、凡例） |
| `figure-3` | 8 | raster | ベクターの図（左右 2 つのグラフ、線が多い） |
| `figure-4` | 23 | raster | 付録のベクターの図（左右 2 つのグラフ） |
| `figure-5` | 27 | raster | 本文が左に回り込むラスター画像の図 |

表示側の探し方は attention と同じ決まりに従う。
別行数式は、今の変換で `div.equation` になるものは id（`#eq-1` など）で探す。
画像にした別行数式は文字を持たず、`hasText` で探せないためである。
今の変換で段落になる式（2）と（3）は `#eq-2, p` と式の番号の文字で、番号のない勾配の式は `div.equation, p` と説明の文字（higher weight when reward estimate）で探し、別行数式に直っても同じロケーターで見つかるようにした。

## 時間

2026-12-07 に手元の macOS 環境で、`--judge claude --concurrency 16` で流した全体（`run.json` の `timingsMs.total`）は 53.6 秒だった（表示の撮影 26.5 秒、VLM 22.8 秒）。

## 基準の点

以下は、2026-12-07 に commit 454ea29（変換は main の e144b0d と同じで、撮影で上部のバーを隠す 8abff72 を含む）を手元の macOS 環境で計測した基準の点である（RUBRIC.md 版 2、VLM は `--judge claude`（sonnet、同時 16））。
agy は、同じ日に利用枠の上限（Individual quota reached）で失敗したので、claude で採点した。

| | 総合点 | 評価 | ケース数 |
|---|---:|:---:|---:|
| 全体 | 60.7 | C | 43 |
| 文字 | 78.1 | B | 15 |
| 数式 | 60.7 | C | 21 |
| 表 | 30.5 | D | 2 |
| 図 | 73.7 | C | 5 |

90 点に届かなかったケースと、同日の report.html で確認できた崩れを、原因の近いものにまとめると次のとおりである。

- **画像にした別行数式**（`math-display-bt` 70.3、`math-display-reparam` 76.7、`math-display-bt-policy` 76.3、`math-display-dpo-loss` 66.0、`math-display-optimal-policy` 49.0、`math-display-projection` 55.2、`math-display-partition` 41.4、`math-display-ppo` 57.2）
  - 式（1）と（4）〜（10）は TeX に組めず、PDF を描いた画像になる。
    VLM はおおむね同じに見えると判定する（75〜100 点）が、MathML の文字がないので、ルールの記号の一致（`symbol_sim`）が 0 に近くなる。
  - 画像の範囲が式の上下の行まで広がる。
    式（4）の画像には後の「where Z(x) = …」の 2 行が、式（8）〜（10）の画像には前の行の一部が入る。
  - 画像の中に PDF の式の番号が残ったうえで、viewer が式の番号をもう 1 つ付けるので、（4）と（9）は番号が二重に出る。
- **段落になる別行数式**（`math-display-gradient` 5.6、`math-display-rl-objective` 30.5、`math-display-reward-loss` 78.4）
  - 番号のない勾配の式は、下の波括弧の説明の文字だけが 1 つの段落になり、式の本体は別の段落に割れる。
  - 式（3）は段落になり、max の下の添字 π_θ が max の文字の間に入って「mπax」になり、θ は次の段落の頭に出る。
  - 式（2）は段落の中のインライン数式になり、番号が式の直後に付く。
- **インライン数式の上付きと下付きの重なりで段落が切れる**（`math-inline-tasks` 17.8、`math-inline-dataset` 47.5、`math-inline-partition` 68.4）
  - {x^(i), y_w^(i), y_l^(i)}_{i=1}^N の行で段落が終わり、上付きの N と下付きの i=1 がそれぞれ別の段落になり、閉じ波括弧が消える。
    「Tasks.」の段落は 1 行目だけになる。
  - 「where Z(x) = Σ_y … exp(1/β r(x, y))」の行は式（4）の画像に入り、段落から消える。
- **定義、定理、段落の頭の太字の見出しで段落が分かれない**（`text-definition` 43.2、`math-inline-theorem` 58.3、`math-inline-dpo-outline` 63.0、`math-inline-reward-hat` 57.7、`math-inline-reparam` 75.7）
  - 「Definition 1.」「Lemma 1.」「Theorem 1.」「DPO outline.」が前の段落の続きになる。
  - log の中の分数（r̂_θ(x, y) = β log π_θ(y|x)/π_ref(y|x)、r∗(x, y) = β log π∗_θ(y|x)/π_ref(y|x)）が段落から消え、分子の上付きの ∗ が「objectiv∗e」のように前の行の語に入る。
    r̂ のハットは「r^θ」の形に崩れる。
- **本文が回り込む表と図**（`table-2` 7.4、`table-1` 53.5、`figure-5` 43.3、`text-paragraph-wrap-table` 60.0、`text-paragraph-wrap-table-2` 59.3）
  - Table 2 の本体は表にならず、列の見出し（DPO SFT PPO-1）と行が回り込む段落の文の間に入る。
  - Table 1 と 2 のキャプションは 1 行目だけが残り、2 行目からは本文の段落になる。
  - 回り込む段落は表の横の部分で切れ、表の下の全幅の行が別の段落になる。
  - Figure 5 の図の範囲が左の本文の段まで広がり、本文が図の画像に入る。
    キャプションは 1 行目だけになる。
- **見出し**（`text-heading-question` 0.0）
  - 「6.1 How well can DPO optimize the RLHF objective?」と「6.2 Can DPO scale to real preference datasets?」は見出しにならず段落になる（同じ節の 6.3 と 6.4 は見出しになる）。
- **ベクターの図**（`figure-3` 71.2、`figure-2` 79.1、`figure-4` 82.1）
  - 図の中身はそろうが、縦に回した軸ラベル（Reward、Win rate）が欠け、凡例の小さい字が掠れる（Pythia の i）。
    ルールの点（61〜64）は、ベクターの図の SSIM が attention と同じく低めに出ることも効いている。
- **著者の欄と題名の字の形**（`text-authors` 72.7、`text-title` 83.1、`text-reference-diacritics` 85.1）
  - 3 列 2 段の著者の並びが 1 つの段落に流れ、太字と記号の上付きが失われる。
  - 題名は太字のセリフ体ではなく、サンセリフ体で出る。
  - 参考文献の URL が等幅にならず、ぶら下げの字下げがない。
