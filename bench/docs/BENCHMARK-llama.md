# 見た目のベンチマーク：llama

2 段組みの論文で、元の PDF と viewer の表示がどれだけ同じに見えるかを比べるベンチマークである（ADR-0016、設計書 14 章「見た目」、issue #87）。
評価の流れ、採点の方法、ケースの切り方の決まりは attention と同じで、[BENCHMARK.md](BENCHMARK.md) に書く。
この文書には、論文、ケース、基準の点だけを書く。

| 知りたいこと | 正本 |
|---|---|
| 評価の流れと方法、ケースの切り方 | [BENCHMARK.md](BENCHMARK.md) |
| 採点式、重み、評価の区切り | [RUBRIC.md](RUBRIC.md) |
| 各ケースの PDF 範囲と表示側のロケーター | [quality/benchmarks/llama.json](../quality/benchmarks/llama.json) |

下の「ケース」の表が llama.json と一致しないと、`benchmark-doc.test.ts` が失敗する。

```sh
npm run bench:quality -- --benchmark llama
```

## 基準の論文

- Touvron ほか「LLaMA: Open and Efficient Foundation Language Models」、arXiv 2302.13971v1（<https://arxiv.org/pdf/2302.13971v1>）。
- A4（595 × 842 pt）の 27 ページで、本文は 2 段組み、付録は 1 段組みである（2026-12-07 に PyMuPDF で確認した）。
  - 文字：4 行の著者欄、左の段だけの概要、節と小節の見出し、段落の頭の太字の見出し（English CommonCrawl [67%]. など）、箇条書き、著者と年の形式の参考文献。
  - 数式：別行数式は 2 つ（Wh と tCO2eq の式）だけで、インライン数式は添字と分数が少しある。
  - 表：16 個。
    段の中の表（Table 1、4〜8、10〜14）と全幅の表（Table 2、3、9、15、16）があり、多くは行の見出しを縦に結合した行のまとまり（PaLM、LLaMA）を持つ。
  - 図：3 つ。
    Figure 1（右の段の折れ線のグラフ）と Figure 2（全幅の 2 段 3 列のグラフ）はベクターで、Figure 3 は文字と罫線だけの図である。
- PDF は URL と sha256（llama.json の `source`）で固定し、取得とキャッシュは attention と同じく `~/.cache/paper2html/papers/` に置いてコミットしない。
  報告の HTML には論文の切り抜きが入るので、外部には公開しない。

## ケース

カテゴリは文字（17）、数式（6）、表（7）、図（3）の 33 ケース。

対象の選定方針は次のとおりである。

- **2 段組みに特有の崩れを捉えるケースを優先する。**
  左の段から右の段へ続く段落（`text-paragraph-column-break`）、右の段の表をまたいで続く段落（`text-paragraph-column-float`）、図をまたいで右の段へ続く段落（`math-inline-adam`）、段をまたぐ参考文献の項目（`text-reference-column-break`）は、同じページの 2 つの範囲を `continuation` に書いて 1 枚にする。
- **図と別行数式はすべてケースにする。**
  図 3 つと、別行数式 2 つである。
  インライン数式は、添字か分数を含む段落から崩れ方の違う 4 つを選んだ。
- **表は形の違うものを 7 つ選ぶ。**
  段の中か全幅か、行のまとまりの有無、2 段の見出し、上付きと下付きの有無で選んだ。

| ID | ページ | mode | 確かめること |
|---|---|---|---|
| `text-title` | 1 | text | 題名 |
| `text-authors` | 1 | text | 著者の欄（4 行の名前と所属） |
| `text-abstract` | 1 | text | 概要の段落（左の段、行末のハイフン） |
| `text-heading-section` | 1 | text | 節の見出し |
| `text-heading-subsection` | 2 | text | 小節の見出し |
| `text-heading-two-line` | 6 | text | 2 行に折り返した小節の見出し |
| `text-heading-appendix` | 18 | text | 付録の節の見出し（英字の番号） |
| `text-paragraph-body` | 1 | text | 本文の段落（著者と年の引用） |
| `text-paragraph-column-break` | 1 | text | 左の段から右の段へ続く段落 |
| `text-paragraph-column-float` | 2 | text | 右の段の表をまたいで続く段落 |
| `text-paragraph-run-in` | 2 | text | 段落の頭の太字の見出し（English CommonCrawl [67%].） |
| `text-bullet-list` | 4 | text | 箇条書きの項目 |
| `text-footnote` | 1 | text | 脚注（題名の脚注とメール） |
| `text-reference-item` | 12 | text | 参考文献の項目（著者と年の形式） |
| `text-reference-italic` | 12 | text | 参考文献の項目（斜体の arXiv preprint） |
| `text-reference-diacritics` | 12 | text | 参考文献の項目（ダイアクリティカルマーク） |
| `text-reference-column-break` | 12 | text | 左の段から右の段へ続く参考文献の項目 |
| `math-display-wh` | 10 | math | 段の下端の別行数式（×、括弧の中の語） |
| `math-display-co2` | 10 | math | 別行数式（下付きの 2、×） |
| `math-inline-adam` | 3 | text | インライン数式：ギリシャ文字の添字（β_1 = 0.9）（図をまたいで右の段へ続く段落） |
| `math-inline-swiglu` | 3 | text | インライン数式：分数（2/3 4d）と段落の頭の太字 |
| `math-inline-completion` | 4 | text | インライン数式：条件つき確率の比（P(completion\|context)） |
| `math-inline-carbon` | 10 | text | インライン数式：下付きの 2（tCO2eq）（表の下の右の段の段落） |
| `table-1` | 2 | table | 右の段の表（罫線が 3 本、% の列） |
| `table-2` | 3 | table | 全幅の表（指数を含むセル） |
| `table-3` | 4 | table | 全幅の表（縦に結合した行の見出し LLaMA、- のセル） |
| `table-4` | 4 | table | 右の段の表（行のまとまり） |
| `table-8` | 6 | table | 右の段の表（2 段の見出し、上付きの ∗） |
| `table-10` | 7 | table | 左の段の表（区切りの罫線で 2 つのまとまり） |
| `table-15` | 11 | table | 全幅の表（2 行の見出し、下付きの 2） |
| `figure-1` | 3 | raster | 右の段のベクターの図（折れ線のグラフ）とキャプション |
| `figure-2` | 8 | raster | 全幅のベクターの図（2 段 3 列のグラフ） |
| `figure-3` | 17 | raster | 文字と罫線だけの図（左右 2 つの例） |

表示側の探し方は attention と同じ決まりに従う（題名と著者は `data-testid`、見出しは `h2` か `h3`、段落は `p`、参考文献は `li[data-testid="viewer-reference"]`、表と図は `figure#tab-N` と `figure#fig-N`）。
見出しは `h2` か `h3` に限るので、見出しが段落（`p`）になると「表示に見つからない」になる。
別行数式は `div.equation` のほかに `p` も探し、段落に流し込まれても採点する。

## 時間

2026-12-07 に手元の macOS 環境で、`--judge claude --concurrency 16` で流した全体（`run.json` の `timingsMs.total`）は 56.4 秒だった。
表示の撮影が 34.4 秒で、attention（8.4 秒）より長い。
表示に見つからないケース（3 つ）ごとに、Playwright がロケーターを待つためとみているが、内訳は確かめていない。

## 基準の点

以下は、2026-12-07 に commit 454ea29（変換は main の e144b0d と同じで、撮影で上部のバーを隠す 8abff72 を含む）を手元の macOS 環境で計測した基準の点である（RUBRIC.md 版 2、VLM は `--judge claude`（sonnet、同時 16））。
agy は、同じ日に利用枠の上限（Individual quota reached）で失敗したので、claude で採点した。
VLM の点は CLI とモデルで変わるので、agy で流した点とは比べない。

| | 総合点 | 評価 | ケース数 |
|---|---:|:---:|---:|
| 全体 | 60.6 | C | 33 |
| 文字 | 76.9 | B | 17 |
| 数式 | 61.9 | C | 6 |
| 表 | 44.2 | D | 7 |
| 図 | 59.4 | D | 3 |

90 点に届かなかったケースと、同日の report.html で確認できた崩れを、原因の近いものにまとめると次のとおりである。

- **表の範囲と構造**（`table-1` 0.0、`table-2` 28.5、`table-3` 46.2、`table-4` 49.1、`table-8` 45.0、`table-15` 60.7、`table-10` 79.9）
  - Table 1 は表にならず、行が段落として本文に流れる（`figure#tab-1` がない）。
  - Table 2 は、キャプションだけが表になり、本体の 5 行が段落になる。
  - Table 3、4、8 は、行の見出しを縦に結合したまとまり（LLaMA、PaLM）より上の行（列の見出しと GPT-3 などの行）が段落になり、表には下の部分だけが残る。
  - Table 8 は、残った行でも列がつながる（「7B 10.5」が 1 つのセル）。
  - Table 15 は、2 行の列の見出しが 3 行に割れ、下付きの 2（tCO2eq）が通常の大きさになる。
  - Table 10 は、文字はそろうが、上のまとまりの行が太字になり、行ごとに罫線が入る。
- **段落の頭の太字の見出しのある段落が 1 行目で切れる**（`text-paragraph-run-in` 28.7、`math-inline-swiglu` 32.7）
  - 「English CommonCrawl [67%].」「SwiGLU activation function [PaLM].」のように、太字の見出しと本文の間が大きく空いた 1 行目のあとで段落が終わり、2 行目からが別の段落になる。
- **右の段の図と表をまたぐ読み順**（`figure-1` 0.0、`text-paragraph-column-float` 47.0、`math-inline-adam` 80.4、`math-inline-carbon` 79.4）
  - Figure 1（右の段の折れ線のグラフ）は図にならず、目盛りの数字と凡例（2.2、LLaMA 7B 2.1 など）が段落になり、キャプションの 1 行目が `h4` の見出しに、残りが段落になって左の段の本文と交互に並ぶ。
  - 段の下端で切れた段落が、右の段の表や図の後の続き（「languages, which use …」「steps, and vary …」）とつながらない。
  - 右の段の上端の「where we set the Power Usage Effectiveness (PUE)」が Table 13 の列の見出しと 1 つの段落になる。
- **見出し**（`text-heading-appendix` 0.0、`text-heading-two-line` 79.3）
  - 付録の「B MMLU」が見出しにならず段落になり、目次にも出ない（同じ付録の A、C、D は見出しになる）。
  - 2 行に折り返した「3.6 Massive Multitask Language Understanding」が 2 つの `h3` に割れる。
- **別行数式**（`math-display-wh` 31.6、`math-display-co2` 70.5、`math-inline-completion` 76.8）
  - 段の下端の Wh の式が別行数式にならず、右の段の段落と 1 つの段落になる。
  - tCO2eq の式は段落になり、下付きの 2 が通常の大きさになる。
  - 段落の最後の行の P(completion|context)/P(completion|“Answer:”) が別の段落になり、縦棒が消えて字の間が空く。
- **著者と年の参考文献**（`text-reference-column-break` 78.2、`text-reference-diacritics` 85.3、`text-reference-item` 86.2、`text-reference-italic` 89.0）
  - PDF にない「[Bahl et al., 1983]」の形の札が項目の先頭に付き、ぶら下げの字下げがない。
  - 単著の項目（Elman など）だけは「[20]」の番号の札になる。
- **著者の欄と題名の字の形**（`text-authors` 65.7、`text-title` 88.0、`text-footnote` 85.2）
  - 著者の太字が失われ、所属の「Meta AI」が著者の列にカンマでつながる。
  - 題名は太字のセリフ体ではなく、サンセリフ体で出る。
  - 脚注のメールアドレスが等幅にならない。
- **図の左端の縦書きの軸ラベル**（`figure-2` 81.1）
  - 縦に回した軸ラベル「Accuracy」が図の範囲の外になり、表示されない。
    ルールの点（62.1）は、ベクターの図の SSIM が attention と同じく低めに出ることも効いている。
