# AGENTS.md

エージェント（Claude Code、Codex など）と開発者が、作業のたびに守る決まり。
観点ごとの詳しい手順は [docs/dev/](docs/dev/) に置き、ここにはその要点とリンクだけを書く。

## このリポジトリ

| 場所 | 中身 |
|---|---|
| `crates/pdf2html-core/` | Rust のコア。字形の列から読み順とブロックを決め、HTML と TeX を組み立てる。変換の流れと、モジュールごとの関数の形と担当は `src/lib.rs` の先頭の doc コメントにある（ADR-0002、ADR-0006（提案）） |
| `crates/pdf2html-wasm/` | コアを wasm-bindgen で包む薄い層（ADR-0002） |
| `extension/src/background/` | service worker。アイコンが押されたら、タブの URL を確かめて viewer を開く（ADR-0003） |
| `extension/src/viewer/` | viewer ページ。PDF を取得し、WASM で変換し、KaTeX で数式を描く（ADR-0002、ADR-0004、ADR-0005） |
| `extension/src/extract/` | 抽出 Worker。pdf.js で字形、線、画像を取り出して受け渡しの型にし、図を描く（ADR-0002、ADR-0005、ADR-0006（提案）） |
| `extension/src/shared/` | viewer と抽出 Worker、viewer と reader の間のメッセージの型と検査と、TypeScript と WASM の受け渡しの型（下の「コード」、ADR-0008）。`shared/dom/` は viewer と reader が共有する DOM のコード |
| `extension/public/` | manifest.json と、拡張のアイコン（PNG と元の SVG）（ADR-0003） |
| `extension/test/` | TypeScript の単体テストと、TypeScript と WASM の結合テスト（Vitest）（[testing.md](docs/dev/testing.md)） |
| `site/` | GitHub Pages で公開する reader。viewer から受け取った論文を、ほかの拡張の動く https のページで表示する。`extension/src/shared/` の型と検査を使い、`.github/workflows/pages.yml` が公開する（設計書 4 章、ADR-0008） |
| `e2e/` | Playwright の E2E。Chromium に `dist/` を読み込み、ローカルの HTTP サーバーから配ったテスト用 PDF で変換を確かめる。reader は `dist-site/` から応答して確かめる（[e2e.md](docs/dev/e2e.md)） |
| `fixtures/` | テスト用 PDF を作る LaTeX のソース（`fixtures/tex/`）と、生成した PDF（`fixtures/pdf/`）。第三者の論文の PDF はコミットしない（[testing.md](docs/dev/testing.md)） |
| `proofs/` | h5i（Lean 4）の証明。今は Phase 0 の試作（h5i の設定、書き直したクレート、写した Lean と証明）だけを置く（ADR-0006（提案）） |
| `store/` | Chrome Web Store 用の説明文、スクリーンショット、プライバシーポリシー（ADR-0003） |
| `bench/` | ベンチマーク。`speed/` は変換時間（設計書 14 章「速さ」）、`quality/` は見た目（設計書 14 章「見た目」、ADR-0016）で、文書は `docs/` にまとめる（[bench/docs/README.md](bench/docs/README.md)） |
| `cases/` | うまくいかないケース。実在の論文で表示の崩れた箇所の記録と、それを捉える見た目のベンチマークのケースの一覧（[cases/README.md](cases/README.md)） |
| `outputs/` | 見た目のベンチマークの報告（`<日時>_<benchmark>/`）。コミットしない。ベンチマークに使う論文の PDF は、リポジトリの外の `~/.cache/paper2html/papers/` に置き、これもコミットしない |
| `docs/media/` | README の録画（GIF）と、arXiv HTML、ar5iv と並べた画像。`scripts/record-demos.ts`（`npm run record`）が作る |
| `scripts/` | 開発のスクリプト（ツールチェーンの確かめ、wasm-pack の導入、fixtures の作り直し、zip の作成、リリースのタグと版の突き合わせ）。Node で TypeScript のまま動かす |
| [docs/features.md](docs/features.md) | 機能一覧。今ある機能と一言の説明 |
| [docs/glossary.md](docs/glossary.md) | 用語集。開発の用語の意味 |
| [docs/design_doc/](docs/design_doc/README.md) | 設計書。仕様の正本 |
| [docs/adr/](docs/adr/README.md) | 決めたことと理由 |
| [docs/dev/](docs/dev/) | 観点ごとの手順とチェックリスト |

上の表のうちコードのディレクトリの行は案内だけで、役割、制約、未確定事項の正本は[設計書](docs/design_doc/20261204_092505_design_doc.md) 4 章「モジュール構成」にある。

## 文書の役割

同じことは 1 つの文書だけに書き、ほかからはリンクする。
2 か所に書くと、片方だけが直されて食い違うため。

| 文書 | 正本として持つもの | 直し方 |
|---|---|---|
| 機能一覧 | 今ある機能の名前と一言の説明 | 機能を足す、変える、消すたびに直す |
| 用語集 | 開発の用語の意味 | 新しい語を使い始めたら 1 行足す |
| 設計書 | 今の仕様 | 書き換えて最新に保ち、改訂履歴に 1 行足す |
| ADR | 決めたこと、理由、採らなかった案 | 書き換えず、変えるときは新しい ADR を書く |
| `docs/dev/` | 観点ごとの手順とチェックリスト | 書き換える |
| コードのコメント | なぜその実装にしたか | コードと一緒に直す |
| テストの名前 | 振る舞いの仕様 | 仕様と一緒に直す |

## コマンド

```sh
npm run setup                # 依存を入れる（rust-toolchain.toml の Rust と wasm32 のターゲット、.tools/ の wasm-pack、npm ci、Playwright の Chromium）
npm run check                # 型検査と単体テストと結合テスト（cargo fmt --check、cargo clippy -D warnings、cargo test、wasm-pack build、tsc --noEmit、vitest run）。変更のたびに通す
npx vitest run <file>        # TypeScript のテストを 1 ファイルだけ流す
cargo test -p pdf2html-core <name>  # Rust のテストを名前で絞って流す
npm run e2e                  # E2E（npm run build と npm run build:site の後に Playwright）
npm run e2e:real -- <PDF のパス>  # 手元の実在の論文の PDF で表示の崩れを確かめる（npm run build と npm run build:site の後に Playwright。CI では流さない）
npm run bench                # fixtures/pdf/ の各 PDF で viewer を開いてから表示までを測り、1 秒を超えたら失敗する（ADR-0020。--papers で実在の論文を本物の URL から段階ごとに、--out で結果の表も書く）
npm run bench:quality         # 実在の論文の切り抜きと viewer の表示をケースごとに採点し、outputs/ に報告を書く（uv と login 済みの agy が要る。--judge claude なら claude を使う。--no-vlm でルールの点だけ）
npm run cases                # cases/cases.json の open のケースを、見た目のベンチマークのそのケースだけで流す（ID を渡せばそのケース。-- の後ろは bench:quality の引数）
npm run fixtures             # fixtures/tex/ から fixtures/pdf/ を作り直す（pdflatex）
npm run icons                # extension/public/icons/icon.svg から拡張のアイコンの PNG（16、32、48、128 px）を作り直す（@resvg/resvg-js）
npm run build                # dist/ に拡張を作る（wasm-pack build、vite build）
npm run build:site           # dist-site/ に GitHub Pages の reader を作る（vite build -c vite.site.config.ts。WASM は使わない）
npm run package              # dist/ を Chrome Web Store に上げる zip にする
npm run record               # README の録画（docs/media/*.gif）を撮り直す（npm run build と npm run build:site の後に Playwright。uv が要る。-- compare で arXiv HTML、ar5iv と並べた画像を作り直す）
```

PATH で Homebrew の `rustc` が rustup の代理（`~/.cargo/bin`）より先に見つかると、`rust-toolchain.toml` が読まれないので、`npm run check` と `npm run build` は始めに止まる（`scripts/check-toolchain.ts`）。
シェルの設定で、PATH の先頭に `$HOME/.cargo/bin` を置く（`export PATH="$HOME/.cargo/bin:$PATH"`）。

## 原則

個別の決まりがない場面は、次の原則で判断する。

- **推測で実装しない。**
  Chrome の拡張の API の動きと PDF の形式は、本物で確かめ、日付つきで書いてから実装する。
  推測で作った偽物に対してテストが通っても、本物とのずれには気付けないため。
- **仕様と決定を、コードより先に書く。**
  書いていない仕様は、コードを読んでも意図した動きかバグかを区別できないため。
- **確かめられる層のうち、いちばん速い層でテストする。**
  速い層なら、変更のたびに全部を流せるため。
- **期待値を実装に合わせない。**
  仕様が変わったなら、設計書か ADR に理由を書いてから期待値を直す。
- **外から来る値を信用しない。**
  ファイル、設定、API の応答、別のプロセスからのメッセージ、CLI の引数は、検査してからパス、URL、外部のコマンド、削除に使う。
- **自分が変えた箇所だけを書き戻す。**
  読み込んだデータを丸ごと書き戻すと、ほかの書き手（別のウィンドウ、CLI、外部のツール）の変更を消すため。
  表示のために切り詰めたデータは保存に使わない。
- **データを失いうる操作の前に、今の状態を確かめ直す。**
  上書き、削除、結果の変わる要求の再試行、merge は、判断に使った状態が古くなっていないかを確かめてから行う。

## 作業の流れ

1. issue を作り、ブランチを切る（[git-workflow.md](docs/dev/git-workflow.md)）。
   実在の論文の表示の崩れを直すなら、`cases/` にケースを足し、直す前の点を取る（[cases/README.md](cases/README.md)）。
2. 触る機能の設計書の章と、関係する ADR を読む。
3. 仕様を変えるなら設計書を、方針を変えるなら ADR を、コードより先に直す。
4. テストを先に、または一緒に書く（[testing.md](docs/dev/testing.md)）。
   直したバグには、そのバグを再現するテストを付ける。
5. 実装し、`npm run check` を通す。
   画面を変えたら `npm run e2e` も通し、[ui.md](docs/dev/ui.md) のチェックリストを確かめる。
   変換時間に関わる変更なら `npm run bench` を流し、結果を機種と日付とともに PR の本文に書く（[testing.md](docs/dev/testing.md)）。
   コアか viewer の表示を変えたら `npm run bench:quality` を手元で流し、点の変化を PR の本文に書く。
   CI は GitHub のランナーでルールの点だけを、PR の作者の Mac のセルフホストのランナーで変換の速さと agy の VLM の点までを流し、報告の HTML を artifact に残して PR にコメントする（[testing.md](docs/dev/testing.md)「見た目のベンチマーク」）。
6. 機能を足す、変える、消したら [docs/features.md](docs/features.md) を直す。
   利用者に見えるものが変われば、利用者向けの文書と README も直す。
7. 配布物に入るものを変えたら、ビルドして手元に入れ直す。
   `npm run build` の後、chrome://extensions で pdf2html の「再読み込み」を押し、開いている viewer のタブを再読み込みする。
8. コミットし、PR を作り、利用者に聞いたモデルにレビューさせる（[git-workflow.md](docs/dev/git-workflow.md)「レビュー」）。
   指摘を処理し、CI が通ったら merge する。

完了を報告するときは、通らないテストとその理由、利用者に頼む操作、E2E では確かめられないこと（[e2e.md](docs/dev/e2e.md)「E2E で確かめられないこと」）を手で確かめる手順を書く。

## 観点ごとの文書

| 観点 | 文書 | 読むとき |
|---|---|---|
| テストの層と書き方 | [testing.md](docs/dev/testing.md) | すべての変更 |
| 画面の見た目と文言 | [ui.md](docs/dev/ui.md) | 画面を作る、変える |
| E2E | [e2e.md](docs/dev/e2e.md) | 画面と操作 |
| issue、PR、コミット、レビュー、merge | [git-workflow.md](docs/dev/git-workflow.md) | すべての変更 |
| セキュリティ | [security.md](docs/dev/security.md) | 外から来る値を扱うすべて |
| 文書の書き方 | [writing.md](docs/dev/writing.md) | 設計書、ADR、`docs/`、テストの名前、コメント |

## やってはいけないこと

- 秘密情報（認証情報、トークン、個人のメールアドレス）を、コミット、ログ、エラーの文言、テストの期待値に書かない。
- 拡張の権限（manifest.json の `permissions`、`host_permissions`、`optional_host_permissions`）を広げる変更と、セキュリティの設定（`web_accessible_resources`、`content_security_policy`）を緩める変更を、ADR を書かずに行わない（ADR-0003）。
  権限が広いほど、Chrome Web Store の審査で理由を問われ、利用者にも広い範囲の許可を求めるため。
  `web_accessible_resources` に viewer を入れると、Web のページから任意の `src` で viewer を開けるようになる（設計書 6 章）。
  ただし、ADR-0003 の「U2 が成り立たないときの権限」で決めた `optional_host_permissions`（http と https のオリジン）への切り替えだけは例外で、新しい ADR を書かずに設計書の権限の節を直してよい。
- skip で失敗を隠さない。
  飛ばしてよいのは、OS や外部のコマンドの有無を条件にした skip だけ。

## コード

- 型検査は、その言語でいちばん厳しい設定で通す。
  `any` など型の検査を外す書き方は、テストの補助だけにする。
- コメントと利用者に出す文言は日本語、識別子は英語で書く。
- ファイルの先頭に、役割を 1〜2 行で書き、根拠の ADR か設計書の章を添える。
- コメントには、理由が自明でない処理について、なぜそうするかを書く。
- 実行環境が分かれるとき（サーバーとブラウザなど）は、片方からもう片方を import せず、共有用のディレクトリを通す。
- 実行環境の間のメッセージを足したら、メッセージの型と、受け取る側の許可リストと上限を直す。
- 移行の処理には、いつ消してよいかを書く。

## コミットと文書

- コミットの件名は `種類: 何を、どうする` を日本語で書き、1 コミットに 1 つの変更を入れる（[git-workflow.md](docs/dev/git-workflow.md)）。
- 文書は常体で、1 文ごとに改行し、実測した事実には日付を付ける（[writing.md](docs/dev/writing.md)）。
  japanese-tech-writing スキルを読み込めるなら、書く前に読み込む。
- 完了の報告、PR の本文、コメントには、差分やコードを読めば分かることを書き直さない。
  変えた理由と、読み手が確かめることだけを書く。
  説明が長いと、読み手は本当に要る注意を読み飛ばすため。
