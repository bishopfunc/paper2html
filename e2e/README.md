# E2E

拡張を読み込んだ Chromium で viewer を開き、テスト用 PDF を変換した表示を確かめる。
書き方は [docs/dev/e2e.md](../docs/dev/e2e.md) に従う。
共通の準備（拡張の読み込み、ローカルの HTTP サーバー、外への通信の遮断、エラーの収集）は [fixtures.ts](fixtures.ts) にある。

```sh
npm run e2e   # npm run build のあと playwright test
```

## 流れと確かめること

| 流れ | 確かめること | テスト |
|---|---|---|
| `basic.pdf` を `viewer.html?src=` で開く | 本文の語が段落に出て、状態の行とエラーが消え、「元の PDF」が出る | [viewer.spec.ts](viewer.spec.ts) |
| `basic.pdf` を開いて変換を終える | `pdf2html:convert` と `pdf2html:after-fetch` の measure が記録される | [viewer.spec.ts](viewer.spec.ts) |
| `reason=file-access` で開き、「拡張の詳細を開く」を押す | 案内の文言を出し、拡張の詳細を新しいタブで開く | [viewer.spec.ts](viewer.spec.ts) |
| `src` に `javascript:` を入れて開く | 取得せずにエラーの文言を出し、「元の PDF を開く」を出さない | [viewer.spec.ts](viewer.spec.ts) |
| PDF でない応答の URL を `viewer.html?src=` で開く | PDF でないことの文言と「元の PDF を開く」を出し、上部のバーを出さない | [viewer-states.spec.ts](viewer-states.spec.ts) |
| `basic.pdf` を開いて「元の PDF」を押す | 元の URL を新しいタブで開く | [viewer-states.spec.ts](viewer-states.spec.ts) |
| `basic.pdf` を開いて変換を終える | `pdf2html:fetch` と `pdf2html:after-fetch` の measure を分けて記録する | [viewer-states.spec.ts](viewer-states.spec.ts) |
| 375 px の幅で `basic.pdf` を開く | 横にはみ出さずに本文を出す（スクリーンショットを記録に残す） | [viewer-states.spec.ts](viewer-states.spec.ts) |
