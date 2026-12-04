-- h5i の Phase 0 の試作の Lake プロジェクト（ADR-0006「Phase 0 の確認」、設計書 15 章 U5）。
-- generated/ は `h5i app extract` が proofs/html-escape/ から写した Lean で、手で直さない。
import Lake
open Lake DSL

-- h5i v0.5.7 が固定する Aeneas のコミット（`h5i app doctor` が確かめる）。
require aeneas from git
  "https://github.com/AeneasVerif/aeneas" @ "b86120db3183b0107eb5f2637b11c424cd06ef1c" / "backends/lean"

package pdf2html_proofs

-- `h5i app extract` が写した Lean。手で直さない。
lean_lib Generated where
  srcDir := "generated"
  roots := #[`Pdf2htmlProofHtml]

-- 手で書いた仕様と証明。
@[default_target] lean_lib Proofs where
  roots := #[`EscapeProofs, `CoordProofs]
