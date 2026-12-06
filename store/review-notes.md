# 審査に添える説明（下書き）

Chrome Web Store の管理画面の「プライバシーへの取り組み」の各欄に書く文の下書き（設計書 16 章 Phase 5 の（2）〜（4）、ADR-0001、ADR-0003、ADR-0008）。
審査をする人が読むので、欄に書く文は英語にする（仮の決定、2026-12-04）。
各欄の下に、その文の根拠を日本語で書く。

管理画面の欄は、Chrome の Privacy practices の文書（2026-12-04 に読んだ）によると、単一の目的、権限の理由、リモートのコード、データの扱い、プライバシーポリシーの URL の 5 つで、下の節がそれぞれに対応する。
文書には、データの種類の選択肢の正確な表示と、表明の項目の文言は載っていなかった。
申請のときに管理画面の実物で確かめ、この文書の該当の箇所を直す。

## 単一の目的（Single purpose description）

```text
pdf2html converts the PDF paper open in the current tab into a readable HTML page and shows it in a new tab. The conversion runs entirely inside the browser.
```

根拠：設計書 1 章「目的」、ADR-0003「決定」の起点。
変換のほかの機能（目次、数式の TeX のコピー、図と表）は、変換した論文を読むための部分で、別の目的にあたらない。

## 権限の理由（Permission justification）

### activeTab

```text
When the user clicks the toolbar icon, the extension reads the URL of that tab and fetches the PDF from it so that it can be converted. activeTab limits this access to the tab the user clicked, at the time of the click. The extension requests no host permissions at install time.
```

根拠：ADR-0003「権限の第一候補」、設計書 12 章「manifest の権限」。

### scripting

```text
To read the PDF that is already open in the tab where the user clicked the icon, without downloading it again, the extension runs a function in that tab with chrome.scripting.executeScript. The function fetches the tab's own PDF URL (served from Chrome's HTTP cache when available) and returns its bytes to the extension page that converts it. The extension requests no host permissions, so scripting can be used only on the tab that activeTab grants when the user clicks the icon. If this fails, the extension page fetches the PDF itself.
```

根拠：ADR-0021「決定」、設計書 7 章「ワンクリック変換」の 4、12 章「manifest の権限」、15 章 U20。
日本語の理由は「アイコンを押したタブで開いている PDF を、もう一度ダウンロードせずに読むため」。

### optional_host_permissions：file:///*

```text
The extension can convert a PDF that the user opened from their own computer (a file:// URL in the tab). Even with "Allow access to file URLs" turned on, the extension page could not fetch file:// URLs without the file:///* host permission, so it is declared as an optional host permission and is not requested at install time. It is requested with chrome.permissions.request only when the user clicks the "Allow reading local files" button that the extension page shows for a file:// PDF. The grant is kept so that the next local PDF converts without asking again, and the user can revoke it in the extension's details page. The extension reads only the PDF being converted and sends nothing off the device.
```

根拠：ADR-0007「背景」の実測と「決定」、設計書 7 章「ワンクリック変換」の 4、12 章「manifest の権限」。
ボタンの表示は日本語の「ローカルのファイルの読み込みを許可」なので、審査の欄に書くときは英訳を括弧で添えるかを申請のときに決める。

### optional_host_permissions：http と https のオリジン（設計書 15 章 U2 で使うと決めたときだけ）

U2 で `activeTab` だけでは PDF を取得できないと分かり、`optional_host_permissions` を使うと決めたら、次の 3 つを英語で書く。

- `activeTab` だけでは足りない理由（U2 で確かめた事実）。
- 許可を求めるのは、利用者がアイコンを押したタブのオリジンだけであること。
- 取得のあとに `chrome.permissions.remove` で取り消すか、残すか（残すなら、拡張の詳細で取り消せること）。

あわせて、上の activeTab の文から PDF の取得の記述を外し、U2 で確かめた activeTab の役割（タブの URL を読むことなど）だけを書く。
直さないと、activeTab で取得できるとする文と、取得できないので求めるとする文が食い違うため。

### externally_connectable：https://bishopfunc.github.io/paper2html/reader/*

`externally_connectable` は権限ではないが、Web のページから拡張にメッセージを送れるようにする設定なので、権限の理由の欄か、審査をする人への補足の欄に次の文を書く。
どちらの欄に書くかは、申請のときに管理画面の実物で決める。

```text
The manifest declares externally_connectable with a single match pattern, https://bishopfunc.github.io/paper2html/reader/*, and no "ids". This is for opening the converted paper as an ordinary web page: some users want to use other extensions (such as translation extensions) on the converted paper, but content scripts cannot run on the extension's own chrome-extension:// page. Once each conversion finishes (and again whenever the user clicks the "Open as a web page" button to reopen it), the extension page creates a random single-use 128-bit key and opens our static display page on GitHub Pages in a new tab next to it, with the key in the URL fragment (which is never sent to the server). The display page then calls chrome.runtime.sendMessage once with that key. The extension page answers only if the sender's origin and URL path are the display page, the key matches, and it is within 60 seconds; each key works only once. The paper's contents are passed inside the browser and are never sent to GitHub or any other server. The display page contains no paper content itself, loads all of its code from its own path, and its Content Security Policy sets connect-src 'none' so it cannot send what it receives. No other web page and no other extension can message the extension.
```

根拠：ADR-0008「決定」「結果」、ADR-0009「決定」、設計書 6 章「viewer と reader」、12 章「manifest の権限」「reader の公開」。

## リモートのコード（Remote code）

「No, I am not using remote code」を選ぶ。
添える説明が要るときは、次の文を書く。

```text
All JavaScript and WebAssembly (pdf.js, the conversion core, KaTeX) is bundled in the extension package. 'wasm-unsafe-eval' in the extension pages' CSP is required only to instantiate the bundled WebAssembly modules; no code is downloaded at runtime. After each conversion (and when the user clicks the "Open as a web page" button), the extension opens a separate static web page on GitHub Pages in an ordinary tab; that page runs as a normal website, and the extension never loads or executes its code.
```

根拠：ADR-0003「同梱」、設計書 12 章「manifest の権限」の `content_security_policy.extension_pages` の行。
Manifest V3 では、拡張の外から取得したコードを実行できない（Chrome の remote-hosted-code の文書、2026-12-04 に読んだ）。

## データの扱い（Data usage）

### 扱うデータの種類

申告する種類と、その理由は次のとおり。
種類の名前は Chrome の User Data FAQ（2026-12-04 に読んだ）の例の語で、管理画面の選択肢の表示とは違いうる。

| 種類 | 申告 | 理由 |
|---|---|---|
| Website content and resources | する | PDF の中身を読んで変換する。端末の中だけで扱い、送らなくても申告が要る（User Data FAQ の Q3）。利用者が参考文献のカードの「Google Scholar で検索」を押したときだけ、その 1 項目の文が検索語として Google に届く（ADR-0015）。拡張は自分から送らず、ブラウザが検索の結果のページを新しいタブで開く |
| Web browsing activity | する | アイコンを押したタブの URL を読む。読むのは押したタブの 1 つの URL だけだが、FAQ はこの種類に、ブラウザがやり取りする URL を含めている |
| Personally identifiable information、Financial and payment information、Health information、Authentication information、Form data、Personal communications、User-generated content | しない | 扱わない |

Web browsing activity は、Limited Use の決まりで、利用者に目立つ形で示した機能のためのほかは集めて使うことを禁じられている（Chrome の Limited Use の文書、2026-12-04 に読んだ）。
pdf2html はタブの URL を、アイコンを押したときに PDF を取得するためにだけ使い、集めて蓄えないので、申告して説明する方を選ぶ。
申告しないで済むかは一次資料から言い切れず、申告しなかったときに審査で問われるおそれの方が大きいため。

### 表明（Certifications）

管理画面の表明の項目に、すべて当てはまると答える。
pdf2html が Limited Use の決まりに合う理由は次のとおり。

- 扱うデータは、単一の目的（変換して表示する）にだけ使う。
- データを第三者に移さず、売らず、広告と与信に使わない（ADR-0001「外部サービス」「計測」）。
- 人がデータを読むことはない（作者のサーバーがない）。
- データを保存しない（設計書 8 章、15 章 U15）。
- 変換を終えたときに自動で開く表示用のページ（「Web ページとして開く」で開き直したときも同じ）に渡す中身は、ブラウザの中だけで渡し、作者のサーバーにも GitHub にも届かない（ADR-0008「決定」、ADR-0009「決定」）。

## プライバシーポリシーの URL

[privacy-policy.ja.md](privacy-policy.ja.md) と [privacy-policy.en.md](privacy-policy.en.md) の「公開する文」を公開の HTTPS の URL に置き、その URL を書く。
置き場所は申請のときに決める。

## 審査をする人に試してもらう手順

審査の欄に試す手順を書くときは、次の文を使う。
公開の論文の PDF の URL を、申請の前に 1 つ選んで `<URL>` を置き換える。
選ぶ論文は、その日に Chrome で変換できることを確かめておく。

```text
1. Open <URL> in a tab. Chrome shows the PDF in its built-in viewer.
2. Click the pdf2html icon in the toolbar.
3. A new tab opens with the paper converted into HTML.
```
