//! 数式の字形の見分け方、別行数式とインライン数式の切り出し、TeX の組み立てと検査（設計書 7 章「数式の TeX 化」、ADR-0004）。
//!
//! 担当：数式。
//! 今は仮の実装で、数式を 1 つも見つけず、[`assemble`] は字形の文字列を `\text{…}` に包むだけである。
//! [`check_tex`] は ADR-0006 の証明の候補 4 の対象で、Aeneas が扱える書き方（設計書 4 章「コアの書き方」）で書く。

use crate::limits;
use crate::types::{DisplayMath, Input, Line, LineGroup, MathSpan};

/// 数式の組み立ての失敗の理由（設計書 7 章「TeX の組み立て」、13 章「数式の組み立ての失敗」）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MathError {
    /// 入れ子の深さが上限（[`limits::MAX_MATH_DEPTH`]）を超えた。
    TooDeep,
    /// 字形の数が上限（[`limits::MAX_MATH_GLYPHS`]）を超えた。
    TooManyGlyphs,
    /// TeX のバイト数が上限（[`limits::MAX_MATH_TEX_BYTES`]）を超えた。
    TooLong,
    /// まだ扱わない形（行列、`cases`、補正表にない大きな記号など）。
    Unsupported,
    /// 組み立てた TeX が [`check_tex`] を通らなかった。
    Rejected,
}

/// 1 つの段の行から、別行数式を切り出す。段落にまとめる前に呼ぶ（設計書 7 章「段組みと読み順の復元」の 8）。
///
/// - 入力：検査済みの `input`、1 つの段の行 `lines`（上から下の順）、本文のフォントサイズ `body_size`。
/// - 出力：別行数式の列（上から下の順）。`DisplayMath::lines` は `lines` の中の位置で、
///   別行数式どうしで重ならない。式の番号は `MathSpan::number` に入れ、TeX には入れない。
///   数式の Rule（分数の横線など）は `MathSpan::rules` に入れる。
///
/// 設計書 7 章「数式の字形の見分け方」「別行数式とインライン数式」で実装する（今は仮の実装）。
pub fn find_display(_input: &Input, _lines: &[Line], _body_size: i32) -> Vec<DisplayMath> {
    Vec::new()
}

/// 段落の行から、インライン数式の字形の続きを見つける。
///
/// - 入力：検査済みの `input`、段落の行 `group`、本文のフォントサイズ `body_size`。
/// - 出力：インライン数式の列（読み順）。各 `MathSpan::glyphs` は `group` の字形の中の位置ではなく、
///   字形の番号（`Input::glyphs` の中の位置）で、数式どうしで重ならない。
///
/// 設計書 7 章「数式の字形の見分け方」「別行数式とインライン数式」で実装する（今は仮の実装）。
pub fn find_inline(_input: &Input, _group: &LineGroup, _body_size: i32) -> Vec<MathSpan> {
    Vec::new()
}

/// 1 つの数式の字形と Rule から TeX を組み立てる。
///
/// - 入力：検査済みの `input`、数式 `span`、別行数式か `display`、本文のフォントサイズ `body_size`。
/// - 出力：[`check_tex`] を通った TeX（UTF-8）か、失敗の理由。失敗した数式は画像にする（ADR-0004）。
///   panic せず、入れ子の深さ、字形の数、TeX の長さの上限を守る（設計書 6 章「上限」）。
///
/// 設計書 7 章「TeX の組み立て」で実装する（今は仮の実装で、字形の文字列を `\text{…}` に包む）。
pub fn assemble(
    input: &Input,
    span: &MathSpan,
    _display: bool,
    _body_size: i32,
) -> Result<Vec<u8>, MathError> {
    if span.glyphs.len() > limits::MAX_MATH_GLYPHS {
        return Err(MathError::TooManyGlyphs);
    }
    let mut tex = Vec::new();
    tex.extend_from_slice(b"\\text{");
    for &gi in &span.glyphs {
        push_text_escaped(&mut tex, input.glyph_text(gi));
    }
    tex.push(b'}');
    if tex.len() > limits::MAX_MATH_TEX_BYTES {
        return Err(MathError::TooLong);
    }
    if !check_tex(&tex) {
        return Err(MathError::Rejected);
    }
    Ok(tex)
}

/// `\text{…}` の中に入れる文字列を、TeX の特別な文字をコマンドにして足す（設計書 7 章「TeX の組み立て」）。
pub fn push_text_escaped(out: &mut Vec<u8>, text: &[u8]) {
    for &b in text {
        match b {
            b'\\' => out.extend_from_slice(b"\\textbackslash{}"),
            b'^' => out.extend_from_slice(b"\\textasciicircum{}"),
            b'~' => out.extend_from_slice(b"\\textasciitilde{}"),
            b'{' | b'}' | b'$' | b'&' | b'#' | b'_' | b'%' => {
                out.push(b'\\');
                out.push(b);
            }
            _ => out.push(b),
        }
    }
}

/// 仮の許可リスト。数式の担当が ADR-0004 と設計書 7 章「TeX の組み立て」の 11 の一覧に置き換える。
const ALLOWED_COMMANDS: &[&[u8]] = &[
    b"text",
    b"textbackslash",
    b"textasciicircum",
    b"textasciitilde",
];

/// 1 文字のコマンド（`\{` など）で許すもの。
const ALLOWED_SYMBOL_COMMANDS: &[u8] = b"{}$&#_%";

fn command_allowed(name: &[u8]) -> bool {
    let mut i = 0;
    let mut found = false;
    while i < ALLOWED_COMMANDS.len() {
        if ALLOWED_COMMANDS.get(i).copied() == Some(name) {
            found = true;
        }
        i += 1;
    }
    found
}

/// TeX の波括弧が釣り合い、使うコマンドがすべて許可リストにあるか（ADR-0006 の証明の候補 4）。
///
/// 設計書 7 章「TeX の組み立て」の 11 で実装する（今は仮の実装で、許可リストは `\text` と特別な文字だけ）。
pub fn check_tex(tex: &[u8]) -> bool {
    let mut depth: usize = 0;
    let mut ok = true;
    let mut i = 0;
    while i < tex.len() && ok {
        let b = tex.get(i).copied().unwrap_or(0);
        if b == b'\\' {
            let start = i + 1;
            let mut end = start;
            while end < tex.len() && tex.get(end).is_some_and(|c| c.is_ascii_alphabetic()) {
                end += 1;
            }
            if end > start {
                ok = command_allowed(tex.get(start..end).unwrap_or(&[]));
                i = end;
            } else {
                ok = tex
                    .get(start)
                    .is_some_and(|c| ALLOWED_SYMBOL_COMMANDS.contains(c));
                i = start + 1;
            }
        } else {
            if b == b'{' {
                depth += 1;
            } else if b == b'}' {
                if depth == 0 {
                    ok = false;
                } else {
                    depth -= 1;
                }
            }
            i += 1;
        }
    }
    ok && depth == 0
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::one_page_input;
    use proptest::prelude::*;

    #[test]
    fn 仮の組み立ては特別な文字をコマンドにして_text_に包む() {
        let mut input = one_page_input();
        input.glyphs.clear();
        input.text.clear();
        crate::test_support::push_glyph(&mut input, "a", 0, 0);
        crate::test_support::push_glyph(&mut input, "\\", 0, 0);
        crate::test_support::push_glyph(&mut input, "{", 0, 0);
        let span = MathSpan {
            glyphs: vec![0, 1, 2],
            ..MathSpan::default()
        };
        assert_eq!(
            assemble(&input, &span, false, 640),
            Ok(b"\\text{a\\textbackslash{}\\{}".to_vec())
        );
    }

    #[test]
    fn 釣り合わない波括弧を拒む() {
        assert!(!check_tex(b"\\text{a"));
        assert!(!check_tex(b"}"));
    }

    #[test]
    fn 許可リストにないコマンドを拒む() {
        assert!(!check_tex(b"\\href{x}"));
    }

    proptest! {
        // ADR-0006 の証明の候補 4：組み立てた TeX は検査を通る。
        #[test]
        fn どんな文字列を包んでも_check_tex_を通る(s in ".{0,40}") {
            let mut tex = b"\\text{".to_vec();
            push_text_escaped(&mut tex, s.as_bytes());
            tex.push(b'}');
            prop_assert!(check_tex(&tex));
        }
    }
}
