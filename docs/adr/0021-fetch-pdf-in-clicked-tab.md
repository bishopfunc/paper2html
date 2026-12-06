# ADR-0021: アイコンを押したタブの中で PDF を取得するため、`scripting` の権限を足す

- 状態：承認（ADR-0003 の権限に `scripting` を足す）
- 日付：2026-12-06

## 背景

ADR-0020 で、1 秒の目標をアイコンを押した時点から、本物の URL からの取得を含めて数えることにした。
2026-12-06 に本物の URL で測ると、取得だけで Attention Is All You Need（2.2 MB）が 0.7〜1.1 秒、StrokeStyles（6.8 MB）が 3.3〜3.6 秒かかり、どちらも目標を超えた。

利用者は PDF をタブで開いているので、Chrome はもう PDF を取得している。
しかし、Chromium 159 で確かめると、拡張のページ（viewer）からの `fetch` は、タブが取得した PDF を HTTP のキャッシュから使えなかった（設計書 15 章 U20）。
キャッシュがトップレベルのサイトごとに分かれているためである。

一方で、`scripting` の権限を持つ仮の拡張で、PDF のタブに `chrome.scripting.executeScript` で関数を入れ、タブの中で `fetch` すると、キャッシュから 5〜14 ms で読め、viewer に渡すまで含めて 23〜61 ms だった（U20）。
タブの中の `fetch` は同じオリジンへの要求なので、CORS の許可を返さないサイト（Goldsmiths）でも読める。

## 決定

- **権限**：manifest の `permissions` に `scripting` を足す。
  ホストの権限は足さない。
  `scripting` は、`activeTab` で一時的に許されたタブ（利用者がアイコンを押したタブ）にだけ使える。
- **取得の順**：viewer は、`http:` か `https:` の PDF なら、まず自分を開いたタブ（`chrome.tabs.getCurrent()` の `openerTabId`。service worker が設定する）の中で取得する。
  タブの中の関数は、`fetch(src, { cache: 'force-cache' })` で読み、上限（100 MB）を超えない本体を base64 にして返す。
  viewer は、返ったバイト列に、これまでの取得と同じ大きさと `%PDF-` の検査をかける。
- **やめて、これまでの取得に戻すとき**：`src` が `http:` でも `https:` でもない（`file:` など）、自分を開いたタブがない、タブの URL がフラグメントを除いて `src` と違う（別のページへ移った）、タブに関数を入れられない（`activeTab` の許可が切れた、など）、応答が失敗、上限を超える、base64 の形が違う、`%PDF-` がない。
  どれでも、viewer からのこれまでの `fetch`（設計書 7 章「ワンクリック変換」の 4）に戻る。
- **記録**：どちらで取得したかを `pdf2html:fetch-source`（`tab` か `network`）として記録し、bench が表に出す。
  タブの中で読めなかった理由は、URL を含めずにコンソールに出す。
- **bench**：Playwright ではアイコンを押せず、`activeTab` を与えられない。
  そこで bench の論文ごとの総合は、組み立てた拡張の写しの manifest に、論文の 2 つのオリジンだけのホストの権限を足して読み込む。
  ホストの権限は、アイコンを押したときの `activeTab` と同じく、そのタブに関数を入れることを許す。
  bench は、論文の URL をタブで開いてから（利用者が開いていた状態。数えない）、service worker から `openerTabId` と `clicked` を付けて viewer を開き、押してから表示まで（`pdf2html:since-click`）を目標と比べる。
  この bench では、外への要求を Playwright の route で受けない（`e2e/fixtures.ts` の `routeRequests: false`）。
  route を使うと Playwright が HTTP のキャッシュを使わなくなり、タブの中で読み直す取得もネットワークに出るうえ、Chrome の PDF ビューアの `chrome://resources` の読み込みも止めてしまうため（Playwright 1.65.2、2026-12-06 の実測）。
  ADR-0020 で決めた、viewer の要求を `route.fetch` で本物の回線に出して CORS の許可を足す測り方は、これに置き換える。

## 結果

- タブで開いていた PDF を、もう一度ネットワークから取得せずに変換できる。
- CORS の許可を返さないサイトの PDF も、タブで開けていれば読める（設計書 15 章 U2 の一部）。
- 権限の一覧に `scripting` が増える。
  Chrome Web Store の審査で、使う理由（アイコンを押したタブの PDF を読むため）を説明する。
- base64 での受け渡しで、PDF の大きさの約 1.33 倍の文字列を一時的に作る。
  上限の 100 MB の PDF では約 133 MB になる。
- タブのページを Service Worker が制御していれば、タブの中の `fetch` はその Service Worker を通る。
  返ったものは、これまでの取得と同じ検査にかけるので、PDF でないものは変換しない。

## 検討した代替案

- **これまでどおり viewer から取得する**：取得だけで 1 秒を超えるので採らなかった。
- **ホストの権限（`https://*/*`）を求める**：すべてのサイトへの権限を利用者に求めることになり、ADR-0003 の最小の権限の方針に反するので採らなかった。
- **タブの中で Blob の URL を作って viewer に渡す**：Blob の URL はタブのオリジンに結び付き、拡張のページからは読めないので採らなかった。
