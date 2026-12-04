//! ヘッダー、フッター、ページ番号を除き、段を読み順に並べる（設計書 7 章「段組みと読み順の復元」の 5、6）。
//!
//! 担当：コアの文字の流れ。
//! 今は仮の実装で、ヘッダーとフッターを除かずに、ページ、帯、段の順に並べるだけである。
//!
//! [`glyph_partition`] は ADR-0006 の証明の候補 3 の対象で、Aeneas が扱える書き方（設計書 4 章「コアの書き方」）で書く。

use crate::types::{ColumnLines, Input, PageLayout, ReadingOrder};

/// 全ページの帯と段から読み順を作る。
///
/// - 入力：検査済みの `input` と、ページの順に並べた [`crate::layout::layout_page`] の出力。
/// - 出力：段を読む順（ページの順、帯は上から下、帯の中では左の段から右の段）に並べた [`ReadingOrder`]。
///   ヘッダー、フッター、ページ番号の行は段から外し、その字形を `furniture` に入れる（手順 6）。
///   `columns` の行の字形、`outside`、`furniture` を合わせると、入力の字形の番号 0〜n−1 をちょうど 1 回ずつ含む
///   （[`glyph_partition`] と proptest で確かめる）。
///
/// 設計書 7 章「段組みと読み順の復元」の 5、6 で実装する（今は仮の実装で、手順 6 を行わない）。
pub fn reading_order(_input: &Input, pages: Vec<PageLayout>) -> ReadingOrder {
    let mut order = ReadingOrder::default();
    for layout in pages {
        order.outside.extend(layout.outside);
        for band in layout.bands {
            for column in band.columns {
                order.columns.push(ColumnLines {
                    page: layout.page,
                    full_width: band.full_width,
                    x_min: column.x_min,
                    x_max: column.x_max,
                    lines: column.lines,
                });
            }
        }
    }
    order
}

/// 読み順の字形の番号の列と、除いた字形の番号の列に分ける（ADR-0006 の証明の候補 3）。
///
/// 1 つめは `columns` の行の字形を読み順に並べたもの、2 つめは `outside` と `furniture` をつないだもの。
/// 2 つを合わせると、入力の字形の番号 0〜n−1 をちょうど 1 回ずつ含む（[`reading_order`] の約束）。
pub fn glyph_partition(order: &ReadingOrder) -> (Vec<usize>, Vec<usize>) {
    let mut read = Vec::new();
    let mut ci = 0;
    while ci < order.columns.len() {
        if let Some(column) = order.columns.get(ci) {
            let mut li = 0;
            while li < column.lines.len() {
                if let Some(line) = column.lines.get(li) {
                    read.extend_from_slice(&line.glyphs);
                }
                li += 1;
            }
        }
        ci += 1;
    }
    let mut excluded = Vec::new();
    excluded.extend_from_slice(&order.outside);
    excluded.extend_from_slice(&order.furniture);
    (read, excluded)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::arbitrary_input;
    use crate::{layout, lines};
    use proptest::prelude::*;

    proptest! {
        // ADR-0006 の証明の候補 3、設計書 14 章「読み順と段落」。
        #[test]
        fn 読み順と除いた字形を合わせると入力の字形の番号をちょうど_1_回ずつ含む(input in arbitrary_input()) {
            let mut pages = Vec::new();
            for p in 0..input.pages.len() {
                let (ls, outside) = lines::build_page_lines(&input, p);
                pages.push(layout::layout_page(&input, p, ls, outside));
            }
            let order = reading_order(&input, pages);
            let (read, excluded) = glyph_partition(&order);
            let mut all: Vec<usize> = read.into_iter().chain(excluded).collect();
            all.sort_unstable();
            let expected: Vec<usize> = (0..input.glyphs.len()).collect();
            prop_assert_eq!(all, expected);
        }
    }
}
