# pdf2html

PDF だけで公開されている論文を、arXiv の HTML 版のような HTML に変換して読む Chrome 拡張。
段組みを 1 段の本文に並べ直し、数式は KaTeX で描いて TeX の文字列をコピーできるようにする。

状態：設計中（実装はまだ main に入っておらず、Chrome Web Store にも出していない）。
機能ごとの状態は [docs/features.md](docs/features.md) にある。

## ビルドと読み込み

前提として、rustup、Node 22.18 以上、npm が要る。
Rust の版は `rust-toolchain.toml` で固定しており、rustup が読む。
Homebrew の `rustc` が rustup の代理（`~/.cargo/bin`）より先に PATH で見つかるとビルドが止まるので、シェルの設定で PATH の先頭に `$HOME/.cargo/bin` を置く。

```sh
npm run setup    # 依存を入れる（wasm-pack はリポジトリの .tools/ に入る）
npm run build    # dist/ に拡張を作る
```

1. Chrome で chrome://extensions を開き、「デベロッパー モード」をオンにする。
2. 「パッケージ化されていない拡張機能を読み込む」で `dist/` を選ぶ。

## 使い方

1. 論文の PDF をタブで開く。
2. ツールバーの pdf2html のアイコンを押す。
   変換した HTML が新しいタブで開く。
3. 変換を終えると、GitHub Pages の表示用のページが変換した HTML のタブのすぐ右に自動で開き、変換した論文を通常の Web ページとして読める。
   ほかの拡張（翻訳の拡張など）はこのページで使える（[ADR-0008](docs/adr/0008-reader-page-on-github-pages.md)、[ADR-0009](docs/adr/0009-open-reader-automatically.md)）。
   表示用のページが論文を表示し終えると、変換した HTML のタブは自動で閉じる（[ADR-0010](docs/adr/0010-close-viewer-after-reader-shows.md)）。
   表示用のページを再読み込みすると論文は消えるので、元の PDF のタブでアイコンを押して変換し直す。
   表示用のページが論文を表示できずに変換した HTML のタブが残ったときは、そのタブの上部の「Web ページとして開く」を押して開き直す。

## プライバシー

変換はブラウザの中だけで行い、PDF とその内容をどこにも送らない（[ADR-0001](docs/adr/0001-convert-in-browser-only.md)）。
変換するたびに、GitHub Pages から表示用のページのファイルを自動で読み込むので、GitHub にはその要求（IP アドレスなど）が届く（[ADR-0009](docs/adr/0009-open-reader-automatically.md)）。
論文の中身はブラウザの中でそのタブに渡し、GitHub にも送らない。
渡した中身は、表示用のページのタブを閉じるか再読み込みするまで、そのタブのメモリーにだけ残る。

## 開発

作業の決まりとディレクトリの一覧は [AGENTS.md](AGENTS.md) にある。
