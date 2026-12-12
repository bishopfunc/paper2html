# cases

実在の論文で、表示が元の PDF と違って見えたケース（うまくいかないケース）を記録し、見た目のベンチマーク（[bench/docs/quality.md](../bench/docs/quality.md)、ADR-0016）で直す前と直した後を比べるためのディレクトリである。
ケースごとに、崩れ方と原因と直し方と点の変化を残し、同じ崩れが戻っていないかをベンチマークで確かめ続ける。

| ファイル | 中身 |
|---|---|
| [cases.json](cases.json) | ケースの一覧の正本。ID、一言の説明、状態、報告した日、崩れを捉えるベンチマークとそのケースの ID |
| `<ID>/README.md` | ケースごとの記録。症状、元の PDF と該当箇所、原因、直し方、点の変化、残っている崩れ |

一覧は `node scripts/cases.ts --list` で出す。
cases.json の形は [bench/quality/shared/known-cases.ts](../bench/quality/shared/known-cases.ts) が検査し、`npm run check` の `cases.test.ts` が、ディレクトリの記録とベンチマークのケースがそろっているかを確かめる。

## 置かないもの

論文の PDF、PDF の切り抜きと表示のスクリーンショット、ベンチマークの報告は、ここにコミットしない。
論文は第三者の著作物で、報告には論文の切り抜きが入るためである（[bench/docs/quality.md](../bench/docs/quality.md)「流し方」）。
PDF は、ベンチマークの JSON の URL と sha256 で固定し、`~/.cache/paper2html/papers/` に置く。
切り抜きとスクリーンショットは、`npm run cases` を流せば `outputs/` に作り直せる。

## 流し方

```sh
npm run cases                                   # open のケースをすべて流す（拡張を作ってから、ケースごとにそのベンチマークのケースだけを流す）
npm run cases -- 20261212-rememsplat-math       # ID を指定して流す（fixed のケースも流せる）
npm run cases -- 20261212-rememsplat-math -- --no-vlm  # -- の後ろは bench/quality/run.ts にそのまま渡す
node scripts/cases.ts --list                    # 一覧を出す（拡張は作らない）
```

報告は `outputs/<日時>_<ベンチマーク>/report.html` に出る（読み方は [bench/docs/quality.md](../bench/docs/quality.md)「報告の読み方」）。
報告のディレクトリの `cases/<ベンチマークのケースの ID>/pair.png` に、左に PDF の切り抜き、右に表示のスクリーンショットを並べた画像ができる（リポジトリの `cases/` には出ない）。

## ケースを足して直す流れ

1. 崩れを見つけたら、ID を `<報告した日の YYYYMMDD>-<論文と崩れの短い名前>` で決める。
2. `cases/<ID>/README.md` に、症状、元の PDF（URL と版）、該当箇所（ページと式の番号など）を書き、cases.json に `"status": "open"` で 1 項目足す。
3. その論文がどのベンチマークにもなければ、[bench/docs/quality.md](../bench/docs/quality.md)「ベンチマークを足す」に従って足す。
   崩れた箇所を、同じ文書の「ケースを足す」に従ってベンチマークのケースにし、ケースの ID を cases.json の `benchCases` に書く。
   崩れていない箇所も 1 つケースにしておくと、直したときにほかを崩していないかが分かる。
4. `npm run cases -- <ID>` で、直す前の点と画像を取る。
5. 原因を調べ、設計書か ADR を先に直し、崩れを再現する単体テストを書いてから直す（[AGENTS.md](../AGENTS.md)「作業の流れ」）。
6. `npm run cases -- <ID>` で直した後の点を取り、README の点の表を埋める。
   ほかのベンチマークでも `npm run bench:quality -- --benchmark <名前> --no-vlm` を流し、点が下がっていないかを確かめる。
7. 直し終えたら `"status": "fixed"` にする。
   一部が残るなら、残りを別の ID の open のケースにする。
   ベンチマークのケースは消さず、同じ崩れが戻っていないかの確認に使い続ける。

## README.md の節

ケースごとの README.md は、次の節をこの順に置く。

- 症状：表示で何がどう崩れたか。
- 元の PDF と該当箇所：論文の URL と版、ページ、式や図の番号。
- 原因：変換のどの段で、なぜ崩れたか。実測した事実には日付を付ける。
- 直し方：変えた規則と、規則を正本として持つ設計書の節。
- 点の変化：ベンチマークのケースごとの、直す前と直した後のルールの点（測った日、環境、commit）。
- 残っている崩れ：直していない崩れと、それを記録した別のケースの ID。
