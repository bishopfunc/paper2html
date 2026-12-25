# bench/quality

実在の論文の PDF の切り抜きと、拡張の viewer の表示のスクリーンショットを、ケースごとに並べて採点する（見た目のベンチマーク）。
何を確かめるかは設計書 14 章「見た目」が、なぜこの作りにしたかは [ADR-0016](../../docs/adr/0016-quality-benchmark.md) が、採点の式と基準は [RUBRIC.md](RUBRIC.md) が決める。

## 流し方

```sh
npm run bench:quality                                   # attention の全ケースを、ルールの点と VLM の点で採点する
npm run bench:quality -- --benchmark llama              # LLaMA の論文のベンチマークを流す（dpo も同じ）
npm run bench:quality -- --no-vlm                       # ルールの点だけ（CI の quality-bench と同じ。VLM の CLI を呼ばない）
npm run bench:quality -- --cases math-display-pe,table-2 # ケースを絞る（カンマ区切りの ID）
npm run bench:quality -- --judge claude                 # VLM に agy ではなく claude -p を使う
npm run bench:quality -- --judge claude --model opus --concurrency 4  # claude -p のモデルと、同時に呼ぶ数を変える
```

`npm run bench:quality` は、`npm run build` で `dist/` に拡張を作ってから `node bench/quality/run.ts` を起こす。
各段のコードは段ごとのディレクトリ（`capture/`、`rule/`、`vlm/`、`report/`）に分けてある（下の「ファイル」）。

| 引数 | 既定 | 意味 |
|---|---|---|
| `--benchmark <名前>` | `attention` | 使うベンチマーク（`benchmarks/<名前>.json`）。今は `attention`、`llama`、`dpo`、`rememsplat`、`nemotron` の 5 つ（一覧は [BENCHMARK.md](BENCHMARK.md)「ベンチマークの一覧」） |
| `--no-vlm` | （VLM で採点する） | VLM で採点せず、ルールの点だけを総合の点にする |
| `--judge <CLI>` | `agy` | VLM の採点に使う CLI。`agy`（Antigravity CLI の `agy -p`）か `claude`（Claude Code の `claude -p`） |
| `--model <名前>` | agy なら `gemini-4-hydrogen-low`、claude なら `sonnet` | CLI の `--model` に渡すモデル（英小文字、数字、`.`、`-` だけ） |
| `--concurrency <数>` | agy なら `64`、claude なら `16` | VLM を同時に呼ぶ数（1〜64）。agy の既定は全ケース（53）を同時に呼ぶ |
| `--cases <ID,...>` | （全部） | 流すケースの ID。ベンチマークにない ID を渡すと止まる |
| `--speed <speed.json>` | （載せない） | 変換の速さのベンチマーク（`npm run bench -- --out`）の `speed.json` を渡すと、その表を同じ報告（`report.html`、`summary.md`）に載せる |
| `--out <ディレクトリ>` | リポジトリの `outputs/` | 報告のディレクトリを作る親のディレクトリ。相対パスは今のディレクトリから解決する |

### 前提

- [uv](https://docs.astral.sh/uv/) を入れておく。
  採点のスクリプト（`score.py`）は PEP 723 のインラインの宣言で Python（3.13）と依存（PyMuPDF、OpenCV など）の版を固定しており、`uv run` が初回に取得して入れる。
  uv 0.6.2（macOS）で動くことを確かめた（2026-12-06）。
  CI は uv 0.13.13 を使う。
- VLM で採点するときは、`--judge` で選ぶ CLI を入れて login しておく。
  既定の agy なら Antigravity CLI（`agy`）、`--judge claude` なら Claude Code の CLI（`claude`）である。
  API キーは使わない。
  CLI は `~/.local/bin/<agy か claude>`、なければ PATH から探す。
  別の場所のものを使うときは、環境変数 `AGY_BIN` か `CLAUDE_BIN` に絶対パスで渡す。
  `--no-vlm` なら要らない。
- agy の 1 回の呼び出しは約 420 MB のメモリーを使う（2026-12-06 に手元の Mac で実測）。
  既定の同時 64 では 53 ケースを一度に呼ぶので約 22 GB になる。
  メモリーの少ない機械では `--concurrency` を下げる。
- Playwright の Chromium を入れておく（`npm run setup`）。
- 初回は、ベンチマークの JSON の URL から論文の PDF を `~/.cache/paper2html/papers/<fileName>` に取得する（環境変数 `PDF2HTML_PAPERS_DIR` で場所を変えられる）。
  2 回目からは取得せず、どちらの場合も sha256 が JSON の値と合わなければ止まる。
  PDF は第三者の著作物なので、リポジトリの外に置き、コミットしない。
  変換の速さのベンチマークの `--papers` も、同じ場所を使う（[speed.md](speed.md)）。

### 時間

時間の目標は設計書 14 章「見た目」に書く。
PDF の切り抜き（`score.py prepare`）と viewer の撮影（`capture.spec.ts`）を並列に流し、VLM はケースごとに `--concurrency` の数まで並列に呼ぶ。
段ごとの時間は `run.json` の `timingsMs` に出る。

## 報告の読み方

`outputs/<YYYYMMDD_HHMMSS>_<benchmark>/report.html` をブラウザで開く。
画像は同じディレクトリの `cases/` を相対パスで指すので、ディレクトリごと動かせば別の場所でも開ける。

- 先頭に、ベンチマーク全体の点と、カテゴリ（文字、数式、表、図）ごとの点を出す。
  全体の点の求め方は RUBRIC.md「総合の点と評価」に書く。
- ケースごとに、左に PDF、右に表示を並べ、違う部分に印を付けた画像と付けない画像を切り替えられる。
  印の色は RUBRIC.md「違う部分の印」に書く。
- 「表示に見つからない」のケースは、変換が壊れたか、ロケーターが変換の結果と合わなくなったかのどちらかで、点は 0 になる。
- VLM の点は同じ入力でも実行のたびに変わりうるので、変更の前後で比べるときは、まずルールの点の差を見る（[docs/dev/testing.md](../../docs/dev/testing.md)「見た目のベンチマーク」）。

CI（`.github/workflows/quality-bench.yml`）は 2 つのジョブで流す（流す条件と、CI と手元の点を比べない理由は [docs/dev/testing.md](../../docs/dev/testing.md)「見た目のベンチマーク」）。

- `quality-bench`：GitHub のランナーで、5 本のベンチマーク（attention、llama、dpo、rememsplat、nemotron）を `--no-vlm` で順に流し、`outputs/` を artifact の `quality-bench-report` に残す。
- `quality-bench-vlm`：PR の作者（手動の実行では実行した人）の Mac のセルフホストのランナー（下の「セルフホストのランナーを用意する」）で agy の VLM まで流し、artifact の `quality-bench-report-vlm` に残す。
  手動の実行と、このリポジトリのブランチからの PR だけで動き、作者の Mac が起きていてランナーが動いている間しか進まない。
  作者がランナーを登録していなければ、ジョブは待ち続け、GitHub が 24 時間で取り消す。
  手順は、変換の速さのベンチマークの論文ごとの総合（`npm run bench -- --papers --out outputs/speed/papers`）と個別ケース（`npm run bench -- --out outputs/speed/cases`）、見た目のベンチマーク（attention に 2 つの `speed.json` を `--speed` で渡し、続けて llama、dpo、rememsplat、nemotron）の順に流す。
  PR のコメントには論文ごとの総合の表と、個別ケースの件数の 1 行を載せ、個別ケースの表は `report.html` に載せる。
  速さは、ケースの数だけ agy を同時に起こす前の、機械の空いているうちに測る。
  速さが目標を超えてジョブが失敗しても、見た目のベンチマークと報告とコメントは流す。
  PR では、`github-actions` が全体の点とカテゴリごとの点と変換の速さの表（`summary.md`）と、`quality-bench-report-vlm` へのリンクを PR にコメントする。
  コメントは印（`<!-- quality-bench-vlm -->`）で探し、同じ PR では新しく足さずに書き換える。
  そのため、このジョブだけ PR に書く権限（`pull-requests: write`）を持つ。

PR の Checks の画面からその artifact を落とし、展開して `report.html` を開く。

### 出力のディレクトリ

```
outputs/<YYYYMMDD_HHMMSS>_<benchmark>/
  run.json                         run.ts：ベンチマーク、git の SHA と未コミットの変更の有無、PDF の sha256、VLM の CLI とモデル（`agy：gemini-4-hydrogen-low` の形）、rubric の版、段ごとの時間、Node と Chromium の版
  results.csv                      report.ts：ケースごとの点と指標
  report.html                      report.ts：PDF と表示を並べた報告
  summary.md                       report.ts：全体の点とカテゴリごとの点の表（CI のジョブの要約に出す）
  cases/<id>/pdf.png               score.py prepare：PDF の切り抜き（120 dpi）
  cases/<id>/pdf-visual.png        score.py prepare：図の部分だけの切り抜き（visualClip があるときだけ）
  cases/<id>/pdf.json              score.py prepare：文字、語の矩形、字の大きさ（pt）、キャプション
  cases/<id>/render.png            capture.spec.ts：表示の要素のスクリーンショット（見つからなければ作らない）
  cases/<id>/render-visual.png     capture.spec.ts：図の部分だけ（visualSelector があるときだけ）
  cases/<id>/render.json           capture.spec.ts：見える文字、語の矩形、字の大きさ（px）、数式の MathML の文字、表のセル
  cases/<id>/pdf-annotated.png     score.py score：印を付けた PDF の切り抜き
  cases/<id>/render-annotated.png  score.py score：印を付けた表示（render.png があるときだけ）
  cases/<id>/pair.png              score.py score：左に PDF、右に表示を並べた画像（VLM に渡す）
  cases/<id>/metrics.json          score.py score：指標、ルールの点、違う部分の矩形、注記
  cases/<id>/vlm.json              judge.ts：観点ごとの点、VLM の点、減点の理由、モデル
```

JSON の座標は、どれもその PNG の左上からの px で、各 JSON の型は [shared/case-types.ts](../quality/shared/case-types.ts) に書く。
`results.csv` の列は `id,category,subcategory,mode,found,rule_score,vlm_score,final_score,grade,vlm_status`、指標の列、`vlm_content,vlm_structure,vlm_typography,vlm_fidelity,vlm_comment` の順。

## ファイル

| ファイル | 役割 |
|---|---|
| [quality/run.ts](../quality/run.ts) | `npm run bench:quality` の入口。引数を確かめ、PDF を取得して sha256 を確かめ、出力先を作り、各段を起こして時間を `run.json` に書く |
| [quality/benchmarks/](../quality/benchmarks/) | ベンチマークごとの論文の URL と sha256、viewport、ケースの一覧 |
| [quality/shared/](../quality/shared/) | 段の間で共有するもの。`case-types.ts`（`benchmarks/*.json` とケースごとの JSON の型と検査）と `options.ts`（引数と、入口から撮影へ渡す環境変数の検査） |
| [quality/capture/](../quality/capture/) | 1. 表示の撮影。`capture.spec.ts` が Playwright で拡張を読み込んだ Chromium の viewer を開き、ケースごとに `render.png` と `render.json` を書く。設定は `playwright.config.ts` |
| [quality/rule/](../quality/rule/) | 2. PDF の切り抜きとルールの採点（Python）。`score.py` の `prepare` が切り抜き、`score` が指標、印、`pair.png` を作る。PEP 723 で依存を固定し、`uv run` で動かす。単体テストは `test_score.py` |
| [quality/vlm/](../quality/vlm/) | 3. VLM の採点。`judge.ts` が `agy -p`（既定）か `claude -p` で VLM の点を求め、`vlm.json` を書く |
| [quality/report/](../quality/report/) | 4. 報告。`report.ts` が `results.csv`、`report.html`、`summary.md` を書く |
| [quality/test/](../quality/test/) | TypeScript の単体テスト（`npm run check` の Vitest が流す）。`options.test.ts`（引数と環境変数）、`report.test.ts`（総合の点、評価、CSV、`summary.md`、VLM の出力の読み取り）、`benchmark-doc.test.ts`（各ベンチマークの文書のケースの表と JSON の突き合わせ、ケースの検査） |
| [RUBRIC.md](RUBRIC.md) | 採点の式と基準の正本と、その版 |
| [BENCHMARK.md](BENCHMARK.md) | ベンチマークの説明。評価の流れと方法、attention のケースごとに確かめること、基準の点 |
| [BENCHMARK-llama.md](BENCHMARK-llama.md)、[BENCHMARK-dpo.md](BENCHMARK-dpo.md)、[BENCHMARK-rememsplat.md](BENCHMARK-rememsplat.md)、[BENCHMARK-nemotron.md](BENCHMARK-nemotron.md) | llama、dpo、rememsplat、nemotron のベンチマークの論文、ケース、基準の点 |

`score.py` の単体テストは `npm run check` に入っていないので、`score.py` を変えたら手で流す。

```sh
uv run bench/quality/rule/test_score.py
```

## ケースを足す

1. 論文の PDF を開き、ケースにする範囲を決める。
   範囲は PDF の pt で、左上を原点にした `[x0, y0, x1, y1]`（PyMuPDF と同じ）で書く。
   PyMuPDF で `page.get_text("words")` を見るか、`--cases` でそのケースだけ流して `pdf.png` を見ながら詰める。
2. viewer の表示で同じ要素を指すロケーターを決める。
   `selector` は CSS セレクターで、当たった要素のうち `hasText` の文字を含む最初の要素を使う。
   図は、キャプションを除いた図の部分を `visualClip`（PDF の側）と `visualSelector`（表示の側）でも指す。
   次の段か次のページへ続く段落は、続きの部分を `continuation`（`page` と `clip`）に書く（`mode` が `text` のときだけ）。
   同じページの右の段へ続くなら、`page` は元のケースと同じにする。
   本文が表や図の横に回り込む段落のように、1 つの矩形で囲めない段落も、矩形を 2 つに分けて `continuation` に書く。
3. `benchmarks/<名前>.json` の `cases` に 1 行足す。
   `category`（`text`、`math`、`table`、`figure`）と `mode`（`text`、`math`、`table`、`raster`）の選び方は RUBRIC.md「ケースの分け方」に従う。
   インライン数式を含む段落は、行を組み直すので `category` が `math` でも `mode` は `text` にする。
4. そのベンチマークの文書（attention は [BENCHMARK.md](BENCHMARK.md)、ほかは `BENCHMARK-<名前>.md`）の「ケース」の表に行を足し、ケースの数を直す。
   attention は、カテゴリの節の表にも行を足す。
   表が JSON とずれると `benchmark-doc.test.ts` が落ちる。
5. `npm run bench:quality -- --no-vlm --cases <足した ID>` で流し、`report.html` で切り抜きと表示が同じ部分を指しているかを目で確かめる。

## ベンチマークを足す

1. 論文の PDF の URL を決め、取得して sha256 を求める（`shasum -a 256 <PDF>`）。
   誰でも取得できる URL（arXiv など）にする。
   CI でも取得するため。
2. `benchmarks/attention.json` を写して `benchmarks/<名前>.json` を作り、`name`、`title`、`source`、`viewport`、`cases` を書き換える。
   `name` はファイル名と同じにする。
3. `bench/docs/BENCHMARK-<名前>.md` を作り、論文の説明、「ケース」の表、基準の点を書く（[BENCHMARK-llama.md](BENCHMARK-llama.md) が手本）。
   `benchmark-doc.test.ts` の `DOCS` に名前と文書を足す。
   足さないと、`benchmarks/` の JSON と文書の組が合わないので、テストが落ちる。
   [BENCHMARK.md](BENCHMARK.md)「ベンチマークの一覧」にも 1 行足す。
4. `npm run bench:quality -- --benchmark <名前>` で流す。
   CI は既定のベンチマークだけを流すので、CI でも流すなら `.github/workflows/quality-bench.yml` を直す。

採点の式か基準を変えるときは、RUBRIC.md を先に直して版を 1 つ上げる。
版は `run.json` に残るので、版の違う 2 回の点は比べない。

## セルフホストのランナーを用意する

CI の `quality-bench-vlm` のジョブは、ラベル `self-hosted`、`macOS`、`agy` と、PR の作者（手動の実行では実行した人）の GitHub の login 名のラベルを持つランナーにだけ載る。
agy の login を GitHub のランナーに持ち出せないので、各開発者が、agy に login した自分の Mac にランナーを置く（ADR-0016）。
登録には、GitHub の画面に出る一時的なトークンを使う。
トークンは、文書、コミット、ログに書かない。

1. Mac に次を入れておく。
   - Node 22.18 以上
   - rustup（`rust-toolchain.toml` の版を入れる）
   - uv
   - agy（login しておく）
   - Playwright の Chromium（`npm run setup`）
2. リポジトリの Settings → Actions → Runners → New self-hosted runner を開き、macOS を選ぶ。
3. 画面に出る手順でランナーを取得して展開し、ラベルに `agy` と自分の GitHub の login 名を付けて登録する。
   `self-hosted` と `macOS` のラベルは自動で付く。

   ```sh
   ./config.sh --url https://github.com/bishopfunc/paper2html --token <画面に出るトークン> --labels agy,<自分の GitHub の login 名>
   ```

4. ランナーを起こす。
   手で起こすなら `./run.sh` を流す。
   login の間ずっと動かすなら、`./svc.sh install` と `./svc.sh start` で LaunchAgent として入れる。
   `svc.sh install` が作る plist（`~/Library/LaunchAgents/actions.runner.<リポジトリ>.<名前>.plist`）には `SessionCreate` が入っており、このままではサービスが新しいセキュリティのセッションで動いて、キーチェーンにある agy の login を読めない。
   2026-12-06 に、この設定のまま流したジョブでは、53 件すべての agy -p が `authentication failed or timed out` で失敗した。
   そのため、入れたあとに `SessionCreate` を消してから起こす。
   `./svc.sh install` をやり直したときも、同じように消す。

   ```sh
   ./svc.sh stop
   /usr/libexec/PlistBuddy -c "Delete :SessionCreate" ~/Library/LaunchAgents/actions.runner.bishopfunc-paper2html.<ランナーの名前>.plist
   ./svc.sh start
   ```
5. リポジトリの Settings → Actions → General で「Require approval for all external contributors」を選ぶ。
   ワークフローの条件でフォークからの PR を除いているが、外部の人の PR がワークフローを動かす前に、承認を挟むためである。

ジョブは Mac の利用者の権限で動く。
ランナーのサービスは login のシェルの設定を読まないので、ワークフローが `/opt/homebrew/bin`、`~/.local/bin`、`~/.cargo/bin` を PATH に足す。
ツールをほかの場所に入れたときは、ワークフローのその手順を直す。
actions/checkout は `.gitignore` で除いたファイルも消すので、論文の PDF はリポジトリの外の `~/.cache/paper2html/papers/` に置き、実行のたびには取得し直さない。

2026-12-06 に、利用者の MacBook Air（Apple Silicon）に登録したランナーで `quality-bench-vlm` のジョブを流し、agy が 53 件すべてを採点して、artifact の `quality-bench-report-vlm` が残ることを確かめた。
このときの全体は 61.0 秒（VLM の段 34.1 秒）で、手元で流したとき（34.2 秒）より長かった。
このときは PDF をリポジトリの中に置いていて、実行のたびに取得し直していた。
VLM の段が長かったことと、PDF の取得が効いているとみているが、内訳は確かめていない。
