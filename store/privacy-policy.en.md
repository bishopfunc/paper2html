# プライバシーポリシー（英語の下書き）

[privacy-policy.ja.md](privacy-policy.ja.md) の「公開する文」の英訳。
ストアの掲載を日本語だけにしても、ストアは日本以外の利用者にも表示されるので、公開するときは日本語と英語の両方を置く（仮の決定、2026-12-04）。
根拠の表と公開の前に埋めることは日本語の下書きにあり、日本語の文を直したら、この文も同じ PR で直す。

## 公開する文

### pdf2html Privacy Policy

Effective date: —

pdf2html ("the extension") is a Chrome extension for reading PDF papers by converting them into HTML.
This policy explains what data the extension handles and how.

#### Data the extension handles

The extension handles the following two kinds of data.

- **The URL of the tab where you click the icon**: When you click the extension's icon in the toolbar, the extension reads the URL of that tab.
  It uses the URL as the location to fetch the PDF from.
  It does not read the URLs of tabs where you have not clicked the icon.
- **The PDF and its contents**: The extension fetches the PDF from that URL, extracts text, equations, figures, and tables, and converts them into HTML.

#### Data transmission

All conversion happens in your browser.
The extension does not send the PDF, its contents, the tab's URL, or usage statistics to the developer's servers or to any third party.
The developer does not operate any server that the extension sends data to.

The extension communicates over the network only to fetch the PDF.
When it does, the browser sends a request to the server that hosts the PDF (the same location the PDF was opened from in your tab).
This request does not include the URL of the page that shows the converted paper.

#### Data storage

The extension does not store any data.
The converted result exists only in the memory of the tab that shows the converted paper, and it disappears when you close that tab.
The extension has no settings.

However, the URL of the page that shows the converted paper contains the URL of the original PDF.
Like any other page, Chrome records this URL in your browsing history.
The fetched PDF may also remain in Chrome's cache under the same rules as any other download by a page.
The extension does not read your browsing history or the cache.
You can delete both with Chrome's "Clear browsing data".

#### Permissions

The only permission the extension requests is `activeTab`.
`activeTab` grants access only to the tab where you click the icon, and only at that time.

#### PDFs saved on your computer

To convert a PDF opened from your computer (file://), you need to turn on "Allow access to file URLs" in the extension's details page.
Even with this setting on, the extension reads only the PDF open in the tab where you click the icon.

#### Clipboard

The extension writes an equation's TeX to the clipboard only when you click the "TeX をコピー" (Copy TeX) button on that equation.
The extension does not read the clipboard.

#### Compliance with the Chrome Web Store User Data Policy

The use of information received by the extension adheres to the Chrome Web Store User Data Policy, including the Limited Use requirements.
The extension uses the data it handles only to convert and display PDF papers as HTML; it does not transfer or sell the data to third parties and does not use it for advertising.

#### Changes to this policy

When this policy changes, this page will be updated with a new effective date.

#### Contact

—
