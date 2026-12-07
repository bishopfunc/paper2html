# bench

pdf2html のベンチマーク。
2 つあり、コードはベンチマークごとのディレクトリに、文書はこの `bench/docs/` にまとめる。

| ベンチマーク | コマンド | 測るもの | コード | 文書 |
|---|---|---|---|---|
| 速さ | `npm run bench` | 変換の時間（PDF の取得を終えてから表示し終えるまで） | [speed/](../speed/) | [speed.md](speed.md) |
| 見た目 | `npm run bench:quality` | 元の PDF と変換した表示が、どれだけ同じに見えるか | [quality/](../quality/) | [quality.md](quality.md)、[BENCHMARK.md](BENCHMARK.md)、[BENCHMARK-llama.md](BENCHMARK-llama.md)、[BENCHMARK-dpo.md](BENCHMARK-dpo.md)、[RUBRIC.md](RUBRIC.md) |

## 構成

```
bench/
  docs/                文書
    README.md          この案内
    speed.md           速さのベンチマークの流し方
    quality.md          見た目のベンチマークの流し方、出力、ケースの足し方
    BENCHMARK.md       見た目のベンチマークの評価の方法と、attention のケースの説明、基準の点
    BENCHMARK-llama.md llama（LLaMA の論文、2 段組み）のケースと基準の点
    BENCHMARK-dpo.md   dpo（DPO の論文、数式が多い）のケースと基準の点
    RUBRIC.md          見た目のベンチマークの採点の式と基準（正本）
  speed/               速さ（Playwright）
  shared/              速さと見た目が共通に使うもの（sha256 で固定した論文の PDF をキャッシュに用意する）
  quality/             見た目
    run.ts             入口。下の段を順に起こす
    benchmarks/        ケースの定義（論文の URL と sha256、ケースの範囲とロケーター）
    shared/            段の間で共有する型と引数の検査
    capture/           1. 表示の撮影（Playwright）
    rule/              2. PDF の切り抜きとルールの採点（Python、OpenCV）
    vlm/               3. VLM の採点（agy -p か claude -p）
    report/            4. CSV と HTML の報告
    test/              TypeScript の単体テスト
```

見た目のベンチマークの段の流れは [BENCHMARK.md](BENCHMARK.md)「評価の流れ」に書く。
