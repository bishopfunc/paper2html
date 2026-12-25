//! 数式の字形の見分け方、別行数式とインライン数式の切り出し、TeX の組み立てと検査（設計書 7 章「数式の TeX 化」、ADR-0004）。
//!
//! 担当：数式。
//!
//! | モジュール | 中身 | 書き方 |
//! |---|---|---|
//! | [`detect`] | 数式の字形の見分け方、別行数式とインライン数式の切り出し | 普通の safe Rust |
//! | [`symbols`] | フォントの種類、補正表、対応表 | 普通の safe Rust |
//! | [`build`] | 字形と Rule を箱に組み上げる（「TeX の組み立て」の 0〜10） | 普通の safe Rust |
//! | [`unify`] | 字形の文字列を、ToUnicode の対応表の種類によらない 1 つの書き方にそろえる | 普通の safe Rust |
//! | [`tex`] | 箱から TeX を書き出す関数と、TeX の検査（「TeX の組み立て」の 11） | Aeneas が扱える書き方（ADR-0006 の証明の候補 4、設計書 15 章 U14） |

pub mod build;
pub mod detect;
pub mod symbols;
pub mod tex;
pub mod unify;

#[cfg(test)]
mod fixture_tests;
#[cfg(test)]
pub(crate) mod normalize;
#[cfg(test)]
mod tests;

pub use tex::{check_tex, push_text_escaped};

use crate::types::{DisplayMath, Input, Line, LineGroup, MathSpan};

/// 数式の組み立ての失敗の理由（設計書 7 章「TeX の組み立て」、13 章「数式の組み立ての失敗」）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MathError {
    /// 入れ子の深さが上限（[`crate::limits::MAX_MATH_DEPTH`]）を超えた。
    TooDeep,
    /// 字形の数が上限（[`crate::limits::MAX_MATH_GLYPHS`]）を超えた。
    TooManyGlyphs,
    /// TeX のバイト数が上限（[`crate::limits::MAX_MATH_TEX_BYTES`]）を超えた。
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
/// - 中央揃えを測る段の左右の端は、渡された行の外接矩形の左右の端とする。
///   短い行しかないページでは端が内側に寄り、中央揃えを誤るので、段の端が分かるときは
///   [`find_display_in_column`] を使う。
///
/// 設計書 7 章「数式の字形の見分け方」「別行数式とインライン数式」の規則で切り出す。
pub fn find_display(input: &Input, lines: &[Line], body_size: i32) -> Vec<DisplayMath> {
    detect::find_display(input, lines, None, body_size)
}

/// [`find_display`] と同じだが、中央揃えを段の左端 `x_min` と右端 `x_max`（[`crate::types::ColumnLines`]）で測る。
/// `x_max` が `x_min` 以下なら、行の外接矩形の左右の端を使う。
pub fn find_display_in_column(
    input: &Input,
    lines: &[Line],
    x_min: i32,
    x_max: i32,
    body_size: i32,
) -> Vec<DisplayMath> {
    detect::find_display(input, lines, Some((x_min, x_max)), body_size)
}

/// 段落の行から、インライン数式の字形の続きを見つける。
///
/// - 入力：検査済みの `input`、段落の行 `group`、本文のフォントサイズ `body_size`。
/// - 出力：インライン数式の列（読み順）。各 `MathSpan::glyphs` は `group` の字形の中の位置ではなく、
///   字形の番号（`Input::glyphs` の中の位置）で、数式どうしで重ならない。数式は行をまたがない。
///
/// 設計書 7 章「数式の字形の見分け方」「別行数式とインライン数式」の規則で見つける。
pub fn find_inline(input: &Input, group: &LineGroup, body_size: i32) -> Vec<MathSpan> {
    detect::find_inline(input, group, body_size)
}

/// 段落の行から、右肩の記号（脚注か所属の記号）の字形の続きを見つける。
///
/// - 入力：検査済みの `input`、段落の行 `group`、本文のフォントサイズ `body_size`。
/// - 出力：記号の続きごとの字形の番号（`Input::glyphs` の中の位置）の列（読み順）。続きは行をまたがない。
///   [`find_inline`] は、ここで見つける字形を数式にしない。
///
/// 設計書 7 章「数式の字形の見分け方」の上付きの但し書きで見つける（7 章「右肩の記号とリンク」）。
pub fn find_marks(input: &Input, group: &LineGroup, body_size: i32) -> Vec<Vec<usize>> {
    detect::find_marks(input, group, body_size)
}

/// 1 つの数式の字形と Rule から TeX を組み立てる。
///
/// - 入力：検査済みの `input`、数式 `span`、別行数式か `display`、本文のフォントサイズ `body_size`。
/// - 出力：[`check_tex`] を通った TeX（UTF-8）か、失敗の理由。失敗した数式は画像にする（ADR-0004）。
///   panic せず、入れ子の深さ、字形の数、TeX の長さの上限を守る（設計書 6 章「上限」）。
///
/// 設計書 7 章「TeX の組み立て」の 0〜10 で箱に組み（[`build`]）、11 で書き出して検査する（[`tex`]）。
pub fn assemble(
    input: &Input,
    span: &MathSpan,
    display: bool,
    body_size: i32,
) -> Result<Vec<u8>, MathError> {
    let tree = build::build(input, span, display, body_size)?;
    let tex = tex::write_tex(&tree).map_err(|e| match e {
        tex::WriteError::TooLong => MathError::TooLong,
        tex::WriteError::Broken => MathError::Rejected,
    })?;
    if !check_tex(&tex) {
        return Err(MathError::Rejected);
    }
    Ok(tex)
}
