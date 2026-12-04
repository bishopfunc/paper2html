//! h5i の Phase 0 の試作：コアの HTML のエスケープ（`pdf2html_core::html::escape_into`）と、整数の座標の比較を、
//! Charon と Aeneas が Lean 4 に写せる書き方で書き直したもの（ADR-0006「Phase 0 の確認」、設計書 15 章 U5）。
//!
//! コアの関数をそのまま写せなかった理由と、書き直した点は ADR-0006「Phase 0 の結果」に書いた。
//! 出力がコアの関数と同じことは、このファイルの末尾の proptest で確かめる。
//! 証明は `proofs/lean/` にあり、`h5i app extract` がこのクレートから写した `proofs/lean/generated/` について述べる。
//!
//! コアの `html` モジュールを同じ書き方に直し、`proofs/h5i-app.toml` の `crate` をコアに向けたら、このクレートは消す
//! （ADR-0006「統合に残したこと」）。
//!
//! 書き方の決まり（設計書 4 章「証明の対象のモジュール」）：
//! - `char::from_u32`、`char::encode_utf8`、`str::as_bytes`、`RangeInclusive::contains` を使わない。
//!   コアの関数を写したとき、この 4 つは Aeneas のライブラリにモデルがなく、中身のない `axiom` になったため。
//!   UTF-8 の組み立ては手で書き、範囲の判定は `a <= x && x <= b` と書く。
//! - ビット演算の代わりに、`/`、`%`、`*`、`+` で書く。Lean の側で `omega` と `scalar_tac` で証明しやすいため。

// 範囲の判定を `contains` で書くと Lean の側で `axiom` になるので、clippy の勧めに従わない（ADR-0006「Phase 0 の結果」）。
#![allow(clippy::manual_range_contains)]

/// 文字として読めないバイト列の代わりに入れる U+FFFD。
const REPLACEMENT: u32 = 0xFFFD;

/// `s[i + k]` が `lo..=hi` の続きのバイトなら、その下位 6 ビット。`s` の外なら `None`。
fn cont_bits(s: &[u8], i: usize, k: usize, lo: u8, hi: u8) -> Option<u32> {
    // `i + k` があふれないように、`i < s.len()` を前提に引き算で比べる。
    if i < s.len() && k < s.len() - i {
        let b = s[i + k];
        if lo <= b && b <= hi {
            Some((b % 64) as u32)
        } else {
            None
        }
    } else {
        None
    }
}

/// `s[i]` から UTF-8 の 1 文字を読む（コアの `decode_char` と同じ規則）。
/// 戻り値は（コードポイント、バイト数）。正しくないバイト列なら（U+FFFD、1）。
/// `i < s.len()` なら、バイト数は 1 以上で、`i + バイト数 ≤ s.len()` になる。
pub fn decode_char(s: &[u8], i: usize) -> (u32, usize) {
    if i >= s.len() {
        return (REPLACEMENT, 1);
    }
    let b0 = s[i];
    if b0 < 0x80 {
        (b0 as u32, 1)
    } else if 0xC2 <= b0 && b0 <= 0xDF {
        match cont_bits(s, i, 1, 0x80, 0xBF) {
            Some(c1) => (((b0 % 32) as u32) * 64 + c1, 2),
            None => (REPLACEMENT, 1),
        }
    } else if 0xE0 <= b0 && b0 <= 0xEF {
        let lo = if b0 == 0xE0 { 0xA0 } else { 0x80 };
        let hi = if b0 == 0xED { 0x9F } else { 0xBF };
        match cont_bits(s, i, 1, lo, hi) {
            Some(c1) => match cont_bits(s, i, 2, 0x80, 0xBF) {
                Some(c2) => (((b0 % 16) as u32) * 4096 + c1 * 64 + c2, 3),
                None => (REPLACEMENT, 1),
            },
            None => (REPLACEMENT, 1),
        }
    } else if 0xF0 <= b0 && b0 <= 0xF4 {
        let lo = if b0 == 0xF0 { 0x90 } else { 0x80 };
        let hi = if b0 == 0xF4 { 0x8F } else { 0xBF };
        match cont_bits(s, i, 1, lo, hi) {
            Some(c1) => match cont_bits(s, i, 2, 0x80, 0xBF) {
                Some(c2) => match cont_bits(s, i, 3, 0x80, 0xBF) {
                    Some(c3) => (((b0 % 8) as u32) * 262144 + c1 * 4096 + c2 * 64 + c3, 4),
                    None => (REPLACEMENT, 1),
                },
                None => (REPLACEMENT, 1),
            },
            None => (REPLACEMENT, 1),
        }
    } else {
        (REPLACEMENT, 1)
    }
}

/// PDF から来た文字列から取り除く文字か（設計書 5 章「HTML のエスケープと許可するタグ」）。
/// NUL と C0 の制御文字（タブと改行を除く）と、文字の向きを変える制御文字。
pub fn is_stripped(cp: u32) -> bool {
    (cp < 0x20 && cp != 0x09 && cp != 0x0A)
        || (0x202A <= cp && cp <= 0x202E)
        || (0x2066 <= cp && cp <= 0x2069)
        || cp == 0x200E
        || cp == 0x200F
        || cp == 0x061C
}

/// Unicode のスカラー値でなければ U+FFFD にする（コアの `push_char` が `char::from_u32` で行うこと）。
pub fn scalar_or_replacement(cp: u32) -> u32 {
    if cp > 0x10FFFF || (0xD800 <= cp && cp <= 0xDFFF) {
        REPLACEMENT
    } else {
        cp
    }
}

/// U+10FFFF 以下のコードポイントを UTF-8 で `out` に足す。
fn push_utf8(out: &mut Vec<u8>, c: u32) {
    if c < 0x80 {
        out.push(c as u8);
    } else if c < 0x800 {
        out.push((0xC0 + c / 64) as u8);
        out.push((0x80 + c % 64) as u8);
    } else if c < 0x10000 {
        out.push((0xE0 + c / 4096) as u8);
        out.push((0x80 + (c / 64) % 64) as u8);
        out.push((0x80 + c % 64) as u8);
    } else {
        out.push((0xF0 + c / 262144) as u8);
        out.push((0x80 + (c / 4096) % 64) as u8);
        out.push((0x80 + (c / 64) % 64) as u8);
        out.push((0x80 + c % 64) as u8);
    }
}

/// コードポイントを UTF-8 で `out` に足す。Unicode のスカラー値でなければ U+FFFD を足す
/// （コアの `push_char` と同じ）。
pub fn push_code_point(out: &mut Vec<u8>, cp: u32) {
    push_utf8(out, scalar_or_replacement(cp));
}

/// 1 文字をエスケープして `out` に足す。`&`、`<`、`>`、`"`、`'` は文字参照にする（設計書 5 章）。
pub fn push_escaped(out: &mut Vec<u8>, cp: u32) {
    if cp == 0x26 {
        out.extend_from_slice(b"&amp;");
    } else if cp == 0x3C {
        out.extend_from_slice(b"&lt;");
    } else if cp == 0x3E {
        out.extend_from_slice(b"&gt;");
    } else if cp == 0x22 {
        out.extend_from_slice(b"&quot;");
    } else if cp == 0x27 {
        out.extend_from_slice(b"&#39;");
    } else {
        push_code_point(out, cp);
    }
}

/// PDF から来た文字列を、HTML のテキストか属性の値として書けるようにエスケープして `out` に足す
/// （コアの `escape_into` と同じ出力。設計書 5 章）。
pub fn escape_into(out: &mut Vec<u8>, s: &[u8]) {
    let mut i = 0;
    while i < s.len() {
        let (cp, len) = decode_char(s, i);
        if !is_stripped(cp) {
            push_escaped(out, cp);
        }
        i += len;
    }
}

/// 抽出 Worker がコアに渡す座標の絶対値の上限（1/64 pt で 2^24。設計書 5 章「座標の決まり」）。
pub const COORD_LIMIT: i32 = 16_777_216;

/// 前の字形の右端と次の字形の左端の隙間が、フォントサイズの 0.15 倍を超えるか
/// （設計書 7 章「段組みと読み順の復元」の手順 2、`thresholds::SPACE_GAP`）。
///
/// 座標は `i32`（1/64 pt）で、コアが受け取る範囲にあることを前提にする。
/// 左端は絶対値が [`COORD_LIMIT`] 以下、フォントサイズは 0 以上 [`COORD_LIMIT`] 以下、
/// 右端は位置と幅の和なので `-COORD_LIMIT` 以上 `2 * COORD_LIMIT` 以下。
/// 差は `i32` で求め、比との積は `i64` で求める（設計書 4 章「コアの全体の決まり」）。
/// Lean の側で、前提の範囲ではどの演算もあふれないことを証明する。
pub fn space_between(prev_right: i32, next_left: i32, font_size: i32) -> bool {
    let gap = next_left - prev_right;
    (gap as i64) * 100 > (font_size as i64) * 15
}

#[cfg(test)]
mod tests {
    use super::*;
    use pdf2html_core::html;
    use pdf2html_core::thresholds::SPACE_GAP;
    use proptest::prelude::*;

    fn escaped(s: &[u8]) -> Vec<u8> {
        let mut out = Vec::new();
        escape_into(&mut out, s);
        out
    }

    fn core_escaped(s: &[u8]) -> Vec<u8> {
        let mut out = Vec::new();
        html::escape_into(&mut out, s);
        out
    }

    #[test]
    fn 特別な文字を文字参照にする() {
        assert_eq!(
            escaped(b"<a href=\"x\">'&'</a>"),
            core_escaped(b"<a href=\"x\">'&'</a>")
        );
        assert_eq!(escaped(b"<b>&\"'"), b"&lt;b&gt;&amp;&quot;&#39;".to_vec());
    }

    #[test]
    fn 制御文字と向きを変える文字を取り除き_壊れたバイト列を置き換える() {
        let input = "a\u{0}b\u{202E}c\u{2066}d\te\n".as_bytes();
        assert_eq!(escaped(input), "abcd\te\n".as_bytes());
        assert_eq!(
            escaped(&[0xFF, b'x', 0xE0, 0x80]),
            "\u{FFFD}x\u{FFFD}\u{FFFD}".as_bytes()
        );
    }

    fn utf8(cp: u32) -> Vec<u8> {
        let mut out = Vec::new();
        push_code_point(&mut out, cp);
        out
    }

    #[test]
    fn utf8_のバイト数が変わる境目のコードポイントを正しく組み立てる() {
        assert_eq!(utf8(0x7F), vec![0x7F]);
        assert_eq!(utf8(0x80), vec![0xC2, 0x80]);
        assert_eq!(utf8(0x7FF), vec![0xDF, 0xBF]);
        assert_eq!(utf8(0x800), vec![0xE0, 0xA0, 0x80]);
        assert_eq!(utf8(0xFFFF), vec![0xEF, 0xBF, 0xBF]);
        assert_eq!(utf8(0x10000), vec![0xF0, 0x90, 0x80, 0x80]);
        assert_eq!(utf8(0x10FFFF), vec![0xF4, 0x8F, 0xBF, 0xBF]);
    }

    #[test]
    fn サロゲートと_u10ffff_を超える値は_ufffd_にする() {
        assert_eq!(utf8(0xD7FF), vec![0xED, 0x9F, 0xBF]);
        assert_eq!(utf8(0xD800), vec![0xEF, 0xBF, 0xBD]);
        assert_eq!(utf8(0xDFFF), vec![0xEF, 0xBF, 0xBD]);
        assert_eq!(utf8(0xE000), vec![0xEE, 0x80, 0x80]);
        assert_eq!(utf8(0x110000), vec![0xEF, 0xBF, 0xBD]);
        assert_eq!(utf8(u32::MAX), vec![0xEF, 0xBF, 0xBD]);
    }

    #[test]
    fn 隙間がフォントサイズの_0_15_倍ちょうどなら空白にせず_超えたら空白にする() {
        assert!(!space_between(0, 15, 100));
        assert!(space_between(0, 16, 100));
    }

    #[test]
    fn 範囲の端の座標でもあふれずに比べる() {
        // 差は -3 × 2^24 で、i32 に収まる。
        assert!(!space_between(2 * COORD_LIMIT, -COORD_LIMIT, 0));
        // 差は 2^25 で、100 を掛けると i32 からあふれるが、i64 で比べる。
        assert!(space_between(-COORD_LIMIT, COORD_LIMIT, COORD_LIMIT));
    }

    proptest! {
        // 証明した関数が、コアの関数の写しであることを確かめる（ADR-0006「Phase 0 の結果」）。
        #[test]
        fn どのバイト列でもコアのエスケープと同じ出力になる(s in proptest::collection::vec(any::<u8>(), 0..64)) {
            prop_assert_eq!(escaped(&s), core_escaped(&s));
        }

        #[test]
        fn どの文字列でもコアのエスケープと同じ出力になる(s in any::<String>()) {
            prop_assert_eq!(escaped(s.as_bytes()), core_escaped(s.as_bytes()));
        }

        #[test]
        fn 出力に山括弧と引用符が現れない(s in proptest::collection::vec(any::<u8>(), 0..64)) {
            let out = escaped(&s);
            prop_assert!(!out.iter().any(|b| matches!(b, b'<' | b'>' | b'"' | b'\'')));
        }

        #[test]
        fn 空白の判定がコアのしきい値と同じになる(
            prev_right in -COORD_LIMIT..=2 * COORD_LIMIT,
            next_left in -COORD_LIMIT..=COORD_LIMIT,
            font_size in 0..=COORD_LIMIT,
        ) {
            let gap = i64::from(next_left) - i64::from(prev_right);
            prop_assert_eq!(
                space_between(prev_right, next_left, font_size),
                !SPACE_GAP.le(gap, i64::from(font_size))
            );
        }
    }
}
