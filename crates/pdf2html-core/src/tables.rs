//! 表の範囲と、HTML の表にするかの判定（設計書 7 章「表」）。
//!
//! 担当：図・表・参考文献。
//! 今は仮の実装で、表を 1 つも見つけない。

use crate::types::{Input, ReadingOrder, Region, TableContent};

/// 表の範囲を求める。[`crate::figures::find_figures`] のあと、段落を作る前に呼ぶ。
///
/// - 入力：検査済みの `input`、読み順 `order`、図の範囲 `figures`（重ならないようにするため）、本文のフォントサイズ。
/// - 出力：表の範囲の列（ページの順、ページの中では上から下）。キャプションの行は `Region::caption` に入れる。
///
/// 設計書 7 章「表の範囲」で実装する（今は仮の実装）。
pub fn find_tables(
    _input: &Input,
    _order: &ReadingOrder,
    _figures: &[Region],
    _body_size: i32,
) -> Vec<Region> {
    Vec::new()
}

/// 表の範囲の字形から、HTML の表を作るか、画像にするかを決める。
///
/// - 入力：検査済みの `input`、表の範囲 `region`、本文のフォントサイズ。
/// - 出力：[`TableContent::Cells`] か [`TableContent::Image`]。
///   セルの中身は字形の行（[`crate::types::DraftTableCell::group`]）のまま返し、数式を TeX にして
///   [`crate::types::Inline`] にするのは呼び出し側（`lib.rs` の流れ）が行う。
///   見出しの行は先頭にまとめる。
///   `colspan` は 1 以上で、`columns` 以下にする（設計書 5 章「HTML のエスケープと許可するタグ」）。
///
/// 設計書 7 章「HTML の表にする条件」で実装する（今は仮の実装で、いつも画像にする）。
pub fn build_table(_input: &Input, _region: &Region, _body_size: i32) -> TableContent {
    TableContent::Image
}
