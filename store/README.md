# Chrome Web Store に出すもの

Chrome Web Store の掲載と申請に使う文書と画像の置き場所（設計書 16 章 Phase 5、ADR-0001、ADR-0003）。
どのファイルも下書きで、申請の前に、そのときの機能一覧と manifest に合わせて直す。

| ファイル | 中身 | 使う場所（ストアの管理画面） |
|---|---|---|
| [listing.ja.md](listing.ja.md) | 日本語の説明文 | 「ストアの掲載情報」の説明 |
| [listing.en.md](listing.en.md) | 英語の説明文 | `_locales` を足して英語の掲載を作るとき（下の「掲載の言語」） |
| [privacy-policy.ja.md](privacy-policy.ja.md)、[privacy-policy.en.md](privacy-policy.en.md) | プライバシーポリシー | 公開の HTTPS の URL に置き、「プライバシーへの取り組み」に URL を書く |
| [review-notes.md](review-notes.md) | 審査に添える説明（単一の目的、権限の理由、リモートのコード、データの扱い） | 「プライバシーへの取り組み」の各欄 |
| `screenshots/` | スクリーンショット（まだない） | 「ストアの掲載情報」のスクリーンショット |

ストアのアイコン（128 px）には `extension/public/icons/icon128.png` をそのまま使う。
作り方は設計書 9 章「アイコン」にある。

## 申請の前に確かめること

- 説明文に書いた機能が、[docs/features.md](../docs/features.md) で「提供中」になっている。
  まだ提供していない機能を説明文に残すと、審査と利用者に、ない機能を約束することになるため。
- 説明文とプライバシーポリシーの語が、設計書 10 章「用語」にそろっている。
- 権限が設計書 12 章「manifest の権限」と manifest.json に合っている。
  15 章 U2 で `optional_host_permissions` を使うと決めたら、説明文、プライバシーポリシー（日本語と英語の両方）、審査に添える説明の、U2 の結果で直すと書いた箇所を埋める。
- 架空の数値（変換の速さ、利用者の数）と、架空の利用者の声を書いていない（[docs/dev/ui.md](../docs/dev/ui.md)「使わない見た目」）。
  変換の時間を書くなら、Chrome で測った値を、機種と日付とともに書く。

## 掲載の言語

仮の決定として、掲載は日本語だけにする（2026-12-04）。
viewer の文言とエラーの文言が日本語だけなので、英語の掲載を出すと、英語で使える拡張だと誤解させるため。
設計書 16 章 Phase 5 で言語を決めるときに見直す。

英語の掲載を出すには、拡張に `_locales` を足す。
ストアの掲載は、拡張の `_locales/<ロケール>` のディレクトリごとに、説明、スクリーンショット、動画を用意できる（Chrome の Store listing の文書、2026-12-04 に読んだ）。
ストアに出る短い説明は manifest の `description`（132 文字まで）なので、英語の掲載では `_locales/en/messages.json` に英語の `description` も要る（Chrome の manifest の description の文書、2026-12-04 に読んだ）。

## スクリーンショットの置き場所と撮り方

スクリーンショットは、変換の機能を main に統合したあとに撮り、`store/screenshots/` に `01-<内容>.png` の名前で置く。
撮る前の今は、ディレクトリを作っていない。

ストアの決まり（Chrome の Supplying Images の文書、2026-12-04 に読んだ）：

- 1280 × 800 px か 640 × 400 px で、1 枚以上、5 枚まで。
  どちらの大きさで上げても 640 × 400 px に縮めて表示されるので、1280 × 800 px で撮り、縮めても文字が読めるかを確かめる。
- 角を丸めず、余白を付けず、画面の全面を写す。

撮り方：

1. `npm run build` で `dist/` を作り、Chrome の chrome://extensions で `dist/` を読み込む。
2. `fixtures/pdf/` の PDF をローカルの HTTP サーバーから配り（`python3 -m http.server --bind 127.0.0.1 --directory fixtures/pdf` など）、Chrome のタブで開いて、ツールバーのアイコンを押す。
   第三者の論文は、著作権の許諾（CC BY など）を確かめたものだけを写す。
3. viewer のタブで DevTools を開き、デバイスのツールバーで画面の大きさを 1280 × 800 にして、「スクリーンショットをキャプチャ」で撮る。
   CSS で描いた枠や、作り込んだ合成の画像にせず、実際の画面をそのまま置く（[docs/dev/ui.md](../docs/dev/ui.md)「使わない見た目」）。

写すもの（統合のあとに、実際に提供している機能に合わせて選ぶ）：

| 名前 | 写すもの |
|---|---|
| `01-reading.png` | 2 段組みの論文を 1 段にした本文と、左の目次 |
| `02-math.png` | 別行数式と式の番号、「TeX をコピー」のボタン |
| `03-figures-tables.png` | 本文の中の図とキャプション、表 |
| `04-toolbar.png` | Chrome で PDF を開いたタブと、ツールバーの pdf2html のアイコン。ブラウザの枠を写すので、DevTools ではなく OS のスクリーンショットで撮り、1280 × 800 px に切り抜く |

## 参考資料

store/ の文書が根拠にした Chrome の文書（どれも 2026-12-04 に読んだ）。

- Supplying Images：https://developer.chrome.com/docs/webstore/images
- Store listing：https://developer.chrome.com/docs/webstore/cws-dashboard-listing
- Privacy practices：https://developer.chrome.com/docs/webstore/cws-dashboard-privacy
- manifest の description：https://developer.chrome.com/docs/extensions/reference/manifest/description
- User Data FAQ：https://developer.chrome.com/docs/webstore/program-policies/user-data-faq
- Limited Use：https://developer.chrome.com/docs/webstore/program-policies/limited-use
