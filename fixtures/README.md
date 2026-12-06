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
| [large.tex](tex/large.tex) | 実在の論文と同じくらいの規模（10 ページ、数式 200 個、図と表 10 個） | bench、コアの単体テスト（`extracted/large.json`。`aligned` の式の番号と `e^{-x^2}` の `2` が段落にならないこと） |
| [onecol.tex](tex/onecol.tex) | 1 段組みの読み順、見出しの深さ（節、小節、小小節、番号のない節）、題名、著者、概要。番号つきの箇条書き、脚注、ページ番号が見出しにならないこと | コアの単体テスト（`extracted/onecol.json`） |
| [twocol.tex](tex/twocol.tex) | 2 段組みの読み順。全幅の題名、著者、概要、全幅の図のキャプション、偶数と奇数のページで違うヘッダー、段間に置かれたページ番号、左右の余白が違うページ、段とページをまたぐ段落、行末のハイフン | コアの単体テスト（`extracted/twocol.json`） |
| [acm-front.tex](tex/acm-front.tex) | acmart の journal 形式（`acmtog`）の 1 ページ目。Abstract の見出しのない概要、CCS Concepts、キーワード、助成の脚注、著作権の欄、ACM Reference Format。全幅の teaser で最初の見出しを右の段に送る。TeX Live の acmart を使う | コアの単体テスト（`extracted/acm-front.json`） |
| [acm-hyphen.tex](tex/acm-hyphen.tex) | acmart の journal 形式（`acmtog`）で、行末で分けた語を題名、所属、本文の段落の行末に置く。本文は、同じ行の前のほうにインライン数式がある行と、行末のハイフンが数式に続く行。分ける位置は `\newline` と `\linebreak` で決める。TeX Live の acmart を使う | コアの単体テスト（`extracted/acm-hyphen.json`） |
| [acm-columns.tex](tex/acm-columns.tex) | acmart の journal 形式（`acmtog`）の 2 段組み、5 ページ。段の中の図の外接矩形が段間や隣の段にはみ出す形（クリップした tikz の曲線、段より 1 em 広い楕円、左右の段に並ぶ図）と、2 段にわたる図。上端と下端から 6% より内側に来るランニングヘッダーとフッター、1 ページ目の右の余白の論文番号。図は浮動させずにソースの位置に置き、`\newpage` で段を終えて左右の段に並べる。TeX Live の acmart と tikz を使う | コアの単体テスト（`extracted/acm-columns.json`） |
| [acm-figures.tex](tex/acm-figures.tex) | acmart の journal 形式（`acmtog`）の 2 段組み、5 ページ。図はどれも制御点をクリップの矩形の上下の遠くに置いた tikz の曲線で、文字を含まない。PathBox が、2 段にわたる図ではランニングヘッダーとキャプションの下の左右の段の本文まで、段の中の図では前後の段落とキャプションまで、小節の見出しのすぐ下の図では見出しの上まで広がる。TeX Live の acmart と tikz を使う | コアの単体テスト（`extracted/acm-figures.json`） |
| [acm-float-refs.tex](tex/acm-float-refs.tex) | acmart の journal 形式（`acmtog`）の 2 段組み。結論の節の終わりに置いた 2 段にわたる図と段の中の図が、参考文献が始まった後のページの上に刷られる。参考文献は架空の項目が 44 個。TeX Live の acmart と tikz を使う | コアの単体テスト（`extracted/acm-float-refs.json`） |
| [acm-notes.tex](tex/acm-notes.tex) | acmart の journal 形式（`acmtog`）の 2 段組み、1 ページ。左の段から右の段へまたぐ段落の前半に脚注を付け、脚注が左の段の下端に刷られる。itemize の各項目は 2 行以上で、2 行目が記号の後ろの文字の左端にそろう。TeX Live の acmart を使う | コアの単体テスト（`extracted/acm-notes.json`） |
| [cgf-footer.tex](tex/cgf-footer.tex) | Computer Graphics Forum に似た組み方の 2 段組み、3 ページ。どのページの下端にも、丸で囲んだ c（`\textcircled{c}`）の著作権の行を 2 行（1 ページ目は 3 行）重ねて刷る。1 行目は全ページで同じ文字列で、中心が下端から 12% より内側にあり、最も下の行でもない。1 ページ目の 2 行目と 3 行目は折り返しが違い、1 ページ目にしか現れない。1 ページ目の題名の上にだけ学会の名前と巻と号のランニングヘッダーを刷り、太字の Abstract の見出しの後ろに太字の CCS Concepts の札を置く | コアの単体テスト（`extracted/cgf-footer.json`） |
| [memo.tex](tex/memo.tex) | 見出しのない短い文書。題名と本文と同じフォントサイズの著者の後ろに、節の見出しのない両端揃えの段落だけが 2 ページ続く。1 ページ目の最も下の行は、下端から約 8.5% にある、1 回だけ現れる数字だけの表の行。ページ番号は刷らない | コアの単体テスト（`extracted/memo.json`） |
| [footnotes.tex](tex/footnotes.tex) | 標準の `article` の 1 段組み、2 ページ。1 ページ目の下端に、著者名の `\thanks` の脚注（`∗` を 2 人から指し、`†` を 1 人から指す）、記号を空にした `\footnotetext` の学会名の行、序論から番号で指す本文の脚注 1 を刷る。2 ページ目には、字下げがそろう短い本文の脚注 2 と 3 と、語の後ろに空白を置いて付けた脚注 4 を刷る | コアの単体テスト（`extracted/footnotes.json`）、E2E（`e2e/footnotes.spec.ts`、`e2e/reader.spec.ts`） |
| [math-limits.tex](tex/math-limits.tex) | Times と mathptm の 2 段組み、1 ページ。StandardSymL の ∑ の真下の添字（2 つの ∑ の添字が 1 本の行になる）、`\operatorname*{argmin}_u`、`\overset{\mathrm{def}}{=}` と英字の多い行を含む `cases`、指数の中の分数の添字を、式の番号つきの別行数式に置く。期待する別行数式の TeX は [math-limits.display.txt](tex/math-limits.display.txt) に書く | コアの単体テスト（`extracted/math-limits.json`）、KaTeX との結合テスト（`math-limits.display.txt`） |

`tables`、`math-cm`、`math-ptm` は E2E と bench のほかに、コアの単体テストも抽出した JSON（`extracted/`）を使う（1 段組みのページ番号、概要のない論文の著者、1 段組みのページの別行数式）。

`onecol`、`twocol`、`acm-front`、`acm-columns`、`acm-figures`、`acm-notes`、`memo`、`cgf-footer` の段落は「Paragraph 番号」で始まり、テストは段落の最初の 5 語がソースの順に並ぶかを確かめる。
抽出した JSON を小さく保つため、ページの大きさを A4 より小さくしている（`acm-front`、`acm-hyphen`、`acm-columns`、`acm-figures`、`acm-float-refs`、`acm-notes` は、acmart の版面を変えないため除く）。
