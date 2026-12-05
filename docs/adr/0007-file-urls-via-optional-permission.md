# ADR-0007: file:// の PDF は、optional_host_permissions の file:///* を viewer のボタンで求めてから読む

- 状態：承認（ADR-0003 を補う）
- 日付：2026-12-04

## 背景

ADR-0003 は、file:// の PDF を「ファイルの URL へのアクセスを許可」がオンのときだけ扱うと決め、読めるかは U6 で確かめることにした。
利用者は 2026-12-04 に、ブラウザで開いたローカルの PDF も、Web の PDF と同じように変換し、テストできるようにしたいと求めた。

2026-12-04 に、Playwright 1.65.2 の Chromium 159.0.8154.6（macOS、Apple M5）で、`--load-extension` で読み込んだ拡張の viewer から `fetch('file:///…/basic.pdf')` を試した。

| manifest | `isAllowedFileSchemeAccess()` | `fetch` の結果 |
|---|---|---|
| 今のもの（`permissions` は `activeTab` だけ） | true | 失敗（コンソールに「Not allowed to load local resource」、`TypeError: Failed to fetch`） |
| `host_permissions` に `file:///*` を足したもの | true | 成功（200、98482 バイト）。変換も最後まで通った |
| `optional_host_permissions` に `file:///*` を足し、まだ許可していないもの | true | 失敗（1 行目と同じ） |

「ファイルの URL へのアクセスを許可」がオンでも、`file:///*` のホストの権限がなければ、viewer からローカルのファイルを取得できなかった。
本物の Chrome でツールバーのアイコンを押したときに、`activeTab` の権限で読めるかは、Playwright からアイコンを押せないので確かめていない。

同じ環境で、`optional_host_permissions` に `file:///*` を書いた拡張のページに置いたボタンを Playwright でクリックし、`chrome.permissions.request({ origins: ['file:///*'] })` を呼んだ。
確認の画面は出ずに `true` が返り、そのあと `chrome.permissions.contains` も `true` を返した。
本物の Chrome では確認の画面が出る見込みで、手で確かめる。

## 決定

- **権限**：manifest の `optional_host_permissions` に `file:///*` を書く。
  インストールの時点では求めない。
- **求める場所**：viewer は、`src` のスキームが `file:` のとき、取得の前に次の順で確かめる。
  1. `chrome.extension.isAllowedFileSchemeAccess()` が false なら、今までどおり「拡張の詳細を開く」の案内を出す（ADR-0003）。
     ホストの権限を許可しても、この設定がオフなら読めないため、先に確かめる。
  2. `chrome.permissions.contains({ origins: ['file:///*'] })` が false なら、「ローカルのファイルの読み込みを許可」のボタンを出す。
     押されたら `chrome.permissions.request({ origins: ['file:///*'] })` を呼び、許可されたら変換を始める。
     `chrome.permissions.request` は利用者の操作を起点にした処理の中でしか呼べないため、ボタンを押したときに呼ぶ。
- **許可を残す**：許可した `file:///*` は取り消さずに残す。
  2 回目からは、ボタンを押さずに変換できる。
- **activeTab に頼らない**：本物の Chrome で `activeTab` だけで読めると分かっても、この決定は変えない。
  `activeTab` の権限は、アイコンを押したタブがほかのページへ移ると取り消される見込みで、viewer の再読み込みでは読めなくなりうるため（設計書 7 章「ワンクリック変換」の 5）。

## 結果

よくなること：

- ブラウザで開いたローカルの PDF を変換できる。
- E2E と `npm run e2e:real` が、本物の manifest のまま、ボタンを押して許可する流れを含めて、file:// の取得と変換を確かめられる。
  Playwright の Chromium では、確認の画面が出ずに許可されるため。

受け入れること：

- ローカルの PDF を初めて変換するときは、拡張の詳細の設定に加えて、ボタンを押して許可する必要がある。
- 許可すると、拡張はいつでもローカルのファイルを読めるようになる（「ファイルの URL へのアクセスを許可」がオンの間）。
  拡張の詳細で取り消せることを、ストアの説明文とプライバシーポリシーに書く。
- Chrome Web Store の申請では、`file:///*` を求める理由を説明する。
- 本物の Chrome で確認の画面が出て、許可すると読めることは、E2E では確かめられないので手で確かめる。

## 検討した代替案

- **`host_permissions` に `file:///*` を書く**：ボタンが要らず、2026-12-04 の実測で読めることも確かめた。
  利用者が、インストールの時点で求める権限を増やさず、必要になったときに求める方を選んだため、採らなかった。
- **`activeTab` のまま、権限を変えない**：権限は最小になるが、2026-12-04 の実測では viewer から読めず、本物の Chrome で読めるかも E2E で確かめられない。
  viewer の再読み込みでも読めなくなりうるため、採らなかった。
- **viewer にファイルをドラッグ＆ドロップして開く**：権限は要らないが、ブラウザで開いた PDF のタブからアイコンを押す流れにならず、利用者の求めに合わないため、採らなかった（ADR-0003 の U6 が成り立たないときの代替として残す）。
