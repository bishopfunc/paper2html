# fixtures

テスト用の PDF を作る LaTeX のソース（`tex/`）と、生成した PDF（`pdf/`）。
決まりは [docs/dev/testing.md](../docs/dev/testing.md)「テスト用のデータ」に従い、ソースと PDF の両方をコミットする。

```sh
npm run fixtures   # tex/*.tex を pdflatex で 2 回組み、pdf/ に書く（scripts/fixtures.ts）
```

- 日付（`SOURCE_DATE_EPOCH`）と `/ID`（ソースの `\pdftrailerid`）を固定しているので、同じ TeX Live と Node で作り直すと同じバイト列になる。
  PDF の差分が出たら、ソースか道具の版が変わったということ。
- `\includegraphics` で読むラスター画像（`noise-*.png`）は、組む前に `scripts/fixture-images.ts` が作る。
  画像を `tex/` に置かないのは、同じ画像を PNG と PDF の 2 か所にコミットしないため。
- 文章は fixture のために書いたものにし、第三者の論文の文章を写さない。

| ソース | 中身 | 使うテスト |
|---|---|---|
| [basic.tex](tex/basic.tex) | 1 段組みの最小の論文 | E2E（`e2e/viewer.spec.ts`）、bench |
| [paper.tex](tex/paper.tex) | 2 段組みの論文の形（見出し、数式、図、表、参考文献と参照） | E2E（`e2e/paper.spec.ts`）、bench |
| [large.tex](tex/large.tex) | 実在の論文と同じくらいの規模（10 ページ、数式 200 個、図と表 10 個） | bench |
