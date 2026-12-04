//! ページを帯に分け、帯ごとに段を見つける（設計書 7 章「段組みと読み順の復元」の 3〜5）。
//!
//! 担当：コアの文字の流れ。
//! 今は仮の実装で、ページ全体を 1 つの帯、1 つの段として扱う。

use crate::types::{Band, Column, Input, Line, PageLayout};

/// 1 ページの行を、帯と段に分ける。
///
/// - 入力：検査済みの `input`、ページの番号 `page`、[`crate::lines::build_page_lines`] が作った行と、
///   ページの外にあるとして除いた字形の番号 `outside`。
/// - 出力：帯を上から下、帯の中の段を左から右に並べた [`PageLayout`]。段の中の行は上から下の順。
///   同じ段の中の断片は、手順 5 の条件でつなぎ直したあとの行にする。
///   入力の行の字形は、どれかの段の行にちょうど 1 回ずつ入れ、落とさない（`outside` はそのまま渡す）。
/// - Rule、PathBox、ImageRef は帯を分ける手がかりにだけ使う（手順 4）。
///
/// 設計書 7 章「段組みと読み順の復元」の 3、4、5 で実装する（今は仮の実装）。
pub fn layout_page(
    input: &Input,
    page: usize,
    lines: Vec<Line>,
    outside: Vec<usize>,
) -> PageLayout {
    let width = input.pages.get(page).map_or(0, |p| p.width);
    PageLayout {
        page,
        bands: vec![Band {
            full_width: true,
            columns: vec![Column {
                x_min: 0,
                x_max: width,
                lines,
            }],
        }],
        outside,
    }
}
