/-
整数の座標の比較 `space_between` の証明（ADR-0006「Phase 0 の確認」の試作 2 の一部、設計書 15 章 U5）。
コアが受け取る値の範囲（設計書 5 章「座標の決まり」、`validate.rs` の `coord_ok` と `size_ok`）にあれば、
`i32` の引き算と `i64` の掛け算がどれもあふれず、結果が整数での比較と一致することを示す。
-/
import Pdf2htmlProofHtml
open Aeneas Aeneas.Std Result

namespace pdf2html_proof_html

/-- 位置の範囲：絶対値が 2^24 以下（`coord_ok`）。 -/
def CoordInRange (x : I32) : Prop := -16777216 ≤ x.val ∧ x.val ≤ 16777216

/-- 右端の範囲：位置（絶対値 2^24 以下）と幅（0 以上 2^24 以下、`size_ok`）の和。 -/
def RightInRange (x : I32) : Prop := -16777216 ≤ x.val ∧ x.val ≤ 33554432

/-- 大きさの範囲：0 以上 2^24 以下（`size_ok`）。 -/
def SizeInRange (x : I32) : Prop := 0 ≤ x.val ∧ x.val ≤ 16777216

/-- 前の字形の右端、次の字形の左端、フォントサイズが範囲の中なら、`space_between` は失敗せず（あふれず）、
隙間 × 100 > フォントサイズ × 15 を整数で比べた結果を返す。 -/
theorem space_between_spec (prev_right next_left font_size : I32)
    (h1 : RightInRange prev_right) (h2 : CoordInRange next_left) (h3 : SizeInRange font_size) :
    space_between prev_right next_left font_size ⦃ r =>
      r = decide ((next_left.val - prev_right.val) * 100 > font_size.val * 15) ⦄ := by
  unfold RightInRange CoordInRange SizeInRange at *
  unfold space_between
  step*

end pdf2html_proof_html
