# 見た目のベンチマーク：nemotron

刷られた目次、ベクターのグラフ、本文に並ぶ大きな表のある 60 ページの技術報告で、節の見出し、数式、図、表が元の PDF と同じに見えるかを比べるベンチマークである（ADR-0016、設計書 14 章「見た目」）。
[cases/](../../cases/README.md) の `20261225-nemotron-structure` と `20261225-nemotron-rest` の崩れを捉えるために足した。
評価の流れ、採点の方法、ケースの切り方の決まりは attention と同じで、[BENCHMARK.md](BENCHMARK.md) に書く。
この文書には、論文、ケース、基準の点だけを書く。

| 知りたいこと | 正本 |
|---|---|
| 評価の流れと方法、ケースの切り方 | [BENCHMARK.md](BENCHMARK.md) |
| 採点式、重み、評価の区切り | [RUBRIC.md](RUBRIC.md) |
| 各ケースの PDF 範囲と表示側のロケーター | [quality/benchmarks/nemotron.json](../quality/benchmarks/nemotron.json) |

下の「ケース」の表が nemotron.json と一致しないと、`benchmark-doc.test.ts` が失敗する。

```sh
npm run bench:quality -- --benchmark nemotron
```

## 基準の論文

- Wang ほか「Nemotron-Cascade: Scaling Cascaded Reinforcement Learning for General-Purpose Reasoning Models」、arXiv 2512.13607v2（<https://arxiv.org/pdf/2512.13607v2>）。
- A4 の 1 段組みで 60 ページある（2026-12-25 に確認した）。
  - 2〜3 ページに目次が刷られている。
  - 付録が参考文献より前にある。
  - 数式のフォントの ToUnicode は、LaTeX の cmap パッケージの `TeX-MI`、`TeX-OMS`、`TeX-MEX` で、数式の英字が数学用の英字（U+1D400〜）、CMEX の異体字セレクターが U+FE00 からになる（2026-12-26 に PyMuPDF で確認した）。
  - 1 ページ目に、キャプションのないベクターのグラフが 2 つある。
- PDF は URL と sha256（nemotron.json の `source`）で固定し、取得とキャッシュは attention と同じく `~/.cache/paper2html/papers/` に置いてコミットしない。
  報告の HTML には論文の切り抜きが入るので、外部には公開しない。

## ケース

カテゴリは文字（4）、数式（6）、表（2）、図（2）の 14 ケース。

対象の選定方針は次のとおりである。

- **直した崩れを、崩れ方ごとに 1 つ以上のケースにする。**
  直していない崩れは、段落に流れ込む 2 つの式だけをケースにした。
  残り（箇条書きの割れ、プログラムの字下げ）は `cases/20261225-nemotron-rest/README.md` に記録し、直すときにケースを足す。
- **崩れていない箇所も入れる**（`text-abstract`、`table-repair-length`）。
  直したときに、ほかを崩していないかを見るため。

| ID | ページ | mode | 確かめること |
|---|---|---|---|
| `text-abstract` | 1 | text | 概要（崩れていない箇所） |
| `text-heading-intro` | 4 | text | 刷られた目次のある論文の、本文の節の見出し |
| `text-heading-appendix` | 39 | text | 参考文献より前の付録の節の見出し |
| `text-bold-phrase` | 21 | text | 途中の太字の語句が 2 行にまたがる段落 |
| `math-inline-policy` | 15 | text | インライン数式：数学用の英字の ToUnicode（G、π_θ） |
| `math-display-bradley-terry` | 15 | math | 別行数式（分数、数学用の英字の ToUnicode、番号なし） |
| `math-display-rm-loss` | 16 | math | 別行数式（0 から始まる異体字セレクターの \bigl[、添字の中の上付き） |
| `math-display-swe-reward` | 26 | math | 4 行の場合分け（部品を積んだ波括弧、式の番号） |
| `math-display-grpo` | 15 | math | 段の幅いっぱいの別行数式（分数の中の ∑、語を挟んだ 2 つの式） |
| `math-display-if-reward` | 20 | math | 段の幅いっぱいの別行数式（2 行の場合分けと分数を語でつないだ式） |
| `table-repair-length` | 36 | table | 列にまたがる見出しと縦の罫線のある表（崩れていない箇所） |
| `table-codeforces` | 51 | raster | 行の中に小さい行のある 1 ページの表（画像にする） |
| `figure-results-overview` | 1 | raster | キャプションのないベクターのグラフ（1 ページ目の結果の一覧） |
| `figure-1` | 4 | raster | ベクターのグラフ（太字の目盛りの数字）とキャプション |

別行数式にならずに段落へ流し込まれる式（`math-display-grpo`、`math-display-if-reward`）は、`p` も探し、段落になっても採点する。

## 基準の点

2026-12-26 に手元の Mac（Chrome for Testing 159.0.8154.6）で `--no-vlm` で流した、ルールの点である（RUBRIC.md 版 5）。
VLM の点は測っていない。
「直す前」は main の f2b1c4a、「直した後」は cases/ の `20261225-nemotron-structure` を直した変更である。

| ケース | 直す前 | 直した後 |
|---|---:|---:|
| `text-abstract` | 99.9 | 99.9 |
| `text-heading-intro` | 77.6 | 83.8 |
| `text-heading-appendix` | 77.1 | 84.2 |
| `text-bold-phrase` | 63.3 | 100.0 |
| `math-inline-policy` | 99.1 | 98.8 |
| `math-display-bradley-terry` | 0.0 | 95.6 |
| `math-display-rm-loss` | 0.0 | 90.7 |
| `math-display-swe-reward` | 7.7 | 70.9 |
| `math-display-grpo` | 41.3 | 39.8 |
| `math-display-if-reward` | 44.2 | 55.5 |
| `table-repair-length` | 88.0 | 88.0 |
| `table-codeforces` | 0.0 | 89.1 |
| `figure-results-overview` | 35.0 | 92.2 |
| `figure-1` | 34.2 | 95.5 |
| 全体 | 47.5 | 87.4 |

0 点は、表示にその要素が見つからなかったことを表す。
`math-inline-policy` は、直す前も点が高い。
ルールの点は見える文字と位置で比べるので、数式の英字が `\text{𝐺}` として描かれていたことを数えないためである。
`math-display-swe-reward` は、PDF と行の間隔と本文のフォントが違うので 70.9 にとどまるが、4 行の場合分けは欠けずに並ぶ。
