# E2E

拡張を読み込んだ Chromium で viewer を開き、テスト用 PDF を変換した表示を確かめる。
書き方は [docs/dev/e2e.md](../docs/dev/e2e.md) に従う。
共通の準備（拡張の読み込み、ローカルの HTTP サーバー、外への通信の遮断、エラーの収集）は [fixtures.ts](fixtures.ts) にある。
コアと viewer の統合のあとに通るべき流れは [pending.ts](pending.ts) に挙げる（docs/dev/e2e.md「まだ通らない流れ」）。

```sh
npm run e2e   # npm run build と npm run build:site のあと playwright test
```

## 流れと確かめること

「統合待ち」の列に機能の名前がある流れは、今は通らないことを宣言して毎回流す（[pending.ts](pending.ts)）。

| 流れ | 確かめること | 統合待ち | テスト |
|---|---|---|---|
| `basic.pdf` を `viewer.html?src=` で開く | 本文の語が段落に出て、状態の行とエラーが消え、「元の PDF」が出る | | [viewer.spec.ts](viewer.spec.ts) |
| `basic.pdf` を開いて変換を終える | `pdf2html:convert` と `pdf2html:after-fetch` の measure が記録される | | [viewer.spec.ts](viewer.spec.ts) |
| `reason=file-access` で開き、「拡張の詳細を開く」を押す | 案内の文言を出し、拡張の詳細を新しいタブで開く | | [viewer.spec.ts](viewer.spec.ts) |
| `src` に `javascript:` を入れて開く | 取得せずにエラーの文言を出し、「元の PDF を開く」を出さない | | [viewer.spec.ts](viewer.spec.ts) |
| PDF でない応答の URL を `viewer.html?src=` で開く | PDF でないことの文言と「元の PDF を開く」を出し、上部のバーを出さない | | [viewer-states.spec.ts](viewer-states.spec.ts) |
| `basic.pdf` を開いて「元の PDF」を押す | 元の URL を新しいタブで開く | | [viewer-states.spec.ts](viewer-states.spec.ts) |
| `basic.pdf` を開いて変換を終える | `pdf2html:fetch` と `pdf2html:after-fetch` の measure を分けて記録する | | [viewer-states.spec.ts](viewer-states.spec.ts) |
| 375 px の幅で `basic.pdf` を開く | 横にはみ出さずに本文を出す（スクリーンショットを記録に残す） | | [viewer-states.spec.ts](viewer-states.spec.ts) |
| `paper.pdf`（2 段組みの論文）を開く | エラーにならずに、本文の段落が出る | | [paper.spec.ts](paper.spec.ts) |
| `paper.pdf` を開く | 上部のバーの題名と著者、タブの題名 | headings | [paper.spec.ts](paper.spec.ts) |
| `paper.pdf` を開く | 節、小節、参考文献の見出しの文字列と並び | headings | [paper.spec.ts](paper.spec.ts) |
| `paper.pdf` を開き、目次の「3 Experiments」を押す | 目次の項目の文字列と並び、押した節へ移ること | headings | [paper.spec.ts](paper.spec.ts) |
| `paper.pdf` を開く | 左の段、右の段、次のページの順に段落が並ぶ | readingOrder | [paper.spec.ts](paper.spec.ts) |
| `paper.pdf` を開く | 数式が KaTeX で描かれ、別行数式に式の番号が付く | math | [paper.spec.ts](paper.spec.ts) |
| `paper.pdf` を開き、別行数式の「TeX をコピー」を押す | 描いた TeX がクリップボードに入り、「コピーしました」が出る | math | [paper.spec.ts](paper.spec.ts) |
| `paper.pdf` を開く | 図の枠とキャプション | figures | [paper.spec.ts](paper.spec.ts) |
| `paper.pdf` を開く | booktabs の表が、見出しの行とデータの行をもつ HTML の表になる | tables | [paper.spec.ts](paper.spec.ts) |
| `paper.pdf` を開く | 参考文献の項目と、本文の引用から項目へのリンク | references | [paper.spec.ts](paper.spec.ts) |
| `paper.pdf` を開く | 図、表、式、節への参照から、それぞれの箇所へのリンク | references | [paper.spec.ts](paper.spec.ts) |
| `basic.pdf` を変換し、「Web ページとして開く」を押す | 新しいタブに reader が開き、題名、著者、本文の語、KaTeX の数式を viewer と同じに出し、`<html lang>` を `en` にし、URL のフラグメントを消す。ボタンは元の文言に戻る | | [reader.spec.ts](reader.spec.ts) |
| `paper.pdf` を変換し、「Web ページとして開く」を押す | 数式を KaTeX で描き、図を `blob:` の画像で出し、目次のリンクが本文の節を指す | | [reader.spec.ts](reader.spec.ts) |
| reader を開いたあと、同じ鍵の URL を別のタブで開き、reader を再読み込みする | どちらも「論文を受け取れませんでした。…」を出し、本文を出さない（鍵は 1 回だけ使える） | | [reader.spec.ts](reader.spec.ts) |
| viewer が作っていない鍵で reader を開く | 「論文を受け取れませんでした。…」を出し、本文を出さない | | [reader.spec.ts](reader.spec.ts) |
| 鍵の期限（60 秒）を過ぎてから、または鍵を作った viewer のタブを閉じてから reader を開く | 「論文を受け取れませんでした。…」を出し、本文を出さない | | [reader.spec.ts](reader.spec.ts) |
| reader をほかのページの枠（iframe）に入れる | 中身を求めずに「論文を受け取れませんでした。…」を出し、鍵は使われずに残る | | [reader.spec.ts](reader.spec.ts) |
| 入っていない拡張の ID で reader を開く | 「論文を受け取れませんでした。…」を出す | | [reader.spec.ts](reader.spec.ts) |
| ページに `chrome.runtime.sendMessage` がない状態で reader を開く | 「pdf2html の拡張に接続できませんでした。…」を出す | | [reader.spec.ts](reader.spec.ts) |
| ローカルの HTTP サーバーに、挙げていないパスを要求する | `..` や符号化した `/` を含むパスも 404 になる | | [harness.spec.ts](harness.spec.ts) |
| viewer のページから外へ `fetch` する | 要求を遮断して記録する（記録があればテストが落ちる） | | [harness.spec.ts](harness.spec.ts) |
| viewer のページで捕まえない例外を投げる | 例外を集める（集めたものがあればテストが落ちる） | | [harness.spec.ts](harness.spec.ts) |
