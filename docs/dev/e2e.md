# E2E の書き方

E2E は、拡張を読み込んだ Chromium で、テスト用 PDF を変換した viewer の表示と、viewer を操作したときの表示の変化を確かめる。
どの層で確かめるかの判断は [testing.md](testing.md) に従い、この文書は E2E を書くと決めた後の作法を書く。

## E2E で確かめること

| 確かめる | 確かめない（ほかの層で書く） |
|---|---|
| テスト用 PDF を変換した viewer の表示（見出し、本文、数式、図） | 字形からブロックと読み順を決める細部、HTML と TeX の組み立て（単体（Rust）） |
| 操作に応じて表示が変わる（数式の TeX のコピーなど） | pdf.js の結果から受け渡しの型を作る処理、メッセージの検査（単体（TypeScript）） |
| キー操作、フォーカス | ツールバーのアイコン、本物の Chrome の PDF ビューア（手動） |

単体で確かめられることを E2E に書かない。
E2E は遅く、落ちたときに原因の場所が分かりにくいため。

## しくみ

- `npm run e2e` は、`npm run build` で `dist/` を作ってから Playwright を流す。
- Playwright は、Chromium を `--load-extension=dist/` で起動し、本物の拡張を読み込む。
- テスト用 PDF（`fixtures/pdf/`）は、テストの間だけ立てるローカルの HTTP サーバーから配る。
  viewer を直接開くと `activeTab` の権限がないので、このサーバーは `Access-Control-Allow-Origin` を返し、viewer から CORS で取得できるようにする。
  そのため、E2E は `activeTab` で取得する本物の経路を確かめない（下の「E2E で確かめられないこと」）。
- テストは、拡張の `viewer.html?src=<テスト用 PDF の URL>` を開いて変換させる。
  ツールバーのアイコンを押す操作は、Playwright から行わない（下の「E2E で確かめられないこと」）。
  アイコンを押したときにタブの URL を検査する処理は、単体テストで確かめる。
- 最初の状態は、`src` に渡すテスト用 PDF で選ぶ。
  新しい状態が要るときは、`fixtures/tex/` に LaTeX のソースを足して PDF を作る（[testing.md](testing.md)「テスト用のデータ」）。
  `extension/src/` のコードには、テスト用の分岐を入れない。

## 1 本のテストの形

1 本のテストは、準備（テスト用 PDF を指定して viewer を開く）、操作、確認（表示を確かめる）の順に書き、確かめる流れは 1 つにする。
次の例の `viewerUrl` は、テスト用 PDF の名前から viewer の URL を作る補助の関数とする（関数名は仮のもの）。

```ts
// 2 段組みのページの読み順（設計書 7 章「段組みと読み順の復元」）。
test.describe('viewer', () => {
  test('2 段組みの PDF では、左の段の段落を右の段の段落より先に表示する', async ({ page }) => {
    await page.goto(viewerUrl('two-column.pdf'));

    const paragraphs = page.getByTestId('viewer-paragraph');
    await expect(paragraphs.first()).toHaveText(/^左の段の最初の段落/);
    await expect(paragraphs.last()).toHaveText(/^右の段の最後の段落/);
  });
});
```

- 各テストは単独で、どの順でも通るようにする。
  前のテストが作った状態に頼ると、1 本だけ流したときと並列で流したときに結果が変わるため。
- 各テストの前にページのエラーとコンソールのエラーを集め、後で空であることを確かめる（全テストに共通の前処理と後処理にする）。
  描画中の例外は画面に出ないことがあるため。
- 要素があることだけで終えず、文字列と並びまで確かめる。
- テストの名前は [testing.md](testing.md)「テストの名前」に従う。

## 要素の探し方

- 役割と名前（`getByRole`）か、テスト用の ID（`data-testid`）で探す。
  CSS のクラスや文言の一部では探さない。
  見た目の調整でクラスと文言が変わるたびに、振る舞いは同じなのにテストが落ちるため。
- コアが作る節、図、表、数式、参考文献の ID（`sec-3`、`fig-1`、`eq-1` など。設計書 7 章「図、表、数式、節への参照」）は仕様で決めた値なので、ID で探してよい。
- KaTeX が出す要素（`.katex`、MathML の `annotation`）は、拡張のコードではなく KaTeX が形を決めるので、テスト用の ID を付けられない。
  これだけは、KaTeX のクラスと要素名で探してよい。
- テスト用の ID は `<画面>-<要素>` の英小文字のケバブケースにする（`viewer-paragraph`、`viewer-math`）。
- 新しい UI には、作るときにテスト用の ID を付ける。

## 待ち方

- 何かが起きるのを待つときは、自動で再試行する assertion（`expect(...).toHaveText` など）を使う。
- 決まった時間だけ待つ（`waitForTimeout`）のは、何も起きないこと（ツールチップがまだ出ないなど）を確かめるときだけにし、理由をコメントに書く。
- 時刻とタイマーに依存する表示は、時計を差し替えて進める（Playwright なら `page.clock`）。
  実時間で待つと遅くなり、CI の負荷で結果が変わるため。

## 環境をそろえる

手元と CI で同じ結果になるように、次を設定ファイルで固定する。

- 画面の大きさ、ロケール（`ja-JP`）、タイムゾーン、配色（ライトかダーク）、アニメーションを減らす設定。
- ブラウザの版（テストランナーの版と一緒に固定する）。
- ローカルの HTTP サーバーの外への通信は遮断し、外へ出ようとする要求があればテストを失敗させる。
  外のサイトに届くと、結果が外の状態で変わるため。
  遮断するだけでテストを失敗させないと、PDF を外に送らない方針（ADR-0001）に反する通信があっても気付けないため。
- 修飾キーは OS で切り替える（macOS は Meta、ほかは Control）。

## 落ちたとき

- CI では再試行しない（Playwright なら `retries: 0`）。
  再試行で通すと、揺れの原因（待ち方の誤り、テストの間で共有した状態）が残るため。
- 揺れるテストは skip せず、原因を直す。
- 落ちたテストの trace とスクリーンショットを CI の成果物に残す（`trace: 'retain-on-failure'`）。
- `test.only` を残したままコミットしない（CI では `forbidOnly` で落とす）。

## まだ通らない流れ

コアや viewer の機能が仮の実装のうちに、その機能が入ったら通るべき E2E を先に書くことがある。
そうしたテストは skip せず、`e2e/pending.ts` の一覧に機能の名前と理由を書き、テストの本体の最初で `expectPending('<機能>')` を呼ぶ。

- `expectPending` は、Playwright の `test.fail` で「今は失敗するはず」と宣言する。
  テストは毎回流れ、失敗すれば通ったものとして数え、通ってしまえば落ちる。
  skip と違い、機能が入ったのに宣言が残っていれば CI が知らせるため。
- 機能を main に入れる PR で、`e2e/pending.ts` のその機能の値を `false` にする。
  落ちたら、その機能はまだ仕様どおりに動いていない。
- 失敗の理由が期待したもの（表示の文字列の食い違いなど）かは、`npx playwright test --reporter=json` の `errors` で確かめる。
  `test.fail` は、準備の誤りなど別の理由の失敗でも通ったものとして数えるため。

## 見た目を確かめるとき

何を確かめるかは [ui.md](ui.md) のチェックリストに従う。

- スクリーンショットは記録として撮るが、画像の比較はしない。
  フォントと OS で画像が変わり、見た目が同じでも落ちるため。
- 既存の製品に見た目を合わせた画面は、大きさ、色、位置を数値で確かめる。

## reader

`e2e/reader.spec.ts` は、viewer で変換して「Web ページとして開く」を押し、新しいタブに開いた GitHub Pages の reader（ADR-0008）を確かめる。

- `npm run e2e` は、`npm run build` のあとに `npm run build:site` で `dist-site/` を作ってから Playwright を流す。
- `e2e/fixtures.ts` は、`https://bishopfunc.github.io/pdf2html_chrome_extension/reader/` の下の要求に、`dist-site/reader/` のファイルを `route.fulfill` で返す。
  `dist-site/reader/` にないファイルへの要求と、ほかの外への要求は、これまでどおり遮断して記録する。
  ページの URL は本物と同じなので、manifest の `externally_connectable` と reader の CSP（パスに絞った `script-src`）が本物と同じ形で効く。
- 2026-12-04 に Playwright 1.65.2 の Chromium で、`route.fulfill` で返した reader に `chrome.runtime.sendMessage` があり、viewer から中身を受け取れることを確かめた。
- 開いた URL のフラグメントの鍵は、reader が読んだらすぐ消すので、テストは viewer の `chrome.tabs.create` を包んで、開いた URL を記録する。
- 2026-12-04 に Playwright 1.65.2 の Chromium で、viewer のタブがない（受け手がいない）ときも、拡張の ID が違うときも、`chrome.runtime.lastError` は同じ「Could not establish connection. Receiving end does not exist.」だった。
  reader はこの 2 つを分けられないので、どちらも「受け取れない」の文言にする（設計書 13 章）。
  「拡張に接続できない」の文言は、ページに `chrome.runtime.sendMessage` がないときだけ出る。
  E2E のブラウザには pdf2html が入っているので、この文言は単体テストで確かめる。
- 鍵の期限切れは、viewer のページの時計を `page.clock` で進めて確かめる（設計書 14 章「E2E」）。

## E2E で確かめられないこと

E2E は viewer を直接開き、テスト用 PDF だけを使うので、次のものは確かめられない。
単体テストか手動で確かめ、手動で確かめたことは PR の本文の「手動でしか確かめられないこと」に書く。

- 本物の Chrome の PDF ビューアで開いたタブから、ツールバーのアイコン（`chrome.action`）を押して viewer が開くこと。
- `activeTab` の権限で別のオリジンの PDF を取得できること（設計書 15 章「未確定事項」の U2）。
- Chrome Web Store の審査に通ること。
- 「ファイルの URL へのアクセスを許可」をオンにしたときとオフのときの、file:// の PDF の扱い（設計書 15 章「未確定事項」の U6）。
- 実在の第三者の論文の PDF での変換（[testing.md](testing.md)「実在の論文で確かめる」）。
- 利用者の PC での変換の時間（`npm run bench` は、開発者の手元の PC か CI の環境で測るだけ）。
- GitHub Pages に公開した reader（本物の `github.io` の応答、Pages の設定、`deploy-pages` の結果）。
  E2E は `dist-site/` から応答するので、公開したあとに本物の Chrome で「Web ページとして開く」を押して確かめる。
- 本物の Chrome での `sender.origin` と `sender.url`、viewer のタブを複数開いたときの応答、`externally_connectable` の `matches`（reader のパス）の外のページに `chrome.runtime` が見えないこと（設計書 12 章「manifest の権限」）。
- 上限の近くの大きさの中身を 1 つのメッセージで渡せること（設計書 6 章「上限」）。
  fixtures の PDF からは上限の近くの大きさの中身を作れないため（設計書 14 章「E2E」）。
  上限の近くの中身を手でどう作るかは、まだ決めていない。
- ほかの拡張（PLaMo 翻訳）が reader を訳せること（設計書 15 章 U17）。

## 新しい画面を足すとき

- [ ] 操作する要素に、役割と名前か、テスト用の ID がある。
- [ ] 新しい状態を、テスト用 PDF を足して開ける。
- [ ] 操作ごとに、表示の文字列と並びを確かめた。
- [ ] 決まった時間だけ待つ箇所に、理由のコメントがある。
- [ ] 1 本だけ流しても、全部を並列で流しても通る。
