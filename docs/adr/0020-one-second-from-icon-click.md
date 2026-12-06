# ADR-0020: 1 秒の目標を、アイコンを押してから本文と数式を表示し終えるまでにし、PDF の実 URL からの取得を含める

- 状態：承認（目標の終わりの時点は ADR-0024 が、図の描画まで含めるように置き換える）
- 日付：2026-12-06

## 背景

これまでの 1 秒の目標は、PDF の取得を終えてから本文と数式を表示し終えるまでに当て、取得の時間を含めなかった（設計書 15 章 U16 の結果、2026-12-04）。
取得の時間は回線と配信元のサーバーで決まり、拡張では縮められないと考えたためである。

2026-12-06 に利用者は、拡張を起動して PDF をダウンロードしてから変換するまでの時間を 1 秒に抑えたい、と求めた。
ダウンロードは論文の実 URL からのもので、Chrome でその論文の PDF を開いている場面を想定する、とも指定した。
利用者が待つのはアイコンを押してから本文が出るまでで、その中には取得の時間も入るため、取得のあとだけを測っても、利用者の待つ時間が 1 秒に収まるかは分からない。

2026-12-06 に、MacBook Air（Apple M5、24 GB）と家庭の回線で次のことを測った。

- **PDF だけの取得**：curl で 3 回取得すると、Attention Is All You Need（arXiv、2,215,244 バイト）は 0.48〜0.81 秒、StrokeStyles（Goldsmiths、6,792,167 バイト）は 1.29〜1.49 秒だった。
  StrokeStyles は、ネットワークから取得し直すだけで 1 秒を超える。
- **配信元のキャッシュの指定**：Goldsmiths は `cache-control` の `max-age` が約 1 年で `ETag` を付け、arXiv は `ETag` と `Last-Modified` を付けて `max-age` を付けない。
  arXiv は `access-control-allow-origin: *` を返し、Goldsmiths は CORS のヘッダーを返さない。
- **タブの HTTP キャッシュ**：Playwright の Chromium 159（Chrome for Testing、拡張を読み込んだもの）で、タブが arXiv の PDF を Chrome の PDF ビューアで開いたあとに、拡張のページから同じ URL を `fetch` すると 541 ms かかった（拡張のページから 2 回目は 4 ms）。
  Chrome は、タブの HTTP キャッシュを拡張のページと共有しない（トップレベルのサイトでキャッシュを分ける）。
- **タブの中での取得**：`scripting` の権限とホストの権限を足した拡張の一時的な写しで、PDF のタブ（`document.contentType` が `application/pdf`）に `chrome.scripting.executeScript` で関数を差し込めた。
  タブの中で `fetch(url, { cache: 'force-cache' })` を呼び、バイト列を base64 で返すと、全体で Attention は 23 ms（タブの中の `fetch` は 5 ms）、StrokeStyles は 61 ms（同じく 14 ms）だった。
  タブと同じオリジンの `fetch` なので、CORS のヘッダーも要らない。
  `activeTab` だけ（本物のアイコンの操作）で同じことができるかは、まだ確かめていない（設計書 15 章 U20）。

変更前の段階ごとの時間（ローカルの HTTP サーバーから配った PDF、`npm run bench -- --papers`、5 回の中央値、2026-12-06）は、取得のあとの時間（`pdf2html:after-fetch`）が Attention で約 166〜206 ms、StrokeStyles で約 615〜645 ms、そのうち抽出（`pdf2html:extract`）が 412〜457 ms だった。
reader に渡す前に図をすべて描く時間（`pdf2html:render-all`）は 1734〜1775 ms だったが、これは目標の外である。

## 決定

- **目標の範囲**：論文の PDF を Chrome のタブで開いている状態で、ツールバーのアイコンを押した時点から、viewer に本文と数式を表示し終えた時点までを 1 秒以内に終える。
  PDF の実 URL からの取得の時間を含める。
  終わりの時点は今までと同じで、本文と数式を差し込んだあと、`requestAnimationFrame` のコールバックの中で `setTimeout(0)` を待った時点とする。
  図と画像にする表と数式の描画は、今までどおり目標に含めない。
- **押した時刻の受け渡し**：service worker は、アイコンを押した時刻（`Date.now()` のミリ秒）を viewer の URL に `clicked=<時刻>` として付ける。
  viewer は、整数で、未来でなく、viewer の `performance.timeOrigin` より 60 秒以内の前であるときだけ使い、外れたら無視する。
  `clicked` は URL のクエリ文字列から来るので信用せず、読んだら `history.replaceState` でタブの URL から除く。
- **記録する時間**：viewer は、押してから表示し終えるまで（`pdf2html:since-click`）を記録し、記録できたときはこれを 1 秒の目標と比べる。
  あわせて、押してから viewer の読み込みが始まるまで（`pdf2html:click-to-viewer`）と、読み込みの開始から表示までの段階ごとの時間を記録する（名前は設計書 7 章「ワンクリック変換」の 9）。
- **bench での比べ方**：Playwright はツールバーのアイコンを押せない（[docs/dev/e2e.md](../dev/e2e.md)）。
  そこで bench は、viewer の読み込みの開始から表示し終えるまで（`pdf2html:convert`、取得を含む）を 1 秒の目標と比べる。
  押してから viewer の読み込みが始まるまでは、本物の Chrome で、viewer の DevTools の `pdf2html:click-to-viewer` を手で確かめる。
- **実 URL からの取得**：`npm run bench -- --papers` は、各論文を公開の実 URL から取得する（ADR-0019）。
  viewer の要求を Playwright の `page.route` で横取りし、`route.fetch` でネットワークに本物の要求を出し、応答に `Access-Control-Allow-Origin: *` を足して返す。
  ヘッダーを足すのは、アイコンを押したときに `activeTab` が与えるオリジンの許可の代わりで、Goldsmiths が CORS のヘッダーを返さないためである。
  ブラウザのキャッシュは使わず、毎回ネットワークから取得する。
  取得の時間は回線しだいで大きく揺れる（Goldsmiths の 6.8 MB を curl で取ると、2026-12-06 の同じ日に 1.3〜5.2 秒）ので、実 URL の論文は目標を超えても bench を失敗させず、表に「超過」と出す。
  ローカルの HTTP サーバーから配る fixtures の PDF は、これまでどおり目標を超えたら失敗させる。
- **U16 の扱い**：U16 の結果（取得の時間を目標に含めない）は、この ADR で変える。
  設計書 15 章の U16 の行は消さず、日付つきで変えたことを書き足す。

## 結果

- 1 秒の目標が、利用者がアイコンを押してから待つ時間と一致する。
- viewer から実 URL を取得し直す今の流れでは、StrokeStyles は取得だけで 1 秒を超える（curl で 1.29〜1.49 秒、2026-12-06）。
  タブの HTTP キャッシュは拡張のページと共有されないので、目標を満たすには、アイコンを押したタブの中で PDF を取得する方法（設計書 15 章 U20）が要る見込みである。
  その方法には `scripting` の権限を足す必要があるので、別の PR で、それを決める ADR と一緒に入れる。
- 目標の時間は回線と配信元のサーバーで変わるので、同じビルドでも測る場所によって結果が変わる。
  結果には機種と日付に加えて、回線の種類を添える。
- bench は、アイコンを押してから viewer の読み込みが始まるまで（service worker の起動、タブの作成、viewer の HTML の読み込み）を測れない。
  この区間は手で確かめるしかなく、変更で遅くなっても CI では気付けない。
- `pdf2html:since-click` は、service worker の `Date.now()` と viewer の `performance.timeOrigin` の 2 つの時計の差から求めるので、2 つの時計がずれるとその分だけ誤差が入る。

## 検討した代替案

- **取得の時間を目標に含めないまま（U16 の結果のまま）にする**：利用者が待つ時間に取得が入り、利用者が取得を含めて 1 秒にしたいと求めたので採らなかった。
- **viewer の読み込みの開始から測る（`pdf2html:convert` を目標にする）**：service worker の起動、タブの作成、viewer の HTML と JavaScript の読み込みの時間が抜け、利用者が待つ時間より短く出るので採らなかった。
  ただし bench はアイコンを押せないので、bench の中ではこの時間を代わりに目標と比べる。
- **PDF のタブを開いた時点から数える**：利用者は PDF を読んでからアイコンを押すかどうかを決めるので、タブを開いてから押すまでの時間は拡張の処理ではなく、目標に入れると利用者の操作の速さで結果が変わるため採らなかった。
