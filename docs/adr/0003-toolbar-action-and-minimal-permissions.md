# ADR-0003: ツールバーのアイコンを起点にし、Chrome Web Store に出せる最小の権限にする

- 状態：承認（ADR-0007 が補う）
- 日付：2026-12-04

## 背景

利用者は 2026-12-04 の回答で、変換の起点をツールバーのアイコンにすると決めた。
PDF を開いたタブでアイコンを押すと、変換した HTML を新しいタブ（拡張の viewer ページ）で開く。
同じ回答で、配布を Chrome Web Store で行い、権限の最小化とプライバシーポリシーを初版の範囲に入れると決めた。

Chrome Web Store の審査では、拡張が求める権限ごとに、要る理由を説明する必要がある。
インストールの時点で全サイトへのアクセス（`<all_urls>`）を求めると、インストールの画面に、すべてのサイトのデータを読み書きできるという警告が出る。
審査でも、その理由を問われる。
pdf2html が読む必要があるのは、利用者がアイコンを押したタブの PDF だけである。

Manifest V3 は、拡張の外から取得したコード（JavaScript と WASM）の実行を禁じている。
根拠は Chrome の remote-hosted-code の文書である（2026-12-04 に読んだ）。
pdf.js の本体と Worker、コアの WASM、KaTeX の JavaScript は、拡張に同梱して読み込む必要がある。
KaTeX のフォントと CSS はこの禁止の対象ではないが、ブラウザの中だけで動かす方針（ADR-0001）に従って同梱する。

未確定のことが 2 つある。
1 つめは、`activeTab` だけで、viewer のページから別のオリジンにある PDF を fetch できるかである（設計書 15 章「未確定事項」の U2）。
2026-12-04 に Chromium のソースを読んだ限りでは、`activeTab` はアイコンを押したタブのオリジンを、拡張全体の CORS の許可リストに加える。
そのため viewer からも fetch できる見込みだが、実機では確かめていない。
2 つめは、利用者が「ファイルの URL へのアクセスを許可」をオンにしたときに、file:// の PDF を読めるかである（同 U6）。
どちらも Phase 0 で確かめる（[設計書](../design_doc/20261204_092505_design_doc.md)）。

## 決定

- **起点**：`chrome.action.onClicked` で、アイコンが押されたタブの URL を受け取る。
  service worker は URL のスキームが http、https、file のどれかであることを確かめ、`viewer.html?src=<タブの URL>` を新しいタブで開く。
  スキームがこれ以外のときは viewer を開かない。
  そのとき利用者に何を見せるかは、設計書 15 章の U13 で決める。
  追記（2026-12-04）：利用者は、このとき何もしない（viewer を開かず、何も見せない）提案を採った（[設計書](../design_doc/20261204_092505_design_doc.md) 7 章「ワンクリック変換」の 2、15 章 U13）。
  新しいタブで開いて元のタブを残すのは、アイコンを押したタブが別のオリジンへ移ると、`activeTab` の権限が取り消される見込みだからである。
  根拠は Chromium のソースである（2026-12-04 に読んだ）。
- **viewer での検査**：viewer は `src` を URL として解析し、スキームが http、https、file 以外なら取得しない。
  取得した内容の先頭が `%PDF-` でなければ、pdf.js に渡さずにエラーを表示する。
  追記（2026-12-04）：「先頭」は、先頭の 1024 バイトの中とする。
  pdf.js も `%PDF-` を先頭の 1024 バイトの中で探し、その前に空白などのある PDF も読むためである（pdfjs-dist 6.5.438 の `checkHeader`、2026-12-04 に読んだ。[設計書](../design_doc/20261204_092505_design_doc.md) 6 章「上限」）。
  `src` は URL のクエリ文字列から来るので、service worker を通らずに viewer が開かれた場合も、同じ検査を通す。
  viewer.html は `web_accessible_resources` に入れず、Web のページから開けないようにする。
- **権限の第一候補**：`permissions` には `activeTab` だけを入れ、`host_permissions` は空にする。
- **U2 が成り立たないときの権限**：Phase 0 で `activeTab` だけでは viewer から fetch できないと分かったら、`optional_host_permissions` に http と https のオリジンを書く。
  そして、利用者がアイコンを押したときに、そのタブのオリジンだけを `chrome.permissions.request` で求める。
  `chrome.permissions.request` を呼べる場所（service worker か viewer のボタンか）も U2 で確かめる。
  2026-12-04 に Chromium のソースを読んだ限りでは、`action.onClicked` のリスナーの中で、最初の `await` より前に同期的に呼べば、利用者の操作を起点にした処理とみなされる見込みである。
  この切り替えは本 ADR の決定の一部とし、新しい ADR を書かずに設計書の権限の節を直す。
  追記（2026-12-04）：任意のオリジンを実行時に求めるには、`optional_host_permissions` に `https://*/*` と `http://*/*` を書く必要がある。
  `chrome.permissions.request` で得たオリジンの権限は、取り消すまで残る。
  取得のあとに `chrome.permissions.remove` で取り消すか、残すかは U2 で決める（設計書 12 章「manifest の権限」）。
  Chrome Web Store の申請では、`activeTab` だけでは足りない理由を説明する。
- **入れない権限**：インストールの時点で `<all_urls>` などの広いホストの権限を求めない。
  `tabs`、`webRequest`、`declarativeNetRequest`、`storage` も、要る理由が出るまで入れない。
- **同梱**：pdf.js の本体と Worker、WASM、KaTeX とそのフォントは、すべて拡張に同梱する。
  pdf.js の CMap、標準のフォント、画像の復号に使う WASM も同梱し、拡張の中の URL から読み込む（設計書 5 章「pdf.js の設定」）。
  リモートのコードは読み込まない。
  WASM を読み込むために、`content_security_policy.extension_pages` の `script-src` には `'self'` と `'wasm-unsafe-eval'` だけを書く。
- **file://**：file:// の PDF は、利用者が拡張の詳細で「ファイルの URL へのアクセスを許可」をオンにしたときだけ扱う。
  オンにしていないときは、viewer にその操作を案内する文言を出す。
  U6 でオンにしても読めないと分かったら、file:// を範囲外にし、viewer に PDF のファイルをドラッグ＆ドロップして開く操作を用意する。
  追記（2026-12-04）：オンにしても、`file:///*` のホストの権限がなければ viewer から読めなかった。
  `optional_host_permissions` に `file:///*` を書き、viewer のボタンで求める（[ADR-0007](0007-file-urls-via-optional-permission.md)）。

## 結果

よくなること：

- インストールの画面に、全サイトのデータを読む警告が出ない。
- Chrome Web Store の申請で説明する権限が `activeTab` だけになる（U2 が成り立たないときは、それに `optional_host_permissions` が加わる）。
- `activeTab` だけで済むなら、拡張が PDF を読めるのは、利用者がアイコンを押したタブだけになる。
  U2 が成り立たず、許可したオリジンの権限を残す方を選ぶと、使うたびに、拡張がいつでも読めるオリジンが増えていく。
  その場合は、オリジンが増えていくことと、拡張の詳細で権限を取り消す手順を、ストアの説明文とプライバシーポリシーに書く。

受け入れること：

- PDF を開くたびに、利用者がアイコンを押す必要がある。
  PDF を開いたら自動で変換する動きはない。
- U2 が成り立たないときは、新しいオリジンの PDF を初めて変換するたびに、権限を許可する確認が出る。
- file:// の PDF を読むには、利用者が拡張の詳細で設定を変える必要がある。
- `src` に任意の URL を入れて viewer を開けるので、viewer の検査（スキームと `%PDF-`）が、入口での唯一の検査になる。

## 検討した代替案

- **PDF への移動を横取りして自動で変換する**：PDF を開いたことを知るには、全サイトのホスト権限か、`declarativeNetRequest` などで通信を書き換える権限が要り、権限の最小化に反する。
  また、Chrome 組み込みの PDF ビューアを置き換えることになり、PDF のまま読みたい利用者の邪魔になる。
  利用者もツールバーのアイコンを起点にすると決めたため、採らなかった。
- **右クリックのメニュー（context menu）から変換する**：リンクの上で選べば、PDF を開く前に変換できる利点がある。
  初版はツールバーのアイコンだけにし、後から足す余地として残す。
  足すときは `contextMenus` の権限が要るので、そのときに ADR を書く。
