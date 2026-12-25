# E2E

拡張を読み込んだ Chromium で viewer を開き、テスト用 PDF を変換した表示を確かめる。
書き方は [docs/dev/e2e.md](../docs/dev/e2e.md) に従う。
共通の準備（拡張の読み込み、ローカルの HTTP サーバー、外への通信の遮断、エラーの収集）は [fixtures.ts](fixtures.ts) にある。
コアと viewer の統合のあとに通るべき流れは [pending.ts](pending.ts) に挙げる（docs/dev/e2e.md「まだ通らない流れ」）。

```sh
npm run e2e                                  # npm run build と npm run build:site のあと playwright test
npm run e2e:real -- ~/Downloads/3505246.pdf  # 手元の実在の論文で、表示の崩れを確かめる（PDF はコミットしない）
```

表示の崩れの検査は [layout-checks.ts](layout-checks.ts) にあり、[layout.spec.ts](layout.spec.ts) と [real/layout.real.ts](real/layout.real.ts) が使う（docs/dev/e2e.md「表示の崩れを確かめる」）。
`npm run e2e:real` の入口は [real/run.ts](real/run.ts)、設定は [real/playwright.config.ts](real/playwright.config.ts) で、報告は `playwright-report/real/` に書く。

## 流れと確かめること

「統合待ち」の列に機能の名前がある流れは、今は通らないことを宣言して毎回流す（[pending.ts](pending.ts)）。

| 流れ | 確かめること | 統合待ち | テスト |
|---|---|---|---|
| `basic.pdf` を `viewer.html?src=` で開く | 本文の語が段落に出て、状態の行とエラーが消え、「元の PDF」が出る | | [viewer.spec.ts](viewer.spec.ts) |
| `basic.pdf` を `viewer.html?src=` で開く | タブの URL の末尾が `&name=basic.html` になり、`src` は変わらない | | [viewer.spec.ts](viewer.spec.ts) |
| `basic.pdf` を開いて変換を終える | `pdf2html:convert` と `pdf2html:after-fetch` の measure が記録される | | [viewer.spec.ts](viewer.spec.ts) |
| `reason=file-access` で開き、「拡張の詳細を開く」を押す | 案内の文言を出し、拡張の詳細を新しいタブで開く | | [viewer.spec.ts](viewer.spec.ts) |
| `basic.pdf` を file:// の URL で開き、「ローカルのファイルの読み込みを許可」を押す | 押す前は案内の文言とボタンと「元の PDF を開く」を出し、上部のバーと進捗バーを出さない。押したら変換し、本文の語が段落に出る | | [file-url.spec.ts](file-url.spec.ts) |
| `basic.pdf` を file:// の URL で開いて許可したあと、開き直す | ボタンを押さずに変換する | | [file-url.spec.ts](file-url.spec.ts) |
| `src` に `javascript:` を入れて開く | 取得せずにエラーの文言を出し、「元の PDF を開く」を出さない | | [viewer.spec.ts](viewer.spec.ts) |
| PDF でない応答の URL を `viewer.html?src=` で開く | PDF でないことの文言と「元の PDF を開く」を出し、上部のバーを出さない | | [viewer-states.spec.ts](viewer-states.spec.ts) |
| `basic.pdf` を開いて変換を終える。PDF でない応答の URL を開く | どちらも進捗バーと状態の文言を隠す | | [viewer-states.spec.ts](viewer-states.spec.ts) |
| `basic.pdf` を開いて「元の PDF」を押す | 元の URL を新しいタブで開く | | [viewer-states.spec.ts](viewer-states.spec.ts) |
| `basic.pdf` を開いて変換を終える | `pdf2html:fetch` と `pdf2html:after-fetch` の measure を分けて記録する | | [viewer-states.spec.ts](viewer-states.spec.ts) |
| 375 px の幅で `basic.pdf` を開く | 横にはみ出さずに本文を出す（スクリーンショットを記録に残す） | | [viewer-states.spec.ts](viewer-states.spec.ts) |
| `paper.pdf`（2 段組みの論文）を開く | エラーにならずに、本文の段落が出る | | [paper.spec.ts](paper.spec.ts) |
| `paper.pdf` を開く | 上部のバーの題名と著者、タブの題名 | headings | [paper.spec.ts](paper.spec.ts) |
| `paper.pdf` を開く | 節、小節、参考文献の見出しの文字列と並び | headings | [paper.spec.ts](paper.spec.ts) |
| `paper.pdf` を開き、目次の「3 Experiments」を押す | 目次の項目の文字列と並び、押した節へ移ること | headings | [paper.spec.ts](paper.spec.ts) |
| `paper.pdf` を開く | 左の段、右の段、次のページの順に段落が並ぶ | readingOrder | [paper.spec.ts](paper.spec.ts) |
| `paper.pdf` を開く | 数式が KaTeX で描かれ、別行数式に式の番号が付く | math | [paper.spec.ts](paper.spec.ts) |
| `paper.pdf` を開き、別行数式の列の幅を、式とボタンが 1 行に入らない幅に縮める | 番号とボタンが次の行に移り、式の右端が隠れない | math | [paper.spec.ts](paper.spec.ts) |
| `paper.pdf` を開き、別行数式の「TeX をコピー」を押す | 描いた TeX がクリップボードに入り、「コピーしました」が出る | math | [paper.spec.ts](paper.spec.ts) |
| `paper.pdf` を開く | 図の枠とキャプション | figures | [paper.spec.ts](paper.spec.ts) |
| `paper.pdf` を開く | booktabs の表が、見出しの行とデータの行をもつ HTML の表になる | tables | [paper.spec.ts](paper.spec.ts) |
| `paper.pdf` を開く | 参考文献の項目と、本文の引用から項目へのリンク | references | [paper.spec.ts](paper.spec.ts) |
| `paper.pdf` を開く | 図、表、式、節への参照から、それぞれの箇所へのリンク | references | [paper.spec.ts](paper.spec.ts) |
| `fixtures/pdf/` の各 PDF を 1280 × 800 と 375 × 812 で開く | 横にはみ出さず、本文の要素が列に収まり、縦に積むブロックが重ならず、数式は KaTeX か画像で、図を描き終え、U+FFFD が 1% 未満で、上部の題名が 1 行。文字の並び（行末のハイフン、著者の欄、見出し、ヘッダーとフッター、断片の段落）が崩れない（スクリーンショットを記録に残す） | | [layout.spec.ts](layout.spec.ts) |
| `npm run e2e:real` に渡した手元の論文を、HTTP と file://（許可のボタンを押してから）の両方で、1280 × 800 と 375 × 812 で開く | `layout.spec.ts` と同じ検査に加え、題名が空でなく、段落が 5 つ以上、見出しが 1 つ以上ある | | [real/layout.real.ts](real/layout.real.ts) |
| ローカルの HTTP サーバーに、挙げていないパスを要求する | `..` や符号化した `/` を含むパスも 404 になる | | [harness.spec.ts](harness.spec.ts) |
| viewer のページから外へ `fetch` する | 要求を遮断して記録する（記録があればテストが落ちる） | | [harness.spec.ts](harness.spec.ts) |
| viewer のページで捕まえない例外を投げる | 例外を集める（集めたものがあればテストが落ちる） | | [harness.spec.ts](harness.spec.ts) |
| `basic.pdf` を変換する | 押さなくても新しいタブに reader が自動で開き、題名、著者、本文の語、KaTeX の数式を viewer と同じに出し、`<html lang>` を `en` にし、URL のフラグメントを消す。ボタンは「Web ページとして開く」で押せる状態になり、ボタンの右に文言を出さない | | [reader.spec.ts](reader.spec.ts) |
| `paper.pdf` を変換する | 数式を KaTeX で描き、図を `blob:` の画像で出し、目次のリンクが本文の節を指す。reader の表示も `expectReadableLayout` と `expectReadableText` で確かめる | | [reader.spec.ts](reader.spec.ts) |
| `basic.pdf` を変換する | reader を viewer のタブのすぐ右（`index` が viewer のタブの次で、`openerTabId` が viewer のタブ）に前面のタブとして開き、しばらく待っても 2 つ目の reader を開かない（1 回の変換で 1 回だけ） | | [reader.spec.ts](reader.spec.ts) |
| 自動で開いた reader を再読み込みしてから、viewer の「Web ページとして開く」を押す | 新しい鍵の reader が新しいタブに開き、本文を出す | | [reader.spec.ts](reader.spec.ts) |
| reader を開いたあと、同じ鍵の URL を別のタブで開き、reader を再読み込みする | どちらも「論文を受け取れませんでした。…」を出し、本文を出さない（鍵は 1 回だけ使える） | | [reader.spec.ts](reader.spec.ts) |
| viewer が作っていない鍵で reader を開く | 「論文を受け取れませんでした。…」を出し、本文を出さない | | [reader.spec.ts](reader.spec.ts) |
| 入っていない拡張の ID で reader を開く | 「pdf2html の拡張に接続できませんでした。…」を出す | | [reader.spec.ts](reader.spec.ts) |
