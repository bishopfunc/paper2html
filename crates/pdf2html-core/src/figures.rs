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

/// 図と表の範囲の中にある字形と、キャプションの行の字形を、読み順から外す。
///
/// - 入力：読み順 `order`（書き換える）、図と表の範囲 `regions`。
/// - 出力：外した字形のうち、キャプションでないもの（範囲の中の字形）の数。
///   キャプションの行は `Region::caption` に移っているので数えない。
///   範囲の中の字形は、除いた字形として数える（設計書 5 章「コアの型」）。
///   字形がなくなった行と段は消す。
///
/// 今は仮の実装で、字形の外接矩形の中心が範囲の中にあれば外す。
pub fn remove_region_glyphs(input: &Input, order: &mut ReadingOrder, regions: &[Region]) -> u64 {
    let mut removed = 0u64;
    for column in &mut order.columns {
        for line in &mut column.lines {
            let before = line.glyphs.len();
            line.glyphs.retain(|&gi| {
                let Some(g) = input.glyphs.get(gi) else {
                    return true;
                };
                let r = g.rect();
                let cx = r.x.saturating_add(r.w / 2);
                let cy = r.y.saturating_add(r.h / 2);
                !regions
                    .iter()
                    .any(|reg| reg.page == line.page && reg.rect.contains_point(cx, cy))
            });
            removed = removed.saturating_add((before - line.glyphs.len()) as u64);
        }
        column.lines.retain(|l| !l.glyphs.is_empty());
    }
    order.columns.retain(|c| !c.lines.is_empty());
    removed
}

/// 範囲の幅と高さ（1/64 pt）から `data-ratio` の値を作る（設計書 5 章「変換の出力」）。0 は 1 にする。
pub fn ratio(rect: &Rect) -> (u32, u32) {
    let w = u32::try_from(rect.w.max(1)).unwrap_or(1);
    let h = u32::try_from(rect.h.max(1)).unwrap_or(1);
    (w, h)
}
