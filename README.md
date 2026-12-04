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

## プライバシー

変換はブラウザの中だけで行い、PDF とその内容をどこにも送らない（[ADR-0001](docs/adr/0001-convert-in-browser-only.md)）。

## 開発

作業の決まりとディレクトリの一覧は [AGENTS.md](AGENTS.md) にある。
