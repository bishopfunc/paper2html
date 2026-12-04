//! 図の範囲とキャプション（設計書 7 章「図と画像の最適化」の「図の範囲」「描く画素数」）。
//!
//! 担当：図・表・参考文献。
//! 今は仮の実装で、図を 1 つも見つけない。

use crate::types::{Input, ReadingOrder, Rect, Region};

/// 図の範囲を求める。段落を作る前に呼ぶ（設計書 7 章「段組みと読み順の復元」の 7）。
///
/// - 入力：検査済みの `input`、読み順 `order`、本文のフォントサイズ `body_size`。
/// - 出力：図の範囲の列（ページの順、ページの中では上から下）。キャプションの行は `Region::caption` に入れる。
///   キャプションの行と範囲の中の字形は、このあと [`remove_region_glyphs`] で読み順から外す。
///   キャプションのない大きな画像も、`number` を `None` にして入れる。
///   描く画素数を元の画素数で頭打ちにする図では `pixel_cap` を入れる（「描く画素数」）。
///
/// 設計書 7 章「図の範囲」「描く画素数」で実装する（今は仮の実装）。
pub fn find_figures(_input: &Input, _order: &ReadingOrder, _body_size: i32) -> Vec<Region> {
    Vec::new()
}

/// 図と表の範囲の中にある字形を、読み順から外す。
///
/// - 入力：読み順 `order`（書き換える）、図と表の範囲 `regions`。
/// - 出力：`regions` と同じ長さの列で、範囲ごとに外した字形の数。
///   字形が 2 つ以上の範囲に入るときは、前の範囲で数える。
///   キャプションの行は、[`find_figures`] と [`crate::tables::find_tables`] が `Region::caption` に移したうえで、
///   この関数が範囲の中の字形と同じく読み順から外す（キャプションの字形は数えない）。
///   呼び出し側は、図と画像にする表の範囲の数だけを、除いた字形として数える（設計書 5 章「コアの型」）。
///   HTML の表にした範囲の字形はセルに入るので、除いた字形に数えない。
///   字形がなくなった行と段は消す。
///
/// 今は仮の実装で、字形の外接矩形の中心が範囲の中にあれば外し、キャプションの行は字形の番号で外す。
pub fn remove_region_glyphs(
    input: &Input,
    order: &mut ReadingOrder,
    regions: &[Region],
) -> Vec<u64> {
    let mut counts = vec![0u64; regions.len()];
    let mut caption_glyphs: Vec<usize> = regions
        .iter()
        .flat_map(|r| r.caption.iter().flat_map(|l| l.glyphs.iter().copied()))
        .collect();
    caption_glyphs.sort_unstable();
    for column in &mut order.columns {
        for line in &mut column.lines {
            let page = line.page;
            line.glyphs.retain(|&gi| {
                if caption_glyphs.binary_search(&gi).is_ok() {
                    return false;
                }
                let Some(g) = input.glyphs.get(gi) else {
                    return true;
                };
                let r = g.rect();
                let cx = r.x.saturating_add(r.w / 2);
                let cy = r.y.saturating_add(r.h / 2);
                match regions
                    .iter()
                    .position(|reg| reg.page == page && reg.rect.contains_point(cx, cy))
                {
                    Some(k) => {
                        if let Some(c) = counts.get_mut(k) {
                            *c = c.saturating_add(1);
                        }
                        false
                    }
                    None => true,
                }
            });
        }
        column.lines.retain(|l| !l.glyphs.is_empty());
    }
    order.columns.retain(|c| !c.lines.is_empty());
    counts
}

/// 範囲の幅と高さ（1/64 pt）から `data-ratio` の値を作る（設計書 5 章「変換の出力」）。0 は 1 にする。
pub fn ratio(rect: &Rect) -> (u32, u32) {
    let w = u32::try_from(rect.w.max(1)).unwrap_or(1);
    let h = u32::try_from(rect.h.max(1)).unwrap_or(1);
    (w, h)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::{one_page_input, push_glyph};
    use crate::types::{ColumnLines, Line, PT};

    #[test]
    fn 範囲ごとに外した字形の数を返しキャプションの字形は数えずに外す() {
        let mut input = one_page_input();
        push_glyph(&mut input, "b", 200 * PT, 100 * PT);
        push_glyph(&mut input, "c", 400 * PT, 100 * PT);
        input.pages[0].glyphs.len = input.glyphs.len();
        let mut order = ReadingOrder {
            columns: vec![ColumnLines {
                lines: vec![Line {
                    glyphs: vec![0, 1, 2],
                    ..Line::default()
                }],
                ..ColumnLines::default()
            }],
            ..ReadingOrder::default()
        };
        let figure = Region {
            rect: Rect {
                x: 190 * PT,
                y: 0,
                w: 20 * PT,
                h: 200 * PT,
            },
            caption: vec![Line {
                glyphs: vec![2],
                ..Line::default()
            }],
            ..Region::default()
        };
        let empty = Region::default();
        let counts = remove_region_glyphs(&input, &mut order, &[figure, empty]);
        assert_eq!(counts, vec![1, 0]);
        assert_eq!(order.columns[0].lines[0].glyphs, vec![0]);
    }
}
