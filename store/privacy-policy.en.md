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
The only exception is when you click "Google Scholar で検索" (Search on Google Scholar), described below: the text of the one reference you clicked reaches Google.
The developer does not operate any server that the extension sends data to.

The extension communicates over the network only in the following three cases.

- **When fetching the PDF**: The browser sends a request to the server that hosts the PDF (the same location the PDF was opened from in your tab).
  This request does not include the URL of the page that shows the converted paper.
- **When a conversion finishes**: The extension automatically opens, in a new tab, a display page from GitHub Pages (`https://bishopfunc.github.io/paper2html/reader/`) that shows the converted paper as an ordinary web page.
  It loads the page in the same way when you click "Web ページとして開く" (Open as a web page) to open it again.
  The browser then sends GitHub's servers requests for the display page's files (HTML, scripts, CSS, and fonts), and GitHub receives those requests (including your IP address and browser type) as it does for any web page.
  These requests do not contain the paper's contents or the URL of the original PDF.
  The paper's contents are passed directly, inside your browser, from the tab that shows the converted paper to the display page's tab.
  The display page is configured so that it cannot send the contents it receives anywhere.
  GitHub's handling of the requests is governed by the GitHub Privacy Statement.
  Because the display page opens after every conversion, GitHub receives these requests each time you convert a PDF.
- **When you click "Google Scholar で検索" (Search on Google Scholar)**: The reference card that appears from a citation in the text has a "Google Scholar で検索" link.
  When you click it, the browser opens Google Scholar's search results page (`https://scholar.google.com/`) in a new tab.
  The text of the one reference you clicked (without its number and equations, cut to 256 characters) then reaches Google as the search query.
  Opening the card alone sends nothing, and the extension does not send any other reference or any other part of the paper.
  This request does not include the URL of the page that shows the converted paper (which contains the URL of the original PDF).
  Google's handling of the search is governed by the Google Privacy Policy.

#### Data storage

The extension does not store any data.
The converted result exists only in the memory of the tab that shows the converted paper, and it disappears when you close that tab.
The result is also held in the memory of the display page's tab that opens automatically.
Once the display page has shown the paper, the tab that shows the converted paper closes automatically, and the result remains only in the memory of the display page's tab until you close or reload that tab.
The display page does not store any data either.
The extension has no settings.

However, the URL of the page that shows the converted paper contains the URL of the original PDF.
Like any other page, Chrome records this URL in your browsing history.
The fetched PDF may also remain in Chrome's cache under the same rules as any other download by a page.
The extension does not read your browsing history or the cache.
You can delete both with Chrome's "Clear browsing data".

#### Permissions

The only permissions the extension requests at install time are `activeTab` and `scripting`.
`activeTab` grants access only to the tab where you click the icon, and only at that time.
`scripting` is used to read the PDF already open in the tab where you click the icon, without downloading it again.
It works only on the tab that `activeTab` grants (the tab where you click the icon), and the extension does nothing in that tab other than read the PDF.

Only when you convert a PDF saved on your computer for the first time, the extension requests permission to read local files (`file:///*`).
It requests this only when you click the "ローカルのファイルの読み込みを許可" (Allow reading local files) button in the tab that shows the converted paper.
The granted permission is kept so that later conversions do not ask again.
With this permission the extension can read files on your computer, but it reads only the PDF being converted.
You can revoke the permission in the extension's details page.

#### PDFs saved on your computer

To convert a PDF opened from your computer (file://), you need to turn on "Allow access to file URLs" in the extension's details page and grant the permission to read local files described under "Permissions" above.
If you turn off the setting or revoke the permission, the extension no longer reads files on your computer.
Even with this setting on, the extension reads only the PDF open in the tab where you click the icon.

#### Other extensions on the display page

Because the display page is an ordinary web page, other extensions you have installed (such as translation extensions) may run on it.
How those extensions handle the page's contents (for example, whether they send text to their own servers for translation) is governed by their providers' policies and is outside pdf2html.
Because the display page opens automatically after every conversion, other extensions may run on it for every paper you convert.

#### Clipboard

The extension writes an equation's TeX to the clipboard only when you click the "TeX をコピー" (Copy TeX) button on that equation (available both in the tab that shows the converted paper and on the display page).
The extension does not read the clipboard.

#### Compliance with the Chrome Web Store User Data Policy

The use of information received by the extension adheres to the Chrome Web Store User Data Policy, including the Limited Use requirements.
The extension uses the data it handles only to convert and display PDF papers as HTML; it does not transfer or sell the data to third parties and does not use it for advertising.

#### Changes to this policy

When this policy changes, this page will be updated with a new effective date.

#### Contact

—
