# ADR-0008: 変換した論文を、GitHub Pages の表示用のページにブラウザの中で渡して開けるようにする

- 状態：承認（ADR-0001 を補う。ボタンを押したときだけ開くという起点は ADR-0009 が、reader の URL は ADR-0012 が置き換える）
- 日付：2026-12-04

## 背景

viewer は拡張のページ（`chrome-extension://…`）である。
利用者は 2026-12-04 に、変換した論文を、ほかの拡張の翻訳（PLaMo 翻訳）で訳したいと求めた。
PLaMo 翻訳は viewer のタブで「このページは翻訳できません」と出し、HTML 以外のファイル、ローカルファイル、ブラウザの内部ページを対象外としていた（2026-12-04 に利用者の画面で確かめた）。
Chrome は、拡張が content script を入れるページを、`http`、`https`、`file` などのスキームの URL で指定させ、`chrome-extension` のスキームは指定できない。
そのため、ほかの拡張は viewer の中で動けない。

拡張だけでは http(s) のページを作れない。
拡張は HTTP のサーバーとしてポートを開けず、`blob:` と `data:` の URL で開いても http(s) のページにはならないためである。
利用者は 2026-12-04 に、`http://127.0.0.1` で配ったページなら PLaMo 翻訳で訳せることを確かめた。
ただし、手元のサーバー（Native Messaging のホスト）は Chrome Web Store から入らず、利用者が別に入れる必要がある。
利用者は、拡張を入れるだけで動くことを求め、表示用のページを GitHub Pages で公開する案を選んだ（2026-12-04）。
公開は、このリポジトリから行い、そのためにリポジトリを public にする（利用者の決定、2026-12-04。public にする操作は利用者が行う）。

## 決定

- **表示用のページ**：論文の中身を持たない、表示のためだけの静的なページ（以下、reader）を、このリポジトリの `site/` に置く。
  GitHub Actions で `https://bishopfunc.github.io/pdf2html_chrome_extension/reader/` に公開する。
  reader のスクリプト、CSS、KaTeX の CSS とフォントは、すべて reader と同じオリジンから読み込み、外のサイトから読み込まない。
- **渡し方**：viewer に「Web ページとして開く」のボタンを置く。
  押されたら、viewer は図と画像にする表と数式をすべて描き終えてから、推測できない使い捨ての鍵（128 ビットの乱数）を作り、reader を `#ext=<拡張の ID>&key=<鍵>` を付けて新しいタブで開く。
  reader は `chrome.runtime.sendMessage(<拡張の ID>, { type: 'getDocument', key })` で中身を求める。
  viewer は `chrome.runtime.onMessageExternal` で受け、送り手のオリジンが reader のオリジンで、鍵が合い、期限（初期値 60 秒）の内のときだけ、1 回だけ中身を返す。
  中身は、題名、著者、目次、本文の HTML、図の画像のバイト列である。
  数式は、KaTeX で描いた結果ではなく TeX を、数式の要素の `data-tex` の属性で渡し、reader が同梱の KaTeX で描く。
  KaTeX の出力（`span`、`svg`、`math` と多数の `class`、`style` の属性）を許可リストに入れると、reader の検査が広くなり、検査の誤りから外にデータを送る経路ができうるためである。
  中身はブラウザの中で渡し、GitHub を含むどのサーバーにも送らない。
- **manifest**：`externally_connectable.matches` に `https://bishopfunc.github.io/pdf2html_chrome_extension/reader/*` だけを書く。
  ほかのオリジンのページと、同じオリジンでも reader のパスの外のページは、拡張にメッセージを送れない。
  親のパス（`/pdf2html_chrome_extension/*`）にすると、このリポジトリが将来公開するどのページにも `chrome.runtime` が見え、拡張が入っているかを知られるためである。
- **reader での検査**：reader は、受け取った HTML を、コアの許可リスト（`extension/src/shared/html-allowlist.ts`）に次の 2 つだけを足した検査にかけてから差し込む。
  - `data-math` を持つ要素の `data-tex`。
  - `img`。属性は `data-reader-image` と `alt` だけを許し、`src` は reader が作る。
  図の画像は、許した画像の型だけを `blob:` の URL にする。
- **フレームの中では動かない**：reader は、トップレベルのページでないとき（`window.top !== window`）は中身を求めない。
  同じオリジンのページが reader を `<iframe>` に入れて操ることを、reader の側でも防ぐためである（下の「受け入れること」の信用の範囲を狭めはしない、多層の防御）。
- **公開のビルド**：GitHub Pages に上げる reader をビルドするジョブでは、依存パッケージの install スクリプトを実行しない（`npm ci --ignore-scripts`）。
  このジョブは秘密の値を使わないが、ビルドの結果は渡した論文を受け取る reader そのものなので、依存パッケージの `postinstall` に reader を書き換えさせないためである。
  公開は main からだけ行う。
  リポジトリの Settings → Environments → `github-pages` で、公開できるブランチを main に限る設定は、リポジトリの持ち主が確かめる。
  ほかのブランチから `workflow_dispatch` で別の reader を公開させないためである。
  reader の CSP は、`<meta http-equiv="Content-Security-Policy">` で `connect-src 'none'` を含めて制限し、受け取った中身をどこにも送れないようにする。
- **ほかの拡張の翻訳**：reader で動く翻訳の拡張が、訳す文を自分のサーバーに送ることは、利用者がその拡張を使うと決めたことであり、pdf2html の外の動きとする。
  viewer のボタンを押さなければ、論文はこれまでどおり viewer だけで読める。

## 結果

よくなること：

- 利用者は拡張を入れるだけで、変換した論文を http(s) のページとして開き、ほかの拡張（翻訳など）を使える。
- 論文の中身はブラウザの外に出ない（ADR-0001 の「PDF を外に送らない」を保つ）。

受け入れること：

- reader のコードは GitHub Pages から読み込むので、GitHub と、アカウント `bishopfunc` の GitHub Pages のすべてのサイトに書き込める人を信用することになる。
  `https://bishopfunc.github.io` は、このアカウントのすべての Pages のサイト（ルートに載るユーザーサイトのリポジトリ `bishopfunc.github.io` と、`/<リポジトリ名>/` に載るほかのリポジトリ）が共有する 1 つのオリジンだからである。
  manifest の `matches` と viewer の送り手の検査はパスで絞るが、同じオリジンのコードは止められない。
  たとえば、同じオリジンのページは reader を開くか `<iframe>` に入れてスクリプトで操れる。
  ユーザーサイトのリポジトリがルートのスコープで service worker を登録すると、reader の要求を横取りして、書き換えた reader を返せる。
  そのため、リポジトリ `bishopfunc.github.io` では service worker を登録しない。
  reader 専用のオリジン（専用の GitHub の組織か独自ドメイン）に移すなら、manifest の `externally_connectable` が変わるので、新しい ADR を書く。
  reader のコードが書き換えられると、CSP ごと変えられ、受け取った中身を外に送られうる。
  鍵は使い捨てで期限を設け、ボタンを押したときにしか渡さないので、渡る論文はボタンを押した 1 本だけである。
- リポジトリを public にする。
  公開の前に、履歴に秘密情報と第三者の論文の PDF がないかを確かめる。
- reader を開いている間に viewer のタブを閉じても、reader に渡した中身は残る。
  reader を再読み込みすると、鍵は使い終わっているので、中身は出ない（viewer からもう一度開く）。
- Chrome Web Store の申請で、`externally_connectable` で受け付けるオリジンと理由を説明する。
- ストアから入れた拡張の ID と、手元で読み込んだ拡張の ID は違う。
  reader は URL のフラグメントで受け取った ID に送るので、どちらでも動く。
  reader は ID の形（`a` から `p` の 32 文字）だけを確かめる。
- PLaMo 翻訳が、github.io の reader で、スクリプトで差し込んだ本文を訳せるかは、公開してから確かめる。

## 検討した代替案

- **手元の localhost で配る（Native Messaging のホスト）**：論文も reader のコードも PC の外に出ないが、ホストを Chrome Web Store から入れられず、利用者が別に入れる必要がある。
  利用者が、拡張を入れるだけで動くことを求めたため、採らなかった。
- **変換した HTML を保存し、利用者が自分で配る**：権限は増えないが、利用者の手順が増え、拡張だけでは完結しない。
  採らなかった。
- **変換した HTML を Web のサーバーに上げる**：どの PC からも開けるが、論文の中身が外に出て、ADR-0001 に反する。
  採らなかった。
- **Chrome の組み込みの翻訳（Translator API）を viewer で使う**：拡張だけで動き、外にも出ないが、利用者が使いたい PLaMo 翻訳では訳せない。
  採らなかった。
