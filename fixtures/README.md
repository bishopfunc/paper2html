# fixtures

テスト用の PDF と、その作り方（[docs/dev/testing.md](../docs/dev/testing.md)「テスト用のデータ」）。
ソースと PDF と、PDF から作った JSON をコミットする。

| 場所 | 中身 | 作り方 |
|---|---|---|
| `tex/` | テスト用の PDF を作る LaTeX のソース | 手で書く |
| `pdf/` | `tex/` から作った PDF。E2E（`e2e/`）と bench（`bench/`）が使う | `npm run fixtures` |
| `extracted/` | `pdf/` の PDF から、抽出 Worker と同じ処理で作った受け渡しの型の JSON。コアの単体テスト（`crates/pdf2html-core/tests/fixtures.rs`）が使う | `node scripts/extract-fixtures.ts` |

## PDF の作り方

```sh
npm run fixtures   # tex/*.tex を pdflatex で 2 回組み、pdf/ に書く（scripts/fixtures.ts）
```

- 日付（`SOURCE_DATE_EPOCH`）と `/ID`（ソースの `\pdftrailerid`）を固定しているので、同じ TeX Live と Node で作り直すと同じバイト列になる。
  PDF の差分が出たら、ソースか道具の版が変わったということ。
- `\includegraphics` で読むラスター画像（`noise-*.png`）は、組む前に `scripts/fixture-images.ts` が作る。
  画像を `tex/` に置かないのは、同じ画像を PNG と PDF の 2 か所にコミットしないため。
- 文章は fixture のために書いたものにし、第三者の論文の文章を写さない。

## 受け渡しの型の JSON

コアの単体テストは、ブラウザも pdf.js も動かさずに、実際の PDF から作った入力で読み順と見出しを確かめる。
そのため、抽出 Worker と同じ関数（`extension/src/extract/extract.ts` の `extractDocument`）を Node で動かし、結果を JSON に保存しておく。

```sh
node scripts/extract-fixtures.ts onecol twocol # pdf/onecol.pdf と pdf/twocol.pdf から extracted/ の JSON を作る（名前を並べたものだけ）
node scripts/extract-fixtures.ts               # extracted/ にある JSON を、すべて作り直す
```

- JSON の項目は、設計書 6 章「`extracted` の並べ方」の `pages`、`glyphs`、`rules`、`paths`、`images`、`fonts`、`strings`、`offsets` で、どれも整数の配列である。
  `strings` は UTF-8 のバイト列を 1 バイトずつ並べたもので、`offsets` がその区切りを指す。
- `tex/` のソースか、抽出 Worker の処理（`extension/src/extract/`）を変えたら、PDF と JSON を作り直し、同じ PR でコミットする。
  JSON が古いと、コアのテストは今の抽出 Worker が作らない入力で通ってしまうため。
- Node の pdf.js は fake worker で動き、Chrome の抽出 Worker とは動く環境が違う。
  同じ結果になるかは確かめていない（設計書 15 章 U11）。

## 確認用の PDF

| ソース | 中身 | 使うテスト |
|---|---|---|
| [basic.tex](tex/basic.tex) | 1 段組みの最小の論文 | E2E（`e2e/viewer.spec.ts`）、bench |
| [paper.tex](tex/paper.tex) | 2 段組みの論文の形（見出し、数式、図、表、参考文献と参照）。段間が本文のフォントサイズと同じ 10 pt で、著者を `\and` で横に並べる | E2E（`e2e/paper.spec.ts`）、bench、コアの単体テスト（`extracted/paper.json`） |
| [large.tex](tex/large.tex) | 実在の論文と同じくらいの規模（10 ページ、数式 200 個、図と表 10 個） | bench |
| [onecol.tex](tex/onecol.tex) | 1 段組みの読み順、見出しの深さ（節、小節、小小節、番号のない節）、題名、著者、概要。番号つきの箇条書き、脚注、ページ番号が見出しにならないこと | コアの単体テスト（`extracted/onecol.json`） |
| [twocol.tex](tex/twocol.tex) | 2 段組みの読み順。全幅の題名、著者、概要、全幅の図のキャプション、偶数と奇数のページで違うヘッダー、段間に置かれたページ番号、左右の余白が違うページ、段とページをまたぐ段落、行末のハイフン | コアの単体テスト（`extracted/twocol.json`） |

`onecol` と `twocol` の段落は「Paragraph 番号」で始まり、テストは段落の最初の 5 語がソースの順に並ぶかを確かめる。
抽出した JSON を小さく保つため、ページの大きさを A4 より小さくしている。
