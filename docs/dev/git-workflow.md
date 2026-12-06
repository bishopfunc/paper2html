# issue から merge まで

1 つの変更を、issue、ブランチ、PR、merge の順に `gh` で進める。
前提として、`gh auth status` で GitHub に login 済みであること。

## 流れ

```sh
# 1. issue を作る。本文はテンプレートを写して埋めたファイルで渡す
gh issue create --title 'feat: CSV に書き出す' --label feat --body-file issue.md

# 2. issue に紐づくブランチを origin/main から作る
gh issue develop 12 --base main --name feat/12-csv-export --checkout

# 3. 実装、テスト、コミットし、npm run check を通してから PR を作る
gh pr create --base main --title 'feat: CSV に書き出す' --body-file pr.md

# 4. レビューするモデルを利用者に聞いてレビューさせ、結果を PR のコメントに残す（下の「レビュー」）
#    標準出力には最後のレビューだけが出る。失敗したら空のコメントを投稿しないよう && でつなぐ
#    Codex：--base とプロンプトは併用できないので、差分の範囲はプロンプトに書く（実測、codex-cli 0.162.1、2026-11-13）
codex review 'git diff main...HEAD の差分を、docs/dev/git-workflow.md の「レビューの基準」でレビューする' > review.md \
  && gh pr comment --body-file review.md
#    Opus：--model opus は最新の Opus を選ぶ。-p では git diff を許可しないと差分を読めない（実測、Claude Code 2.1.162、2026-11-14）
claude -p 'git diff main...HEAD の差分を、docs/dev/git-workflow.md の「レビューの基準」でレビューする' \
  --model opus --allowedTools 'Bash(git diff:*)' Read Grep Glob > review.md \
  && gh pr comment --body-file review.md

# 5. 指摘を処理したら CI を待ち、待つ前と同じコミットのままなら merge する
sha=$(gh pr view --json headRefOid --jq .headRefOid)
gh pr checks --watch --fail-fast && gh pr merge --merge --delete-branch --match-head-commit "$sha"
```

- issue の本文は、テンプレート（下の表）を写して埋める。
  テンプレートのまま渡すと、空の見出しだけの issue になるため。
- ブランチ名は `<種類>/<issue の番号>-<英小文字のスラッグ>` にする。
  `gh issue develop` で作ると、GitHub の issue の画面にブランチと PR が紐づく。
- PR の本文は `.github/pull_request_template.md` を写し、`#ISSUE` を issue の番号に置き換える。
  `Closes #番号` があると、merge したときに issue が閉じる。
- ラベル（種類と同じ語）がなければ、最初に `gh label create feat` で作る。

## 種類

`feat`、`fix`、`perf`、`refactor`、`test`、`docs`、`ci`、`chore`。
件名の種類、ブランチの接頭辞、ラベルに同じ語を使う。

セキュリティの修正は、公開の issue にしない（GitHub の Security Advisories で非公開に扱う）。
ブランチは `git switch -c fix/<スラッグ> origin/main` で作り、PR の件名を `fix(security): ` で始める。

## 件名と本文

issue、PR、コミットの件名は、どれも `種類: 何を、どうする` を日本語で書く。
PR の件名は CI（`.github/workflows/pr.yml`）がこの形かを確かめる。

- 件名だけで、何をどう変えたかが分かるようにする。
  「レビューの指摘を修正」「バグを直す」と書くと、後から `git log` で探せないため。
  例：`fix: 保存するとき、ほかのプロセスが書いたデータを上書きで消さない`
- セキュリティの修正だけ `fix(security):` にし、ほかの種類には括弧の範囲を付けない。
  `git log --grep 'fix(security)'` で一覧にするため。
- コミットの本文には、直す前に起きていた症状（利用者か開発者に見えたこと）と、どう変えたかを書く。
  「不具合があった」で済ませない。
- 1 コミットに 1 つの変更を入れる。
  テスト、実装、設計書、機能一覧、利用者向けの文書が同じ変更なら、一緒にコミットする。

## レビュー

PR を作ったら、merge の前に、レビューするモデルを利用者に聞いてからレビューさせる。
選択肢は Codex（`codex review`）、最新の Opus（`claude -p --model opus`）などで、聞くときは実装したモデルも伝える。
使えるモデルと費用は利用者の契約で決まり、エージェントには分からないため。
同じセッションで一度聞いたら、利用者が変えるまで同じモデルを使う。

どのモデルを選んでも、実装したセッションとは別に、新しく起動したセッションで読ませる。
書いたときと同じ前提で読むと、同じところを見落とすため。

### レビューの基準

レビューするモデルには、次の表の観点で差分を確かめさせる。

| 観点 | 確かめること |
|---|---|
| 正しさ | issue の完了の条件を満たすか。境界の値と失敗の場合にも、意図どおりに動くか |
| 仕様 | コードが設計書と ADR の仕様に合うか。仕様を変えたなら、設計書か ADR を同じ PR で直したか |
| テスト | 変えた振る舞いに、確かめられるいちばん速い層のテストがあるか。直したバグに、再現するテストがあるか。期待値を実装に合わせて直していないか。skip で失敗を隠していないか（[testing.md](testing.md)） |
| 外から来る値 | 検査せずに、パス、URL、外部のコマンド、削除に使っていないか（[security.md](security.md)） |
| データ | 自分が変えた箇所だけを書き戻しているか。上書き、削除、再試行の前に、今の状態を確かめ直しているか |
| 秘密と権限 | 秘密情報が、コミット、ログ、エラーの文言、テストの期待値に入っていないか。拡張の権限を広げる変更と、セキュリティの設定を緩める変更を、[AGENTS.md](../../AGENTS.md)「やってはいけないこと」の決まりに反して行っていないか |
| 文書 | 機能一覧、用語集、利用者向けの文書を直し忘れていないか。同じことを 2 か所に書いていないか |

正しさにも決まり（AGENTS.md と docs/dev/）にも関わらない好み（書き方の好み、別の実装の提案）は、直さなくてよい指摘として分けさせる。
好みと誤りが同じ重さで並ぶと、直すべき指摘が埋もれるため。

### 指摘の扱い

- 指摘ごとに、直すか、直さない理由を PR のコメントに書く。
  黙って残すと、後で読む人が、検討して残したのか見落としたのかを区別できないため。
- 直したら、同じモデルにもう一度レビューさせる。
  直した差分に、新しい誤りが入りうるため。
- 指摘が仕様の誤りか決まりの不足を示していれば、コードと一緒に設計書、ADR、docs/dev/ を直す。
- 仕様の解釈が分かれて直すかを決められない指摘は、merge の前に利用者に確かめる。

## merge

- マージコミットで取り込む（`gh pr merge --merge`）。
  squash と rebase は使わない。
  ブランチの単位で、どのコミットが 1 つの変更かを履歴に残すため。
- エージェントは、CI が通り、レビューの指摘をすべて処理していれば、利用者に確かめずに merge してよい。
  ただし draft の PR は merge しない。
- merge には、CI を待つ前に控えた head のコミットを `--match-head-commit` で渡す。
  待つ間に誰かが push していれば merge が失敗し、CI を確かめていないコミットを取り込まずに済むため。
- 件名が `feat:` の PR が `docs/features.md` を変えていなければ、CI が落ちる。
- GitHub の設定で main を保護し、CI（`pr`）を必須にしておくと、画面からの merge も同じ条件になる。

## リリース

`v<版>` のタグ（例 `v0.1.0`）を push すると、`.github/workflows/release.yml` が拡張をビルドし、`npm run package` の zip（`pdf2html-<版>.zip`）を GitHub Release に添付する。
Chrome Web Store には、この zip を手で上げる。
ワークフローの決まりの正本は[設計書](../design_doc/20261204_092505_design_doc.md) 12 章「拡張のリリース」に置く。

```sh
# 1. 版を上げる PR を作る。package.json と package-lock.json は npm version で、manifest.json は手で直す
npm version 0.2.0 --no-git-tag-version
#    extension/public/manifest.json の "version" を "0.2.0" にする。npm run check が 3 つのファイルの食い違いを見つける

# 2. PR を merge し、main の CI が通ったら、main の今のコミットにタグを付ける
git fetch origin
version=$(node -p 'require("./extension/public/manifest.json").version')
git ls-remote --tags origin "v$version"   # 何も出なければ、その版のタグはまだない
gh release view "v$version"               # release not found なら、その版の Release はまだない
git tag -a "v$version" -m "v$version" origin/main
git push origin "v$version"

# 3. ワークフローが通り、Release に zip が付いたことを確かめる
gh run list --workflow release.yml --limit 1
gh release view "v$version" --json assets --jq '.assets[].name'
```

- タグは `v<major>.<minor>.<patch>` の形にする。
  タグの版が、manifest.json、package.json、package-lock.json の `version` と食い違えば、ワークフローは Release を作らずに失敗する。
- main の歴史にないコミットにタグを付けると、ワークフローは失敗する。
- 同じ版のタグと Release は作り直さない。
  Chrome Web Store は、一度上げた版より大きい版しか受け付けないため。
  ワークフローが失敗したら、原因を直して次の版を出す。

## テンプレート

GitHub の画面から作るときも、`gh` で作るときも、同じファイルを使う。

| ファイル | 使う種類 |
|---|---|
| `.github/ISSUE_TEMPLATE/feature.md` | `feat` |
| `.github/ISSUE_TEMPLATE/bug.md` | `fix` |
| `.github/ISSUE_TEMPLATE/task.md` | ほかの種類 |
| `.github/pull_request_template.md` | すべての PR |
