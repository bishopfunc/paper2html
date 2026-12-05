# ADR-0019: ベンチマークの論文の PDF は公開の URL からだけ取得し、非公開のリポジトリを使わない

- 状態：承認（ADR-0018 を置き換える）
- 日付：2026-12-06

## 背景

ADR-0018 では、取得できる URL のない StrokeStyles（ACM の出版版）のために、論文の PDF を非公開のリポジトリ `bishopfunc/paper2html-papers` に置き、キャッシュにないときは `gh` で取得することにした。
2026-12-06 に利用者は、StrokeStyles のリンクを Goldsmiths Research Online の公開の著者版（https://research.gold.ac.uk/id/eprint/31944/1/strokestyles-opt.pdf）に替えた。
これで、変換の速さで測る 2 本とも、公開の URL から取得できるようになった。

利用者は、公開されているのでこのリポジトリに PDF を置いてよい、非公開のリポジトリは要らない、とも求めた。
しかし、2026-12-06 に公開元の条件を確かめると、次のとおりだった。

- Goldsmiths の著者版：「This is the author's version of the work. It is posted here for your personal use. Not for redistribution.」
- arXiv 1706.03762v7：arXiv.org perpetual non-exclusive license 1.0（arXiv が配布する権利だけで、第三者に再配布の権利を与えない）

## 決定

- **取得元**：ベンチマークに使う論文の PDF は、`bench/speed/papers.json` と `bench/quality/benchmarks/*.json` に書いた公開の URL からだけ取得し、sha256 を確かめてリポジトリの外のキャッシュ（`~/.cache/paper2html/papers/`）に置く。
- **非公開のリポジトリ**：取得元として使わない。`gh` で取得するコードは消す。
- **コミット**：どちらの PDF も再配布を認めていないので、このリポジトリにはコミットしない。
- **StrokeStyles の版**：変換の速さは、Goldsmiths の著者版（20 ページ）で測る。
  ACM の出版版（21 ページ）とは別の PDF なので、ADR-0017 の時点の点とは比べない。

## 結果

- 誰でも、手で PDF を置かずに論文ごとの総合を測れる。
- 公開の URL に届かないときは、手元の PDF をキャッシュに置くまで測れない。
- 公開の URL から取得する時間は、本物の URL からの取得の時間として測れる。

## 検討した代替案

- **このリポジトリにコミットする**：公開元の条件が再配布を認めていないので採らなかった。
- **非公開のリポジトリを予備に残す（ADR-0018 のまま）**：2 本とも公開の URL から取れ、予備のための gh の login と、2 か所の sha256 を直す手間が要らなくなるので採らなかった。
