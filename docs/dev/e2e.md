# E2E の書き方

E2E は、画面を操作したときの表示と、画面から外へ送るメッセージを確かめる。
どの層で確かめるかの判断は [testing.md](testing.md) に従い、この文書は E2E を書くと決めた後の作法を書く。

## E2E で確かめること

| 確かめる | 確かめない（ほかの層で書く） |
|---|---|
| 操作に応じて表示が変わる | 計算や変換の結果（単体） |
| 操作で外へ送るメッセージの中身 | 外部サービスとのやりとり（シナリオ） |
| キー操作、フォーカス、ドラッグ | 本物の実行環境の API、CSP、配布物のメニュー（単体か手動） |

単体で確かめられることを E2E に書かない。
E2E は遅く、落ちたときに原因の場所が分かりにくいため。

## しくみ

- 画面だけを開発用ハーネスで開き、画面の外（サーバー、拡張機能の本体など）はモックが真似る。
- 画面から外へ送ったメッセージはハーネスが記録し、テストはその記録を読む。
  外から画面へのメッセージは、テストからハーネスに送る。
- 最初の状態は、ハーネスのクエリ（`?sample=1` など）で選ぶ。
  新しい状態が要るときは、ハーネスにサンプルとクエリを足し、`src/` のコードにテスト用の分岐を入れない。

<!-- TODO(template): ハーネスの場所、起動の仕方、クエリの一覧を書く -->

## 1 本のテストの形

1 本のテストは、準備（クエリで開く）、操作、確かめる（表示と送ったメッセージ）の順に書き、確かめる流れは 1 つにする。
次の例は Playwright を使う場合のもの。

```ts
// 一覧の並べ替え（設計書 9 章「一覧」）。
test.describe('一覧', () => {
  test('列の見出しを押すと、その列で昇順に並べ、並べ替えのメッセージを送る', async ({ page }) => {
    await page.goto('/?sample=list');
    await page.getByRole('columnheader', { name: '更新日' }).click();

    await expect(page.getByTestId('list-row').first()).toHaveText(/2026-01-01/);
    expect(await sentMessages(page)).toEqual([{ type: 'sort', column: 'updatedAt', order: 'asc' }]);
  });
});
```

- 各テストは単独で、どの順でも通るようにする。
  前のテストが作った状態に頼ると、1 本だけ流したときと並列で流したときに結果が変わるため。
- 各テストの前にページのエラーとコンソールのエラーを集め、後で空であることを確かめる（全テストに共通の前処理と後処理にする）。
  描画中の例外は画面に出ないことがあるため。
- 見た目だけで終えず、送ったメッセージの中身まで確かめる。
- テストの名前は [testing.md](testing.md)「テストの名前」に従う。

## 要素の探し方

- 役割と名前（`getByRole`）か、テスト用の ID（`data-testid`）で探す。
  CSS のクラスや文言の一部では探さない。
  見た目の調整でクラスと文言が変わるたびに、振る舞いは同じなのにテストが落ちるため。
- テスト用の ID は `<画面>-<要素>` の英小文字のケバブケースにする（`list-row`、`settings-save`）。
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
- ハーネスの外への通信は遮断する。
  本物のサービスに届くと、結果が外の状態で変わり、利用者のデータに書き込むおそれもあるため。
- 修飾キーは OS で切り替える（macOS は Meta、ほかは Control）。

## 落ちたとき

- CI では再試行しない（Playwright なら `retries: 0`）。
  再試行で通すと、揺れの原因（待ち方の誤り、テストの間で共有した状態）が残るため。
- 揺れるテストは skip せず、原因を直す。
- 落ちたテストの trace とスクリーンショットを CI の成果物に残す（`trace: 'retain-on-failure'`）。
- `test.only` を残したままコミットしない（CI では `forbidOnly` で落とす）。

## 見た目を確かめるとき

何を確かめるかは [ui.md](ui.md) のチェックリストに従う。

- スクリーンショットは記録として撮るが、画像の比較はしない。
  フォントと OS で画像が変わり、見た目が同じでも落ちるため。
- 既存の製品に見た目を合わせた画面は、大きさ、色、位置を数値で確かめる。

## 画面の遷移を撮る

画面の遷移のレポート（[ui.md](ui.md)「画面の遷移」）は、flowshot で `<ui-flow>` が作る。

```sh
# 画面を撮り直してからレポートを作る。--inline は画像を HTML に埋め込み、1 ファイルで持ち運べるようにする
npx playwright test e2e/visual.spec.ts --update-snapshots && npx flowshot report --inline
```

- `e2e/visual.spec.ts` では、`flows` の `steps` の順に画面を開き、各画面を `toHaveScreenshot('<screen>.png')` で撮る。
  `<screen>` は `steps[].screen` と同じ名前にする。
  flowshot は、この名前で画像を探して矢印でつなぐため。
- 毎回撮り直し、撮った画像（`e2e/visual.spec.ts-snapshots/`）と `.flowshot/` はコミットしない（`.gitignore` に入れてある）。
  画像は OS とフォントで変わるので、コミットすると画面を変えていない PR にも差分が入り、履歴からも消せないため。
  上の「見た目を確かめるとき」のとおり画像の比較はしないので、比較の基準の画像も、flowshot の差分の表示も使わない。
- コミットするのは、撮り直すための `flowshot.config.json` と `e2e/visual.spec.ts` だけにする。
  変えたときの見た目は、CI の成果物（下の「CI でレポートを残す」）で見せる。
- E2E と同じハーネスとサンプルで開き、上の「環境をそろえる」の設定で撮る。
  本物の利用者のデータ、秘密情報、個人のメールアドレスを写さないため。
- `<e2e>` とは別のコマンドにし、`<e2e>` の合否に入れない。

### CI でレポートを残す

PR ごとに CI で `<ui-flow>` を流し、`.flowshot/report.html` を zip にしない成果物として残して、そのリンクを PR にコメントする。

```yaml
permissions:
  contents: read
  pull-requests: write    # PR にコメントするため
steps:
  # （アプリと Playwright を入れる手順）
  - run: <ui-flow>
  - id: upload
    uses: actions/upload-artifact@v7
    with:
      path: .flowshot/report.html
      archive: false      # zip にせず、ブラウザでそのまま開けるようにする
      retention-days: 14  # 14 日で消える
  - env:
      GH_TOKEN: ${{ github.token }}
      URL: ${{ steps.upload.outputs.artifact-url }}
      PR: ${{ github.event.pull_request.number }}
    run: gh pr comment "$PR" --body "画面の遷移のレポート（14 日で消える）：$URL"
```

- `archive: false` で残せるのは 1 つのファイルだけなので、`--inline` で画像を HTML に埋め込む。
- 成果物の名前は、`name` を書いてもファイル名（`report.html`）になる。
- PR のコメントには、GitHub の成果物の画面の URL（`artifact-url`）を貼る。
  ダウンロードの API が返す保存先の URL は、署名の期限が約 10 分で切れるため。

実測（flowshot 0.7.4、actions/upload-artifact@v7、2026-11-14）：
- CI で `npx flowshot report --inline` を流し、`archive: false` で残した成果物は、`Content-Type: text/html`、`Content-Disposition: inline` で返り、ブラウザで開くとレポートが描かれた（JavaScript を止める CSP はなかった）。
- `retention-days: 1` の成果物には、1 日後の失効の日時（`expires_at`）が付いた。
- ダウンロードの API が返す保存先の URL の署名は、約 10 分で期限が切れた。
- GitHub にログインしたブラウザで成果物の画面の URL を開くと、レポートが表示された。

確かめていないこと：
- ブラウザで撮るところ（ダミーの画像で確かめた）。
- 上の `gh pr comment` のステップは、まだ流していない。

<!-- TODO(template): e2e/visual.spec.ts と flowshot.config.json を作り、上の CI のジョブを .github/workflows/ に足す -->

## E2E で確かめられないこと

ハーネスは画面の外を真似るだけなので、本物の実行環境の API、セキュリティの設定（CSP など）、配布物のコマンドとメニューは確かめられない。
単体テストか手動で確かめる。

<!-- TODO(template): このプロジェクトで E2E では確かめられないものを列挙する -->

## 新しい画面を足すとき

- [ ] 操作する要素に、役割と名前か、テスト用の ID がある。
- [ ] 新しい最初の状態を、ハーネスのクエリで開ける。
- [ ] 操作ごとに、表示と送るメッセージの両方を確かめた。
- [ ] 決まった時間だけ待つ箇所に、理由のコメントがある。
- [ ] 1 本だけ流しても、全部を並列で流しても通る。
