//! ヘッダー、フッター、ページ番号を除き、段を読み順に並べる（設計書 7 章「段組みと読み順の復元」の 5、6）。
//!
//! 担当：コアの文字の流れ。
//!
//! [`glyph_partition`] は ADR-0006 の証明の候補 3 の対象で、Aeneas が扱える書き方（設計書 4 章「コアの書き方」）で書く。
//! ヘッダーとフッターの判定は、制約をかけない [`reading_order`] の側で行い、[`glyph_partition`] は結果を振り分けるだけにする。

use crate::lines;
use crate::thresholds;
use crate::types::{ColumnLines, Input, Line, PageLayout, ReadingOrder};
use std::collections::{BTreeMap, BTreeSet};

/// 全ページの帯と段から読み順を作る。
///
/// - 入力：検査済みの `input` と、ページの順に並べた [`crate::layout::layout_page`] の出力。
/// - 出力：段を読む順（ページの順、帯は上から下、帯の中では左の段から右の段）に並べた [`ReadingOrder`]。
///   ヘッダー、フッター、ページ番号の行は段から外し、その字形を `furniture` に入れる（手順 6）。
///   行のなくなった段は消す。
///   `columns` の行の字形、`outside`、`furniture` を合わせると、入力の字形の番号 0〜n−1 をちょうど 1 回ずつ含む
///   （[`glyph_partition`] と proptest で確かめる）。
pub fn reading_order(input: &Input, pages: Vec<PageLayout>) -> ReadingOrder {
    let furniture = furniture_keys(input, &pages);
    let mut order = ReadingOrder::default();
    for layout in pages {
        order.outside.extend(layout.outside);
        for band in layout.bands {
            for column in band.columns {
                let mut kept = Vec::with_capacity(column.lines.len());
                for line in column.lines {
                    let remove = match zone_key(input, &line) {
                        Some(key) => key.digits_only || furniture.contains(&key.text),
                        None => false,
                    };
                    if remove {
                        order.furniture.extend_from_slice(&line.glyphs);
                    } else {
                        kept.push(line);
                    }
                }
                if kept.is_empty() {
                    continue;
                }
                // 除いた行の分だけ段の左右の端を求め直す。本文より左に突き出たヘッダーの左端が残ると、
                // 段落の字下げ（設計書 7 章「段組みと読み順の復元」の 9）を誤るため。
                let x_min = kept.iter().map(|l| l.bbox.x).min().unwrap_or(column.x_min);
                let x_max = kept
                    .iter()
                    .map(|l| l.bbox.right())
                    .max()
                    .unwrap_or(column.x_max);
                order.columns.push(ColumnLines {
                    page: layout.page,
                    full_width: band.full_width,
                    x_min,
                    x_max,
                    lines: kept,
                });
            }
        }
    }
    order
}

/// ヘッダーとフッターの範囲にある行の、比べるための文字列。
#[derive(Debug, PartialEq, Eq)]
struct ZoneKey {
    /// 数字の続きを 1 つの記号（`#`）に置き換え、合字を分けた文字列。
    text: Vec<u8>,
    /// 数字（と空白）だけの行か。
    digits_only: bool,
}

/// 行がページの上端か下端からページの高さの 6% の範囲にあれば、比べるための文字列を返す（手順 6）。
/// 範囲にあるかは、行の外接矩形の中心で決める。
fn zone_key(input: &Input, line: &Line) -> Option<ZoneKey> {
    let height = input.pages.get(line.page)?.height;
    let band = thresholds::HEADER_FOOTER_BAND.of(height);
    let (_, cy) = lines::center(&line.bbox);
    let cy = i64::from(cy);
    if cy > band && cy < i64::from(height) - band {
        return None;
    }
    let raw = lines::decompose_ligatures(&lines::line_text(input, line));
    let mut text = Vec::with_capacity(raw.len());
    let mut digits = 0usize;
    let mut others = 0usize;
    for &b in &raw {
        if b.is_ascii_digit() {
            digits += 1;
            if text.last() != Some(&b'#') {
                text.push(b'#');
            }
        } else {
            if b != b' ' {
                others += 1;
            }
            text.push(b);
        }
    }
    Some(ZoneKey {
        text,
        digits_only: digits > 0 && others == 0,
    })
}

/// ヘッダーとフッターとして除く文字列の集合（手順 6 の 2 つ目と 3 つ目の条件）。
///
/// - 半分以上のページ（2 ページ以上）に、同じ文字列で現れる。
/// - 偶数のページだけか奇数のページだけで数えて、その半分以上（2 ページ以上）に同じ文字列で現れる。
fn furniture_keys(input: &Input, pages: &[PageLayout]) -> BTreeSet<Vec<u8>> {
    // 文字列ごとに、現れたページの番号の集合。
    let mut seen: BTreeMap<Vec<u8>, BTreeSet<usize>> = BTreeMap::new();
    for layout in pages {
        for band in &layout.bands {
            for column in &band.columns {
                for line in &column.lines {
                    if let Some(key) = zone_key(input, line) {
                        seen.entry(key.text).or_default().insert(layout.page);
                    }
                }
            }
        }
    }
    // ページの番号は 0 から数えるので、番号が偶数のページは、刷られたページ番号では奇数のページにあたる。
    let total = input.pages.len();
    let index_even_total = total.div_ceil(2);
    let index_odd_total = total / 2;
    let mut out = BTreeSet::new();
    for (text, on) in seen {
        let all = on.len();
        let index_even = on.iter().filter(|&&p| p % 2 == 0).count();
        let index_odd = all - index_even;
        let enough = |n: usize, of: usize| n >= 2 && n.saturating_mul(2) >= of;
        if enough(all, total)
            || enough(index_even, index_even_total)
            || enough(index_odd, index_odd_total)
        {
            out.insert(text);
        }
    }
    out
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
mod tests;
