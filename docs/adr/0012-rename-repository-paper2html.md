# ADR-0012: リポジトリ名を paper2html にし、reader の URL を https://bishopfunc.github.io/paper2html/reader/ にする

- 状態：承認（ADR-0008 の reader の URL と externally_connectable のパスを置き換える）
- 日付：2026-12-06

## 背景

利用者は 2026-12-06 に、リポジトリ名を `pdf2html_chrome_extension` から `paper2html` に変え、名前から「chrome extension」を外すよう求めた。
reader は GitHub Pages のプロジェクトサイトとして公開していて、その URL のパスはリポジトリ名で決まる（ADR-0008）。
GitHub はリポジトリ名を変えると、リポジトリの URL は新しい名前に転送するが、Pages の古い URL は転送しない（GitHub Docs「Renaming a repository」）。

## 決定

- **リポジトリ名**：`bishopfunc/paper2html` にする。
- **reader の URL**：`https://bishopfunc.github.io/paper2html/reader/` にする。
  vite の base、reader の CSP、viewer が開く URL と受け付けるパス（`READER_BASE_PATH`）を合わせる。
- **manifest**：`externally_connectable.matches` を `https://bishopfunc.github.io/paper2html/reader/*` だけにする。
  reader のパスの下だけに絞る理由は ADR-0008 と同じで、受け付ける範囲は広げない。

## 結果

- 名前を変える前にビルドした拡張は、古い URL の reader を開けなくなる。
  `npm run build` の後に、chrome://extensions で入れ直す。
- 拡張の名前、クレート名、npm のパッケージ名（`pdf2html`）は変えない。
  利用者に見える名前を変えるかは、別に決める。

## 検討した代替案

- **古い名前の空のリポジトリを作り、Pages で新しい URL へ転送する**：拡張はまだ Chrome Web Store に出しておらず、古い URL を使う利用者がいないので採らなかった。
