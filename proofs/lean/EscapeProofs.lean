/-
HTML のエスケープ `escape_into` の証明（ADR-0006 の性質 1 の小さな版、「Phase 0 の確認」の試作 1、設計書 15 章 U5）。
示すこと：どんなバイト列 `s`（PDF から来た文字列、正しくない UTF-8 も含む）でも、`escape_into` は失敗せず
（添字が範囲の外に出ず、整数があふれず）、`out` の後ろに足すバイトに `"`、`'`、`<`、`>` が 1 つも現れない。
`<` が現れなければタグは始まらず、`"` と `'` が現れなければ属性の値を閉じられないので、
PDF から来た文字列はタグにも属性にもならない（設計書 5 章「HTML のエスケープと許可するタグ」）。
-/
import Pdf2htmlProofHtml
open Aeneas Aeneas.Std Result Aeneas.Std.WP

namespace pdf2html_proof_html

/-- HTML の構造を変えうるバイト：`"`（34）、`'`（39）、`<`（60）、`>`（62）。 -/
def Unsafe (b : Nat) : Prop := b = 34 ∨ b = 39 ∨ b = 60 ∨ b = 62

/-- バイト列に `Unsafe` なバイトが 1 つもない。 -/
def Safe (l : List U8) : Prop := ∀ b ∈ l, ¬ Unsafe b.val

/-- 続きのバイトを読めたら、値は 6 ビットに収まり、読んだ位置は `s` の中にある。 -/
@[step]
theorem cont_bits_spec (s : Slice U8) (i k : Usize) (lo hi : U8) :
    cont_bits s i k lo hi ⦃ o => ∀ c, o = some c → c.val < 64 ∧ i.val + k.val < s.length ⦄ := by
  unfold cont_bits
  step*

/-- 1 文字のバイト数は 1 以上で、`s` の外に出ない（ループが進み、`i + len` があふれないことの根拠）。 -/
@[step]
theorem decode_char_spec (s : Slice U8) (i : Usize) (h : i.val < s.length) :
    decode_char s i ⦃ r => 1 ≤ r.2.val ∧ i.val + r.2.val ≤ s.length ⦄ := by
  unfold decode_char
  step*
  all_goals (split <;> split <;> step*)

/-- 取り除く文字の判定は失敗しない。 -/
@[step]
theorem is_stripped_spec (cp : U32) : is_stripped cp ⦃ _ => True ⦄ := by
  unfold is_stripped
  step*

theorem replacement_val : REPLACEMENT.val = 65533 := by
  unfold REPLACEMENT; rfl

/-- 結果は元のコードポイントか U+FFFD で、どちらも U+10FFFF 以下。 -/
@[step]
theorem scalar_or_replacement_spec (cp : U32) :
    scalar_or_replacement cp ⦃ c => (c.val = cp.val ∨ c.val = 65533) ∧ c.val ≤ 1114111 ⦄ := by
  unfold scalar_or_replacement
  split <;> (try split) <;> (try split) <;> simp_all [replacement_val] <;> scalar_tac

/-- `r` は `out` の後ろにバイトを足したもので、足したバイトはどれも危険でなく、`n` バイト以下。 -/
def Appended (out r : alloc.vec.Vec U8) (n : Nat) : Prop :=
  r.val = out.val ++ r.val.drop out.length ∧ Safe (r.val.drop out.length) ∧ r.length ≤ out.length + n

theorem Appended.mono {out r : alloc.vec.Vec U8} {n m : Nat} (h : n ≤ m) (ha : Appended out r n) :
    Appended out r m := by
  obtain ⟨h1, h2, h3⟩ := ha
  exact ⟨h1, h2, by omega⟩

theorem Appended.of_eq {out r : alloc.vec.Vec U8} {t : List U8} {n : Nat}
    (he : r.val = out.val ++ t) (hs : Safe t) (hl : t.length ≤ n) : Appended out r n := by
  have hd : r.val.drop out.length = t := by
    simp [he, alloc.vec.Vec.length]
  refine ⟨by rw [hd, he], by rw [hd]; exact hs, ?_⟩
  have := congrArg List.length he
  simp [alloc.vec.Vec.length] at this ⊢
  omega

/-- U+10FFFF 以下で `Unsafe` でないコードポイントの UTF-8 には、`Unsafe` なバイトが現れない。
ASCII ならそのバイト自身で、それ以外はどのバイトも 128 以上になる。 -/
@[step]
theorem push_utf8_spec (out : alloc.vec.Vec U8) (c : U32)
    (hlen : out.length + 4 ≤ Usize.max) (hc : ¬ Unsafe c.val) (hmax : c.val ≤ 1114111) :
    push_utf8 out c ⦃ r => Appended out r 4 ⦄ := by
  unfold push_utf8
  unfold Unsafe at hc
  step*
  all_goals (simp_all [Appended, Safe, Unsafe, UScalar.cast_val_eq, alloc.vec.Vec.length] <;> omega)

/-- `extend_from_slice` はバイト列を後ろに足す（Aeneas のライブラリに仕様がないので、定義から示す）。 -/
@[step]
theorem extend_u8_spec (out : alloc.vec.Vec U8) (s : Slice U8)
    (h : out.length + s.length ≤ Usize.max) :
    alloc.vec.Vec.extend_from_slice core.clone.CloneU8 out s ⦃ r => r.val = out.val ++ s.val ⦄ := by
  obtain ⟨s', hc, hs⟩ := spec_imp_exists
    (Slice.clone_spec (clone := core.clone.CloneU8.clone) (s := s) (by intro x _; rfl))
  unfold alloc.vec.Vec.extend_from_slice
  rw [dif_pos h]
  split
  · next heq =>
    rw [hc, Result.match.ok] at heq
    cases heq
    simp_all
  · next heq => rw [hc, Result.match.ok] at heq; cases heq
  · next heq => rw [hc, Result.match.ok] at heq; cases heq

@[step]
theorem push_code_point_spec (out : alloc.vec.Vec U8) (cp : U32)
    (hlen : out.length + 4 ≤ Usize.max) (hcp : ¬ Unsafe cp.val) :
    push_code_point out cp ⦃ r => Appended out r 4 ⦄ := by
  unfold push_code_point
  step*
  unfold Unsafe at *
  omega

/-- 特別な文字は文字参照（`&amp;` など、`Unsafe` なバイトを含まない）になり、ほかの文字はそのまま UTF-8 になる。 -/
@[step]
theorem push_escaped_spec (out : alloc.vec.Vec U8) (cp : U32)
    (hlen : out.length + 6 ≤ Usize.max) :
    push_escaped out cp ⦃ r => Appended out r 6 ⦄ := by
  unfold push_escaped
  step*
  all_goals first
    | (exact Appended.of_eq r_post (by simp [s_post, Safe, Unsafe, Array.to_slice, Array.make])
        (by simp [s_post, Array.to_slice, Array.make]))
    | (unfold Unsafe; scalar_tac)
    | (exact Appended.mono (by omega) r_post)

theorem Safe.append {a b : List U8} (ha : Safe a) (hb : Safe b) : Safe (a ++ b) := by
  intro x hx
  rcases List.mem_append.mp hx with h | h
  · exact ha x h
  · exact hb x h

/-- ループの不変条件：読んだ位置は `s` の中、足したバイトは `Safe`、残りを読んでも `Vec` の長さの上限を超えない。 -/
theorem escape_into_loop_spec (o : alloc.vec.Vec U8) (s : Slice U8) (i : Usize)
    (hi : i.val ≤ s.length) (hb : o.length + 6 * (s.length - i.val) ≤ Usize.max) :
    escape_into_loop o s i ⦃ r => ∃ t, r.val = o.val ++ t ∧ Safe t ⦄ := by
  unfold escape_into_loop
  apply loop.spec_decr_nat (measure := fun (p : alloc.vec.Vec U8 × Usize) => s.length - p.2.val)
    (inv := fun p => p.2.val ≤ s.length ∧ (∃ t, p.1.val = o.val ++ t ∧ Safe t) ∧
      p.1.length + 6 * (s.length - p.2.val) ≤ Usize.max)
  · rintro ⟨o', j⟩ ⟨hj, ⟨t, ht, hs⟩, hl⟩
    simp only at hj ht hl
    unfold escape_into_loop.body
    step*
    split <;> step*
    · exact ⟨by omega, ⟨t, ht, hs⟩, by omega, by omega⟩
    · obtain ⟨h1, h2, h3⟩ := out1_post
      refine ⟨by omega, ⟨t ++ out1.val.drop o'.length, ?_, hs.append h2⟩, by omega, by omega⟩
      rw [h1, ht, List.append_assoc]
      simp [alloc.vec.Vec.length, ht]
  · exact ⟨hi, ⟨[], by simp, by simp [Safe]⟩, hb⟩

/-- 性質 1 の小さな版。出力の長さが `Usize` に収まる（入力の 6 倍まで）なら、
`escape_into` は失敗せず、`out` の後ろに足すバイトはどれも `"`、`'`、`<`、`>` でない。 -/
theorem escape_into_safe (out : alloc.vec.Vec U8) (s : Slice U8)
    (hb : out.length + 6 * s.length ≤ Usize.max) :
    escape_into out s ⦃ r => ∃ t, r.val = out.val ++ t ∧ Safe t ⦄ := by
  unfold escape_into
  exact escape_into_loop_spec out s 0#usize (by simp) (by simpa using hb)

end pdf2html_proof_html
