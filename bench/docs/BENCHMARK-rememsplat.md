# 見た目のベンチマーク：rememsplat

新しい TeX Live の pdfTeX で作った 2 段組みの論文で、数式が元の PDF と同じに見えるかを比べるベンチマークである（ADR-0016、設計書 14 章「見た目」）。
[cases/](../../cases/README.md) の `20261212-rememsplat-math` の崩れを捉えるために足した。
評価の流れ、採点の方法、ケースの切り方の決まりは attention と同じで、[BENCHMARK.md](BENCHMARK.md) に書く。
この文書には、論文、ケース、基準の点だけを書く。

| 知りたいこと | 正本 |
|---|---|
| 評価の流れと方法、ケースの切り方 | [BENCHMARK.md](BENCHMARK.md) |
| 採点式、重み、評価の区切り | [RUBRIC.md](RUBRIC.md) |
| 各ケースの PDF 範囲と表示側のロケーター | [quality/benchmarks/rememsplat.json](../quality/benchmarks/rememsplat.json) |

下の「ケース」の表が rememsplat.json と一致しないと、`benchmark-doc.test.ts` が失敗する。

```sh
npm run bench:quality -- --benchmark rememsplat
```

## 基準の論文

- An ほか「Feed-Forward Long Sequence Streaming 3D Gaussian Splatting with Token Memory Retrieval」、arXiv 2612.17335v1（<https://arxiv.org/pdf/2612.17335v1>）。
- US Letter（612 × 792 pt）の CVPR 形式の 2 段組みで、本文の後に 1 段の見出しの補足資料が続く（2026-12-12 に PyMuPDF で確認した）。
  - 本文は Times（NimbusRomNo9L）で、数式は Computer Modern（CMMI、CMSY、CMEX、CMBX、MSBM）で組まれている。
  - CMEX の ToUnicode は、TeX Live の pdfTeX の `TeX-cmex10-builtin` で、大きな括弧と大きな演算子が異体字セレクター（U+FE01〜U+FE04）付きの文字になる（`\bigl(` が U+0028 U+FE01）。
    `\Big\|` は、U+20E6 の伸ばす部品を縦に積んで描かれる。
  - 太字のベクトル（`\mathbf{K}_k^v`）が多く、太字の英字は CMBX10 で組まれる。
    `\mathbf{Z}_k^{\text{mem}}` のように、本文のフォントの上付きと数式のフォントの下付きが同じ x から始まる添字がある。
  - 段の幅いっぱいの別行数式では、式の番号が次の行の右端に置かれる（式 (11)）。
- PDF は URL と sha256（rememsplat.json の `source`）で固定し、取得とキャッシュは attention と同じく `~/.cache/paper2html/papers/` に置いてコミットしない。
  報告の HTML には論文の切り抜きが入るので、外部には公開しない。

## ケース

カテゴリは文字（0）、数式（11）、表（0）、図（0）の 11 ケース。

対象の選定方針は次のとおりである。

- **cases/ に記録した崩れを、崩れ方ごとに 1 つ以上のケースにする。**
  異体字セレクター付きの CMEX、太字の英字の添字、重なる上付きと下付き、部品を積んだ ‖、行と同じ高さにない式の番号の 5 つである。
- **崩れていない別行数式も 1 つ入れる**（`math-display-kmeans`）。
  直したときに、ほかの式を崩していないかを見るため。

| ID | ページ | mode | 確かめること |
|---|---|---|---|
| `math-inline-gaussian` | 3 | text | インライン数式：太字の英字の添字（G_i、c_i）、μ、R の指数 |
| `math-inline-chunks` | 3〜4 | text | インライン数式：太字の英字の上下の添字（K_k^v、P_k^v）（次のページへ続く段落） |
| `math-inline-token-memory` | 5 | text | インライン数式：本文のフォントの上付きと下付きが重なる添字（Z_k^mem、Z_k^sel） |
| `math-display-kmeans` | 4 | math | 別行数式（太字の英字の添字、R の指数、式の番号） |
| `math-display-memory-decoder` | 5 | math | 別行数式（異体字セレクター付きの \bigl(、本文のフォントの上付きと下付きが重なる Z_k^mem） |
| `math-display-coverage` | 5 | math | 別行数式（異体字セレクター付きの CMEX の \bigl(、アクセントの付いた太字） |
| `math-display-new-loss` | 5 | math | 別行数式（異体字セレクター付きの CMEX の ∑ と \bigl(、⊙） |
| `math-display-reg-loss` | 6 | math | 別行数式（部品を積んだ大きな ‖、∑、⊙） |
| `math-display-refine-loss` | 6 | math | 別行数式（∑ の分数の重み、合字の添字 refine） |
| `math-display-stream-loss` | 6 | math | 2 行の別行数式（行の間の式の番号） |
| `math-display-features` | 13 | math | 別行数式（異体字セレクター付きの \bigl(、集合の上下の添字） |

表示側の探し方は attention と同じ決まりに従う（段落は `p`、別行数式は `#eq-N`）。
別行数式にならずに段落へ流し込まれる式（式 (10)〜(12)）は、`p` も探し、段落になっても採点する。

## 基準の点

以下は、2026-12-12 にクラウドの Linux のコンテナ（Chrome for Testing 158.0.8127.88。Playwright が求める版ではなく、コンテナに入っていた版）で `--no-vlm` で流した、ルールの点である（RUBRIC.md 版 2）。
VLM の点は、agy も claude も使えない環境だったので測っていない。
「直す前」は main の d9e43ff、「直した後」は cases/ の `20261212-rememsplat-math` を直した変更である。

| ケース | 直す前 | 直した後 |
|---|---:|---:|
| `math-inline-gaussian` | 89.1 | 88.8 |
| `math-inline-chunks` | 89.5 | 89.5 |
| `math-inline-token-memory` | 96.2 | 96.0 |
| `math-display-kmeans` | 95.9 | 95.9 |
| `math-display-memory-decoder` | 59.1 | 88.7 |
| `math-display-coverage` | 60.0 | 89.9 |
| `math-display-new-loss` | 62.1 | 80.6 |
| `math-display-reg-loss` | 66.8 | 82.2 |
| `math-display-refine-loss` | 14.5 | 46.8 |
| `math-display-stream-loss` | 28.1 | 78.5 |
| `math-display-features` | 65.9 | 90.1 |
| 全体 | 66.1 | 84.3 |

インライン数式の 3 ケースは、直す前も点が高い。
直す前の表示では、太字の英字が本文の太字の文字として数式の隣に並び、見た目は PDF に近いためである。
ルールの点は、見える文字と位置で比べるので、数式の中身（`render.json` の `mathText`）の違いを数えない。
直す前の `mathText` は `G={Gi} i} σi∈[0,1)` で、`\mathbf{G}_i` の G と `\mu_i \in \mathbb{R}^3` が数式から抜けていた。

`math-display-refine-loss` が低いのは、式 (11) の `,` の後の `\quad` の空きが表示で詰まり、式の番号が PDF では次の行にあるのに表示では同じ行にあるためである。
