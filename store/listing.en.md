# ストアの説明文（英語の下書き）

[listing.ja.md](listing.ja.md) の英訳。
仮の決定では掲載を日本語だけにするので（[README.md](README.md)「掲載の言語」）、この文は `_locales` を足して英語の掲載を作るときまで使わない。
日本語の説明文を直したら、この文も同じ PR で直す。
語は設計書 10 章「用語」の意味に合わせ、viewer は "a new tab" と書く。

## 短い説明

`_locales/en/messages.json` の `description` に書く（132 文字まで）。

```text
Converts PDF papers into readable HTML and opens them in a new tab. Conversion runs entirely in your browser.
```

## 詳しい説明

```text
pdf2html converts papers that are published only as PDF into an HTML page that is easier to read in the browser, similar to the HTML versions on arXiv.

How to use
Open the paper's PDF in a tab and click the pdf2html icon in the toolbar. The converted paper opens in a new tab. The tab with the original PDF stays open.

What it does
- Rearranges two-column papers into a single column in reading order.
- Keeps headings and section numbers, and lets you jump to a section from the table of contents.
- Renders equations with KaTeX. "Copy TeX" on each equation copies its TeX to the clipboard.
- Shows figures and tables within the text.
- Links citation numbers and references to figures, tables, equations, and sections to their targets.
- After conversion, the converted paper opens automatically as an ordinary web page in a new tab, so you can use other extensions (such as translation extensions) on it. Once the paper is shown on that page, the new tab with the converted paper closes automatically. If you reload that page, click the icon again on the PDF tab.

Privacy
All conversion happens in your browser. The PDF and its contents are never sent to the developer's servers or to any third party. No usage statistics are sent. The converted result is not saved and disappears when you close the tab.
The only exception: when you click "Google Scholar で検索" (Search on Google Scholar) on a reference card, the text of that one reference reaches Google as the search query.
Each time you convert a PDF, the extension automatically loads a display page from GitHub Pages, so GitHub receives that request (including your IP address). The paper's contents are passed to that page inside your browser and are not sent to GitHub either. They disappear when you close or reload that page's tab. How other extensions running on that page handle it is governed by their own policies.
The only permissions requested at install time are activeTab and scripting. The extension reads the URL of the tab only when you click the icon. To read the PDF already open in that tab without downloading it again, the extension reads the PDF inside that tab.
Only when you convert a PDF saved on your computer for the first time, the extension asks, with a button in the new tab, for permission to read local files.

PDFs that cannot be converted
- PDFs without text information, such as scanned PDFs
- Password-protected PDFs
- PDFs whose author has disallowed copying
Equations are reconstructed from the positions and fonts of characters in the PDF, so some may come out wrong. Equations that cannot be reconstructed are shown as images cut from the original PDF.

PDFs saved on your computer
To convert a PDF opened from your computer (file://), turn on "Allow access to file URLs" in the extension's details page.
The first time, click "ローカルのファイルの読み込みを許可" (Allow reading local files) in the new tab and allow it. The permission is kept, so from then on PDFs are converted without the button.
You can revoke the permission in the extension's details page. Turning off "Allow access to file URLs" also stops the extension from reading PDFs on your computer.
```

## 申請の前に埋めること

[listing.ja.md](listing.ja.md)「申請の前に埋めること」と同じ箇所を、英語の文でも直す。
"Allow access to file URLs" は、英語の Chrome の拡張の詳細に出る表示に合わせる（実物の表示はまだ確かめていない）。
