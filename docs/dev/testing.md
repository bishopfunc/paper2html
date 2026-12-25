# テストの方針と書き方

何を確かめるかは設計書の「テスト方針」の章が決め、どの層でどう書くかはこの文書が決める。
E2E の作法は [e2e.md](e2e.md) に分ける。

## テストの層

| 層 | 確かめること | 道具と場所 | CI |
|---|---|---|---|
| 単体（Rust） | コアの関数の振る舞い（行、ブロック、読み順、HTML と TeX の組み立て） | `cargo test` と proptest（`crates/pdf2html-core/`） | 動く |
| 単体（TypeScript） | 字形の抽出と座標の丸め、メッセージの検査、タブの URL の検査 | Vitest（`extension/test/`） | 動く |
| 結合（TypeScript と WASM） | ビルドしたコアの WASM を TypeScript から呼ぶと、決めておいた受け渡しの型の入力から、期待どおりの HTML と TeX ができること。受け渡しの並べ方と上限の定数が TypeScript と Rust で同じこと。生成した TeX と許可リストのコマンドを、KaTeX が例外を出さずに描けること | Vitest（`extension/test/integration/`）。`npm run check` が `npm run build:wasm` の後に流す。KaTeX は `renderToString` で DOM なしに呼ぶ | 動く |
| 出力の読み直し | 出力の HTML をコアとは別の実装で読んだときに、HTML として正しいこと | 未定 | 道具がなければ飛ばす |
| E2E | 拡張を読み込んだ Chromium で、テスト用 PDF を変換した viewer の表示 | Playwright（`e2e/`） | 動く |
| 速さ | `fixtures/pdf/` の各 PDF で、viewer を開いてから取得を含めて本文と数式を表示し終えるまでが 1 秒以内に終わること。実在の論文は本物の URL から取得して段階ごとに測る（設計書 14 章「速さ」、ADR-0020） | `npm run bench`（`bench/speed/`） | 未定 |
| 見た目 | 実在の論文（arXiv 1706.03762v7）の表示が元の PDF とどれだけ同じに見えるか。ケースごとのルールの点と VLM の点（設計書 14 章「見た目」、ADR-0016） | `npm run bench:quality`（`bench/quality/`） | `--no-vlm` で、報告を artifact に残す（コア、拡張のコード、bench/quality/ と、表示を変えうる依存を変える PR。条件は `quality-bench.yml` の `paths`） |
| 証明 | コアの性質（ADR-0006 の候補） | h5i（`proofs/`） | 未定（ADR-0006 は提案） |
| 手動 | 実在の論文の PDF での変換、本物の Chrome の PDF ビューアのタブからの操作、配布物（zip）として動くこと | 手元の Chrome | 動かさない |

<!-- TODO(template): 次の 2 つを決めて表を直す。出力の読み直しで HTML を検査する道具。速さと証明を CI で流すか -->

結合の層は `npm run check` に含める。
`npm run build:wasm`（wasm-pack 0.15.1、release）は、`target/` のない状態から 14.4 秒、変更のない 2 回目は 0.2 秒だった（Apple M5、macOS、2026-12-04）。
変更のたびに流しても待ち時間が小さく、受け渡しの型の食い違いをその変更のうちに見つけられるため。

表の上の層ほど速く、下の層ほど本物に近い。
確かめたいことは、確かめられる層のうち、いちばん上の層で書く。

## テストの置き場所

| 層 | 置き場所 |
|---|---|
| 単体（Rust） | 対象のモジュールの中の `#[cfg(test)] mod tests`。長くなったら `src/<モジュール>/tests.rs` に分ける。共有の入力の組み立ては `crates/pdf2html-core/src/test_support.rs` |
| 単体（TypeScript） | `extension/test/<対象>.test.ts`。DOM が要るファイルは先頭に `// @vitest-environment jsdom` を書く |
| 結合（TypeScript と WASM） | `extension/test/integration/<対象>.test.ts`。WASM の読み込みは `extension/test/integration/wasm.ts` を使う |
| E2E | `e2e/<画面>.spec.ts`。共通の準備は `e2e/fixtures.ts`、流れの一覧は `e2e/README.md`。手元の実在の論文で流すものは `e2e/real/<対象>.real.ts`（`npm run e2e:real`） |
| 速さ | `bench/speed/<対象>.bench.ts`（`e2e/fixtures.ts` を使う）。bench の引数の検査の単体テストは `bench/speed/options.test.ts`（Vitest） |
| 見た目 | ケースは `bench/quality/benchmarks/<名前>.json`、採点の基準は `bench/docs/RUBRIC.md`。足し方は [bench/docs/quality.md](../../bench/docs/quality.md) |

## 変更の種類ごとに足すテスト

テスト用の PDF は `fixtures/pdf/` のものを使い、足りなければ `fixtures/tex/` に LaTeX のソースを足す（下の「テスト用のデータ」）。

| 変更 | 足すテスト |
|---|---|
| コアの行、ブロック、読み順（`crates/pdf2html-core/`） | 単体（Rust）で、字形の列からできるブロックと読み順。性質のテスト（proptest）は、設計書 14 章「読み順と段落」に挙げたもの |
| コアの HTML と TeX の組み立て（`crates/pdf2html-core/`） | 単体（Rust）の proptest で、設計書 14 章「安全性」に挙げた性質。生成した TeX が KaTeX で描けることは結合（TypeScript と WASM）で確かめる |
| 受け渡しの型からコアの型への詰め替え（`crates/pdf2html-wasm/`） | 単体（Rust）で、詰め替えた結果。受け渡しの型の定義が TypeScript と Rust で食い違っていないかは、結合（TypeScript と WASM）で確かめる（ADR-0002） |
| 字形と画像の抽出（`extension/src/extract/`） | 単体（TypeScript）で、pdf.js の結果を真似た入力から作る受け渡しの型と、整数の座標への丸め |
| アイコンを押したときの処理（`extension/src/background/`） | 単体（TypeScript）で、viewer を開くタブの URL と、開かない URL |
| 画面と操作（`extension/src/viewer/`） | E2E（[e2e.md](e2e.md)） |
| 実行環境の間のメッセージ（`extension/src/shared/`） | 単体（TypeScript）で、受け取る側の許可と上限 |
| 外から来る値の扱い | 細工した入力のテスト（[security.md](security.md)） |
| 変換の時間に関わる変更 | `npm run bench` を流し、結果を機種と日付とともに PR の本文に書く（設計書 2 章「速さの基準」） |
| 表示の見た目に関わる変更（コア、`extension/src/viewer/` の組み立てと CSS） | `npm run bench:quality` を手元で流し、変更の前後で点の下がったケースを報告で見る（下の「見た目のベンチマーク」） |
| バグの修正 | 直す前に失敗し、直した後に通るテスト |

## 見た目のベンチマーク

`npm run bench:quality` は、実在の論文の切り抜きと viewer の表示をケースごとに並べて採点する（設計書 14 章「見た目」、ADR-0016）。
E2E の表示の崩れの検査は、どの PDF にも当てはまる条件（はみ出し、重なり）だけを確かめるので、字の化けや上付きの欠けのような崩れはこのベンチマークで見つける。
採点の式と基準は [bench/docs/RUBRIC.md](../../bench/docs/RUBRIC.md) が正本で、使い方は [bench/docs/quality.md](../../bench/docs/quality.md) に書く。

- **流すとき**：コア（`crates/`）か、viewer の表示（`extension/src/viewer/` の組み立てと CSS、`extension/src/extract/` の図の描き方）を変えたとき。
  変更の前（main）と後で流し、総合の点とカテゴリごとの点を PR の本文に書く。
- **報告の読み方**：`outputs/<日時>_<benchmark>/report.html` を開く。
  ケースごとに左に PDF、右に表示を並べ、違う部分に印を付ける（印の色は RUBRIC.md「違う部分の印」）。
  点の下がったケースは、印の付いた語と、VLM が書いた減点の理由から、何が崩れたかを確かめる。
  「表示に見つからない」のケースは、変換が壊れたか、ケースのロケーターが変換の結果と合わなくなったかのどちらかなので、表示を見てどちらかを決める。
- **VLM の点の揺れ**：VLM の点は、同じ入力でも実行のたびに変わりうる。
  変更の前後で比べるときは、まずルールの点の差を見て、VLM の点の差は数点なら揺れとみなす。
  `run.json` に VLM のモデルと rubric の版が残るので、比べる 2 回のモデルと版が同じかを確かめる。
- **CI**：コア、拡張のコード、ベンチマーク自身と、表示を変えうる依存を変える PR と、手動の実行（`workflow_dispatch`）では、CI（`.github/workflows/quality-bench.yml`）が 2 つのジョブで流す。
  流す条件の正本は、そのワークフローの `paths` と `if` である。
  - `quality-bench`：GitHub のランナー（ubuntu-latest）で、5 本のベンチマーク（attention、llama、dpo、rememsplat、nemotron）を `--no-vlm` で順に流し、報告を artifact の `quality-bench-report` に残す。
  - `quality-bench-vlm`：PR の作者の Mac のセルフホストのランナーで agy の VLM まで流し、報告を artifact の `quality-bench-report-vlm` に残す。
    同じジョブで、見た目のベンチマークの前に変換の速さのベンチマーク（`npm run bench -- --out`）も流し、その表を同じ報告と PR のコメントに載せる。
    時間は同じ機械どうしでないと比べられず、GitHub の共有のランナーは実行ごとに速さがぶれるためである。
    PR には、全体の点とカテゴリごとの点と変換の速さの表と、この artifact へのリンクをコメントする（同じ PR では同じコメントを書き換える）。
    agy の login を GitHub のランナーに持ち出せないためである（ADR-0016）。
    フォークからの PR では動かず、作者の Mac が起きていてランナーが動いている間しか進まない。
    ランナーの用意は [bench/docs/quality.md](../../bench/docs/quality.md)「セルフホストのランナーを用意する」に書く。
  `quality-bench` の点はルールの点だけなので、VLM ありで流した総合の点とは比べない。
  ルールの点も、GitHub のランナーと手元の点は比べない。
  viewer はフォントを同梱せず機械に入っているフォントで組むので、CI（ubuntu-latest）と手元の macOS では本文のフォントが違い、折り返し、語の矩形、画素の差が変わるためである（ADR-0016「結果」）。
  変更の前後は同じ機械で比べる（CI なら同じワークフローの main と PR の実行、手元なら同じ PC での 2 回）。
- **`npm run check` との関係**：`npm run check` はこのベンチマークを流さない。
  uv と login 済みの VLM の CLI（既定は agy）が要り、論文の取得も要るので、変更のたびに流す層には入れない。
  引数の検査と、総合の点、報告、VLM の出力の読み取りの単体テスト（`bench/quality/test/options.test.ts`、`bench/quality/test/report.test.ts`）と、各ベンチマークの文書（BENCHMARK.md など）のケースの表と `benchmarks/*.json` の突き合わせ（`bench/quality/test/benchmark-doc.test.ts`）は `npm run check` の Vitest が流す。
  採点のスクリプトの単体テスト（`bench/quality/rule/test_score.py`）は uv が要るので、`npm run check` に入れず、[bench/docs/quality.md](../../bench/docs/quality.md) の手順で流す。

## 書き方

### ファイルの先頭

何を確かめるかと、根拠の文書を 1〜2 行で書く。

```ts
// 2 段組みのページの読み順（設計書 7 章「段組みと読み順の復元」、ADR-0002）。
```

### テストの名前

テストの名前は、仕様の文書としても読まれる。

- グループ（`describe`）には対象（関数、クラス、操作）を書き、観点は括弧に入れる。
  例：`describe('reading_order', …)`、`describe('escape_html（セキュリティ）', …)`
- テスト（`it`）には、条件と結果を 1 文の日本語で書く。
  - よい例：`it('2 段組みのページでは、左の段のブロックを右の段のブロックより先に並べる', …)`
  - 悪い例：`it('works', …)`、`it('reading_order のテスト', …)`、`it('正しく動く', …)`
- 1 つのテストで確かめる振る舞いは 1 つにする（期待値が多いのはかまわない）。
- モックの振る舞いを変える前提（「PDF の取得が 404 を返す」など）は、名前の条件に書く。
- 既知の制限を確かめるテストは、名前に「既知の制限：」と書く。
- 流れの多いテスト（E2E など）は、ディレクトリの README に「流れ」と「確かめること」の表を置き、流れを足したら 1 行足す。

### 期待値

- 期待値は、実装から計算せずに具体的な値で書く。
  実装と同じ計算で作ると、実装の誤りが期待値にも入るため。
  例：`expect(html).toBe('<p>a &lt; b</p>')`
- 呼び出しの順や回数に意味があるときは、理由を直前のコメントに書き、根拠の ADR を添える。
- 利用者に出す文言は文字列で確かめ、拒否とエラーは種類か文言で確かめる。
  「何かが投げられた」だけを確かめない。

### モック

- 通信（PDF の取得）のモックは、応答を順に積み、足りなくなったら失敗する形を優先する。
  呼ばれる順が決まらないときだけ、URL で応答を振り分ける。
- 時刻と待ち時間は差し替える（偽物の時計、`sleep` の注入）。
  実時間で待つと遅くなり、CI の負荷で結果が変わるため。
- 一時ファイルは OS の一時フォルダの下に作り、後始末で消す。
- 実行環境の API（`chrome.*`、Web Worker）のモックは 1 か所にまとめる。

## テスト用のデータ

- テスト用の PDF：`fixtures/tex/` の LaTeX のソースから `npm run fixtures` で `fixtures/pdf/` に生成し、ソースと PDF の両方をコミットする。
  数式は、CM のフォントで組むものと、本文の Times の斜体で変数を組むもの（`mathptmx`）の両方を用意する。
  Phase 0 の実測（2026-12-04）で、組み方によって数式のフォントと ToUnicode が違うと分かったため（設計書 15 章 U3）。
- コアの単体テストの入力：fixtures の PDF から抽出 Worker と同じ処理で作った受け渡しの型を、`fixtures/extracted/` に JSON で置く。
  作り方と、作り直す時機は [fixtures/README.md](../../fixtures/README.md) に書く。
- 数式の確認用の PDF から書き出したコアの入力：`fixtures/tex/<名前>.input.txt`。
  コアの単体テスト（Rust）は pdf.js を動かせないので、`node fixtures/tex/math-dump.ts` で書き出してコミットする（設計書 14 章「数式」）。
  `npm run fixtures` で PDF を作り直したら、このスクリプトも流し、`PDF2HTML_UPDATE_MATH_FIXTURES=1 cargo test -p pdf2html-core fixture` で組み立てた TeX と一致率を書き直す。
- 第三者の論文の PDF：著作物なのでコミットしない。
  手で確かめるときだけ手元に置く（下の「実在の論文で確かめる」）。
  例外として、ベンチマークに使う論文は sha256 で固定し、リポジトリの外の `~/.cache/paper2html/papers/` に置く（`bench/shared/pinned-pdf.ts`）。
  arXiv の 1706.03762v7 は URL から自動で取得する（上の「見た目のベンチマーク」、ADR-0016）。
  変換の速さに使う StrokeStyles は、Goldsmiths の公開の著者版を URL から取得する（[bench/docs/speed.md](../../bench/docs/speed.md)「論文ごとの総合」、ADR-0019）。
  どちらの PDF も公開元が再配布を認めていないので、コミットしない。
- 細工したデータ：コミットせず、テストの中で作る。
- 個人情報、社外秘の文言、実在のメールアドレスを入れない（メールアドレスは `example.com` を使う）。

## 実在の論文で確かめる

テスト用の PDF は手元の LaTeX で作るので、実在の論文の PDF とは、使うフォントや、PDF を作ったソフトウェア（TeX の処理系、Word など）が違いうる。
そのため、変換か表示を変えたときは実在の論文の PDF でも確かめる。
PDF を自分のブラウザで保存し、`npm run e2e:real -- <PDF のパス>` で表示の崩れを確かめる（[e2e.md](e2e.md)「実在の論文で表示の崩れを確かめる」）。
例えば、https://dl.acm.org/doi/pdf/10.1145/3505246 を `~/Downloads/3505246.pdf` に保存し、`npm run e2e:real -- ~/Downloads/3505246.pdf` を流す。
dl.acm.org は自動の要求にボットの確認を返すので、PDF は手で保存する（2026-12-04）。
読み順と数式の TeX が正しいかは、検査では分からないので目で確かめる。
論文の URL、確かめた日付、結果は、PR の本文の「手動でしか確かめられないこと」に書く。
