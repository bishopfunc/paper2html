//! 表の範囲と、HTML の表にするかの判定（設計書 7 章「表」）。
//!
//! 担当：図・表・参考文献。
//! キャプションと仕切りの行は [`crate::figures`] と共有する。

use crate::figures::{
    CaptionKind, Direction, PageCtx, center_in, center_x, center_y, glyph_in, in_range, overlaps,
    union_of,
};
use crate::lines;
use crate::thresholds;
use crate::types::{
    Coord, DraftTableCell, DraftTableRow, Input, LineGroup, ReadingOrder, Rect, Region,
    TableContent,
};
use std::collections::BTreeSet;

/// 表の範囲を求める。[`crate::figures::find_figures`] のあと、段落を作る前に呼ぶ。
///
/// - 入力：検査済みの `input`、読み順 `order`、図の範囲 `figures`（重ならないようにするため）、本文のフォントサイズ。
/// - 出力：表の範囲の列（ページの順、ページの中では上から下）。キャプションの行は `Region::caption` に入れる。
pub fn find_tables(
    input: &Input,
    order: &ReadingOrder,
    figures: &[Region],
    body_size: i32,
) -> Vec<Region> {
    let mut out = Vec::new();
    for page in 0..input.pages.len() {
        let ctx = PageCtx::new(input, order, page, body_size);
        let mut avoid: Vec<Rect> = figures
            .iter()
            .filter(|f| f.page == page)
            .map(|f| f.rect)
            .collect();
        let mut regions: Vec<Region> = Vec::new();
        for (ci, cap) in ctx.captions.iter().enumerate() {
            if cap.kind != CaptionKind::Table {
                continue;
            }
            let rect = rule_rect(input, &ctx, ci, Direction::Below, &avoid)
                .or_else(|| rule_rect(input, &ctx, ci, Direction::Above, &avoid))
                .or_else(|| line_rect(&ctx, ci, Direction::Below, &avoid))
                .or_else(|| line_rect(&ctx, ci, Direction::Above, &avoid));
            let Some(rect) = rect else { continue };
            // 図や先に求めた表と重なる範囲は表にしない（同じ字形を 2 つの範囲に入れないため）。
            // 先に求めた表も avoid に入れ、あとの表の探索でその Rule と行を使わないようにする。
            if avoid.iter().any(|a| overlaps(a, &rect)) {
                continue;
            }
            avoid.push(rect);
            regions.push(Region {
                page,
                rect,
                number: Some(cap.number.clone()),
                caption: cap
                    .lines
                    .iter()
                    .filter_map(|&li| ctx.line(li).cloned())
                    .collect(),
                pixel_cap: None,
            });
        }
        regions.sort_by_key(|r| (r.rect.y, r.rect.x));
        out.extend(regions);
    }
    out
}

/// Rule だけで求めた表の範囲（図の範囲に表の罫線を取り込まないために使う。設計書 7 章「図の範囲」）。
pub(crate) fn rule_table_rects(input: &Input, ctx: &PageCtx<'_>) -> Vec<Rect> {
    ctx.captions
        .iter()
        .enumerate()
        .filter(|(_, c)| c.kind == CaptionKind::Table)
        .filter_map(|(ci, _)| {
            rule_rect(input, ctx, ci, Direction::Below, &[])
                .or_else(|| rule_rect(input, ctx, ci, Direction::Above, &[]))
        })
        .collect()
}

/// 水平の Rule（幅が高さより大きい）か。
fn horizontal(r: &Rect) -> bool {
    r.w > r.h
}

/// キャプション `ci` から `dir` の向きに、仕切りの行を越えずにつなげる水平の Rule のうち、
/// 最も幅の広い Rule の 80% 以上に広がるものが 2 本以上あれば、それらを覆う矩形を返す（設計書 7 章「表の範囲」）。
fn rule_rect(
    input: &Input,
    ctx: &PageCtx<'_>,
    ci: usize,
    dir: Direction,
    avoid: &[Rect],
) -> Option<Rect> {
    let cap = ctx.captions.get(ci)?;
    let (lo, hi) = ctx.search_range(ci, dir)?;
    let info = input.pages.get(ctx.page)?;
    let rules: Vec<Rect> = input
        .rules
        .get(info.rules.range())?
        .iter()
        .map(|r| r.rect)
        .filter(horizontal)
        .filter(|r| !ctx.in_header_footer(r))
        .filter(|r| in_range(center_x(r), cap.span_left, cap.span_right))
        .filter(|r| {
            let cy = center_y(r);
            cy > lo && cy < hi
        })
        .filter(|r| !avoid.iter().any(|a| center_in(r, a)))
        .collect();
    let widest = rules.iter().map(|r| r.w).max()?;
    let wide: Vec<Rect> = rules
        .into_iter()
        .filter(|r| thresholds::TABLE_WIDE_RULE.ge(i64::from(r.w), i64::from(widest)))
        .collect();
    if wide.len() < 2 {
        return None;
    }
    union_of(wide.into_iter())
}

/// 横長の Rule がないとき：キャプションから `dir` の向きに、仕切りの行の手前までの行を覆う矩形。
fn line_rect(ctx: &PageCtx<'_>, ci: usize, dir: Direction, avoid: &[Rect]) -> Option<Rect> {
    let cap = ctx.captions.get(ci)?;
    let (lo, hi) = ctx.search_range(ci, dir)?;
    union_of(
        ctx.lines
            .iter()
            .filter(|l| !l.barrier && l.caption.is_none())
            .map(|l| l.line.bbox)
            .filter(|b| in_range(center_x(b), cap.span_left, cap.span_right))
            .filter(|b| {
                let cy = center_y(b);
                cy > lo && cy < hi
            })
            .filter(|b| !avoid.iter().any(|a| center_in(b, a))),
    )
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
/// 範囲の中の字形は、[`crate::figures::remove_region_glyphs`] と同じく、外接矩形の中心が範囲にある字形とする。
pub fn build_table(input: &Input, region: &Region, _body_size: i32) -> TableContent {
    let Some(info) = input.pages.get(region.page) else {
        return TableContent::Image;
    };
    let mut caption: Vec<usize> = region
        .caption
        .iter()
        .flat_map(|l| l.glyphs.iter().copied())
        .collect();
    caption.sort_unstable();
    let mut glyphs: Vec<usize> = info
        .glyphs
        .range()
        .filter(|gi| caption.binary_search(gi).is_err())
        .filter(|&gi| {
            input
                .glyphs
                .get(gi)
                .is_some_and(|g| glyph_in(&g.rect(), &region.rect))
        })
        .collect();
    glyphs.sort_by_key(|&gi| input.glyphs.get(gi).map(|g| (g.x, g.y)));

    let rows = group_rows(input, &glyphs);
    if rows.len() < 2 {
        return TableContent::Image;
    }
    let spans: Vec<Vec<Span>> = rows.iter().map(|r| row_spans(input, r)).collect();
    let boundaries = column_boundaries(&spans);
    let Ok(columns) = u32::try_from(boundaries.len().saturating_add(1)) else {
        return TableContent::Image;
    };
    if columns < 2 {
        return TableContent::Image;
    }
    let mids: Vec<i64> = boundaries
        .iter()
        .map(|(a, b)| (i64::from(*a) + i64::from(*b)) / 2)
        .collect();
    // 列 k の区間は、k − 1 番目の列の境の右端から k 番目の列の境の左端まで。
    let intervals: Vec<(Coord, Coord)> = (0..=boundaries.len())
        .map(|k| {
            let lo = k
                .checked_sub(1)
                .and_then(|p| boundaries.get(p))
                .map_or(Coord::MIN, |b| b.1);
            let hi = boundaries.get(k).map_or(Coord::MAX, |b| b.0);
            (lo, hi)
        })
        .collect();
    // スパンが重なる最初と最後の列。どの列の区間にも重ならなければ、中心から列の境の中点で決める。
    // 列の区間は左から並び重ならないので、二分探索で求める。
    let columns_of = |s: &Span| {
        let first = intervals.partition_point(|&(_, hi)| hi <= s.left);
        let last = intervals.partition_point(|&(lo, _)| lo < s.right);
        if first < last {
            (first, last - 1)
        } else {
            let c = (i64::from(s.left) + i64::from(s.right)) / 2;
            let k = mids.partition_point(|&m| m < c);
            (k, k)
        }
    };
    let header_band = header_band(input, region);

    let mut out: Vec<DraftTableRow> = Vec::with_capacity(rows.len());
    for (row, row_spans) in rows.iter().zip(&spans) {
        let mut cells = Vec::new();
        let mut next = 0usize;
        for s in row_spans {
            let (first, last) = columns_of(s);
            if first < next {
                // 同じ行の 2 つのスパンが同じ列にかかる。字形の入るセルが 1 つに決まらない。
                return TableContent::Image;
            }
            while next < first {
                cells.push(empty_cell(region.page));
                next += 1;
            }
            let Ok(colspan) = u32::try_from(last - first + 1) else {
                return TableContent::Image;
            };
            cells.push(DraftTableCell {
                colspan,
                group: LineGroup {
                    page: region.page,
                    lines: lines::make_line(input, region.page, s.glyphs.clone())
                        .into_iter()
                        .collect(),
                },
            });
            next = last + 1;
        }
        while next < boundaries.len() + 1 {
            cells.push(empty_cell(region.page));
            next += 1;
        }
        let header = header_band.is_some_and(|(top, bottom)| {
            let base = row.baseline;
            base > top && base < bottom
        });
        out.push(DraftTableRow { header, cells });
    }
    // すべての行が見出しになるのは、`\toprule` と `\bottomrule` だけの表のように、最初の 2 本の罫線が
    // 本文の行も囲むときなので、見出しの行を作らない（設計書 7 章「HTML の表にする条件」の 4）。
    if out.iter().all(|r| r.header) {
        for r in &mut out {
            r.header = false;
        }
    }
    // 見出しの行を先頭にまとめる（安定な並べ替え）。
    out.sort_by_key(|r| !r.header);
    TableContent::Cells { columns, rows: out }
}

fn empty_cell(page: usize) -> DraftTableCell {
    DraftTableCell {
        colspan: 1,
        group: LineGroup {
            page,
            lines: Vec::new(),
        },
    }
}

/// 表の 1 行（縦の範囲の重なりだけでまとめた字形）。
struct Row {
    /// x の順の字形。
    glyphs: Vec<usize>,
    /// 基準の字形（最もフォントサイズの大きい字形、同じなら最初）。
    reference: usize,
    /// 基準の字形のベースライン。
    baseline: Coord,
}

/// 字形を、基準の字形との縦の範囲の重なりだけで行にまとめる（「HTML の表にする条件」の 1）。
/// 当てはまる行が 2 つ以上あれば、重なりの最も大きい行に足す。行は上から下に並べる。
///
/// 重なりうる行は、基準の字形の縦の中心との差がこれまでの字形の高さの最大以内の行だけなので、
/// 行を基準の字形の縦の中心で引ける集合に入れ、その範囲だけを調べる（大きな範囲で行の数の 2 乗にしないため）。
fn group_rows(input: &Input, glyphs: &[usize]) -> Vec<Row> {
    let mut rows: Vec<Row> = Vec::new();
    let mut index: BTreeSet<(Coord, usize)> = BTreeSet::new();
    let mut max_h: Coord = 0;
    for &gi in glyphs {
        let Some(g) = input.glyphs.get(gi) else {
            continue;
        };
        let gr = g.rect();
        max_h = max_h.max(gr.h);
        let cy = center_y(&gr);
        let window =
            index.range((cy.saturating_sub(max_h), 0)..=(cy.saturating_add(max_h), usize::MAX));
        let mut best: Option<(usize, i64)> = None;
        for &(_, k) in window {
            let Some(row) = rows.get(k) else {
                continue;
            };
            let Some(r) = input.glyphs.get(row.reference) else {
                continue;
            };
            let rr = r.rect();
            let overlap = i64::from(gr.bottom().min(rr.bottom())) - i64::from(gr.y.max(rr.y));
            let shorter = i64::from(gr.h.min(rr.h));
            if overlap > 0
                && thresholds::LINE_VERTICAL_OVERLAP.ge(overlap, shorter)
                && best.is_none_or(|(_, o)| overlap > o)
            {
                best = Some((k, overlap));
            }
        }
        match best.and_then(|(k, _)| rows.get_mut(k).map(|row| (k, row))) {
            Some((k, row)) => {
                row.glyphs.push(gi);
                let old = input.glyphs.get(row.reference).copied();
                if old.is_some_and(|r| g.size > r.size) {
                    if let Some(r) = old {
                        index.remove(&(center_y(&r.rect()), k));
                    }
                    index.insert((cy, k));
                    row.reference = gi;
                    row.baseline = g.y;
                }
            }
            None => {
                index.insert((cy, rows.len()));
                rows.push(Row {
                    glyphs: vec![gi],
                    reference: gi,
                    baseline: g.y,
                });
            }
        }
    }
    rows.sort_by_key(|r| r.baseline);
    rows
}

/// 隙間がフォントサイズの 1.0 倍以下で続く字形のまとまり（スパン）。
struct Span {
    left: Coord,
    right: Coord,
    glyphs: Vec<usize>,
}

/// 行の字形をスパンに分ける（「HTML の表にする条件」の 3）。
fn row_spans(input: &Input, row: &Row) -> Vec<Span> {
    let mut spans: Vec<Span> = Vec::new();
    for &gi in &row.glyphs {
        let Some(g) = input.glyphs.get(gi) else {
            continue;
        };
        let right = g.x.saturating_add(g.w);
        match spans.last_mut() {
            Some(s)
                if thresholds::TABLE_COLUMN_GAP
                    .le(i64::from(g.x) - i64::from(s.right), i64::from(g.size)) =>
            {
                s.right = s.right.max(right);
                s.glyphs.push(gi);
            }
            _ => spans.push(Span {
                left: g.x,
                right,
                glyphs: vec![gi],
            }),
        }
    }
    spans
}

/// 8 割以上の行で隙間になっている x の区間を、列の境として左から返す（「HTML の表にする条件」の 2）。
/// 行の最初のスパンより左と最後のスパンより右も、その行の隙間として数える。
/// すべての行の左端の最小より左と、右端の最大より右は列の境にしない。
///
/// 1 行の中のスパンは互いに重ならないので、ある x を覆うスパンの数は、その x を覆う行の数に等しい。
/// スパンの左端と右端を左から走査して覆う数を数える（スパンの数の 2 乗にしないため）。
fn column_boundaries(rows: &[Vec<Span>]) -> Vec<(Coord, Coord)> {
    let all = rows.iter().flatten();
    let (Some(min_left), Some(max_right)) = (
        all.clone().map(|s| s.left).min(),
        all.clone().map(|s| s.right).max(),
    ) else {
        return Vec::new();
    };
    // （位置、増減）。同じ位置では右端（−1）と左端（+1）の順は問わない（区間は次の位置までを数える）。
    let mut events: Vec<(Coord, i64)> = all.flat_map(|s| [(s.left, 1), (s.right, -1)]).collect();
    events.sort_unstable();
    let n = rows.len() as i64;
    let mut out: Vec<(Coord, Coord)> = Vec::new();
    let mut active = 0i64;
    let mut i = 0usize;
    while let Some(&(a, _)) = events.get(i) {
        while let Some(&(p, d)) = events.get(i) {
            if p != a {
                break;
            }
            active += d;
            i += 1;
        }
        let Some(&(b, _)) = events.get(i) else {
            break;
        };
        let gaps = n - active;
        if !thresholds::TABLE_COLUMN_ROW_SHARE.ge(gaps, n) {
            continue;
        }
        match out.last_mut() {
            Some(last) if last.1 == a => last.1 = b,
            _ => out.push((a, b)),
        }
    }
    out.retain(|(a, b)| *a > min_left && *b < max_right);
    out
}

/// 範囲の幅の 80% 以上に広がる水平の Rule のうち、最初の 2 本の間の縦の区間（「HTML の表にする条件」の 4）。
fn header_band(input: &Input, region: &Region) -> Option<(Coord, Coord)> {
    let info = input.pages.get(region.page)?;
    let mut wide: Vec<Coord> = input
        .rules
        .get(info.rules.range())?
        .iter()
        .map(|r| r.rect)
        .filter(horizontal)
        .filter(|r| center_in(r, &region.rect))
        .filter(|r| thresholds::TABLE_WIDE_RULE.ge(i64::from(r.w), i64::from(region.rect.w)))
        .map(|r| center_y(&r))
        .collect();
    wide.sort_unstable();
    match wide.as_slice() {
        [a, b, ..] => Some((*a, *b)),
        _ => None,
    }
}

#[cfg(test)]
mod tests;
