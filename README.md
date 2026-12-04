# pdf2html

エージェント（Claude Code、Codex など）と一緒にソフトウェアを開発するリポジトリの雛形。
VS Code の拡張機能を 194 コミット（2026-10-30 から 2026-11-09）で作ったときの開発の決まりを、汎用化した。

- 作業の決まりと中身の一覧：[AGENTS.md](AGENTS.md)
- 機能一覧：[docs/features.md](docs/features.md)

## 使い方

1. GitHub の「Use this template」で、新しいリポジトリを作る。
2. `TODO(template)` の箇所をプロジェクトに合わせて書き換え、コメントを消す。

   ```sh
   grep -rn 'TODO(template)' --exclude-dir=.git .
   ```

3. [AGENTS.md](AGENTS.md)「コマンド」と本文の `<check>`、`<e2e>`、`<ui-flow>` を置き換える。
4. [docs/design_doc/TEMPLATE.md](docs/design_doc/TEMPLATE.md) を `docs/design_doc/YYYYMMDD_HHMMSS_design_doc.md` に写して、初版の設計書を書く。
5. 根本の方針（言語と実行環境、データの持ち方、外部サービスとの関係）を ADR-0001 から書く（[docs/adr/README.md](docs/adr/README.md)）。
6. GitHub の設定で main を保護し、CI の `pr` を必須にする。
7. 最初のコミットにする。
