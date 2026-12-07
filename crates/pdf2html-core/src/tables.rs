//! 表の範囲と、HTML の表にするかの判定（設計書 7 章「表」）。
//!
//! 担当：図・表・参考文献。
//! キャプションと仕切りの行は [`crate::figures`] と共有する。

use crate::figures::{
    Caption, CaptionKind, Direction, PageCtx, center_in, center_x, center_y, glyph_in, in_range,
    overlaps, union_of,
};
use crate::lines;
use crate::thresholds;
use crate::types::{
    CellAlign, CellRules, Coord, DraftTableCell, DraftTableRow, Input, LineGroup, ReadingOrder,
    Rect, Region, TableContent,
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
            let rect = nearer(
                cap,
                rule_rect(input, &ctx, ci, Direction::Below, &avoid),
                rule_rect(input, &ctx, ci, Direction::Above, &avoid),
            )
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

/// キャプションの下と上の両方に Rule の範囲があれば、キャプションとの縦の隙間が小さいほうを選ぶ
/// （同じなら下）。表の本体とキャプションの間はキャプションの前後の空きだけで、
/// 反対側に見つかる Rule は、上か下に続く別の表のものだから（設計書 7 章「表の範囲」）。
fn nearer(cap: &Caption, below: Option<Rect>, above: Option<Rect>) -> Option<Rect> {
    match (below, above) {
        (Some(b), Some(a)) => {
            let gap_below = i64::from(b.y) - i64::from(cap.baseline);
            let gap_above = i64::from(cap.rect.y) - i64::from(a.bottom());
            Some(if gap_above < gap_below { a } else { b })
        }
        (b, a) => b.or(a),
    }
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
    if distinct_rows(&wide) < 2 {
        return None;
    }
    union_of(wide.into_iter())
}

/// 縦の範囲が重なる Rule を 1 本と数えた、Rule の本数。
/// PDF には同じ罫線を 2 度描いたものや、1 本の罫線を横に分けて描いたものがあり、
/// それらを 2 本と数えると、1 本の罫線だけで表の範囲ができるため（設計書 7 章「表の範囲」）。
fn distinct_rows(rules: &[Rect]) -> usize {
    let mut spans: Vec<(Coord, Coord)> = rules.iter().map(|r| (r.y, r.bottom())).collect();
    spans.sort_unstable();
    let mut n = 0usize;
    let mut end: Option<Coord> = None;
    for (top, bottom) in spans {
        match end {
            Some(e) if top <= e => end = Some(e.max(bottom)),
            _ => {
                n += 1;
                end = Some(bottom);
            }
        }
    }
    n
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
    let all_rules = horizontal_rule_centers(input, region);
    if rows.len() < 2 {
        return TableContent::Image;
    }
    let spans: Vec<Vec<Span>> = rows.iter().map(|r| row_spans(input, r)).collect();
    // 見出しの行：横長の Rule の最初の 2 本の間の行。表の行の半分を超えるなら見出しとみなさない（条件の 4）。
    let band = header_band(input, region);
    let in_band: Vec<bool> = rows
        .iter()
        .map(|r| band.is_some_and(|(top, bottom)| r.baseline > top && r.baseline < bottom))
        .collect();
    let band_rows = in_band.iter().filter(|&&b| b).count();
    let has_header = band_rows > 0 && band_rows.saturating_mul(2) <= rows.len();
    let header: Vec<bool> = in_band.iter().map(|&b| b && has_header).collect();
    // 列の境は、本文の行が 2 行以上あれば本文の行だけから求める（条件の 2）。
    // 列にまたがる見出しのセルは列の境を覆い、本文の行の少ない表で列の境が見つからなくなるため。
    let basis: Vec<&[Span]> = if has_header && rows.len() - band_rows >= 2 {
        spans
            .iter()
            .zip(&header)
            .filter(|(_, h)| !**h)
            .map(|(s, _)| s.as_slice())
            .collect()
    } else {
        spans.iter().map(Vec::as_slice).collect()
    };
    let boundaries = column_boundaries(&basis);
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
    let n_cols = boundaries.len() + 1;
    let wide_rules = wide_rules(input, region);
    // 本文の列ごとの、1 列だけに入るスパンの左端の最小と右端の最大（列にまたがるスパンを分けるのに使う）。
    let mut basis_extents: Vec<Option<(Coord, Coord)>> = vec![None; n_cols];
    for s in basis.iter().flat_map(|r| r.iter()) {
        let (first, last) = columns_of(s);
        if first == last
            && let Some(e) = basis_extents.get_mut(first)
        {
            *e = Some(e.map_or((s.left, s.right), |(l, r)| (l.min(s.left), r.max(s.right))));
        }
    }

    let mut grid: Vec<GridRow> = Vec::with_capacity(rows.len());
    let mut prev_baseline: Option<Coord> = None;
    let verticals = vertical_rules(input, region);
    let partial_rules: Vec<Rect> = horizontal_rules(input, region)
        .into_iter()
        .filter(|r| !thresholds::TABLE_WIDE_RULE.ge(i64::from(r.w), i64::from(region.rect.w)))
        .collect();
    let table_left = basis
        .iter()
        .flat_map(|r| r.iter())
        .map(|s| s.left)
        .min()
        .unwrap_or(region.rect.x);
    let table_right = basis
        .iter()
        .flat_map(|r| r.iter())
        .map(|s| s.right)
        .max()
        .unwrap_or(region.rect.right());
    for ((row, row_spans), &is_header) in rows.iter().zip(&spans).zip(&header) {
        // 同じ列にかかるスパンは、列の境でない隙間で分かれたものなので、1 つのセルにまとめる（条件の 3）。
        let mut cells: Vec<GridCell> = Vec::new();
        let pieces = row_spans
            .iter()
            .flat_map(|s| split_span(input, s, &basis_extents, &columns_of));
        for s in pieces {
            let (first, last) = columns_of(&s);
            match cells.last_mut() {
                Some(c) if first <= c.last => {
                    // 同じ列にかかる 2 つのスパンの間がフォントサイズの 1.0 倍を超えるなら、
                    // 列の境を見落としているので、字形の入るセルが 1 つに決まらない（条件の 3）。
                    let size = s
                        .glyphs
                        .first()
                        .and_then(|&gi| input.glyphs.get(gi))
                        .map_or(0, |g| g.size);
                    if !thresholds::BODY_LINE_MAX_GAP
                        .le(i64::from(s.left) - i64::from(c.right), i64::from(size))
                    {
                        return TableContent::Image;
                    }
                    c.last = c.last.max(last);
                    c.right = c.right.max(s.right);
                    if let Some(line) = c.lines.first_mut() {
                        line.extend_from_slice(&s.glyphs);
                    }
                }
                _ => cells.push(GridCell {
                    first,
                    last,
                    left: s.left,
                    right: s.right,
                    below: Below::None,
                    lines: vec![s.glyphs],
                }),
            }
        }
        let top = row
            .glyphs
            .iter()
            .filter_map(|&gi| input.glyphs.get(gi).map(|g| g.rect().y))
            .min()
            .unwrap_or(row.baseline);
        let bottom = row
            .glyphs
            .iter()
            .filter_map(|&gi| input.glyphs.get(gi).map(|g| g.rect().bottom()))
            .max()
            .unwrap_or(row.baseline);
        let between = |p: Coord| wide_rules.iter().filter(move |r| r.0 > p && r.0 < top);
        let rule_above = prev_baseline.is_some_and(|p| between(p).next().is_some());
        let heavy_rule_above = prev_baseline.is_some_and(|p| between(p).any(|r| r.1));
        let ruled_above =
            prev_baseline.is_some_and(|p| all_rules.iter().any(|&cy| cy > p && cy < top));
        prev_baseline = Some(row.baseline);
        // 行の縦の範囲の半分以上に重なる縦の罫線を、列の境ごとに数える（条件の 9）。
        let mut vrules: Vec<usize> = Vec::new();
        let mut outer_left = false;
        for v in &verticals {
            let overlap = i64::from(bottom.min(v.bottom())) - i64::from(top.max(v.y));
            if overlap <= 0
                || !thresholds::LINE_VERTICAL_OVERLAP
                    .ge(overlap, i64::from(bottom) - i64::from(top))
            {
                continue;
            }
            let x = center_x(v);
            if x < table_left {
                outer_left = true;
            } else if x > table_right {
                vrules.push(n_cols - 1);
            } else if let Some(k) = boundaries.iter().position(|&(a, b)| x >= a && x <= b) {
                vrules.push(k);
            }
        }
        grid.push(GridRow {
            header: is_header,
            rule_above,
            heavy_rule_above,
            ruled_above,
            top,
            baseline: row.baseline,
            vrules,
            outer_left,
            cells,
        });
    }
    // 表の幅に届かない水平の罫線（`\cmidrule`）が、セルのすぐ下（次の行の上端まで）で、セルの字形の中心の下を通れば、
    // セルの下に罫線を引く（条件の 9）。
    // 次の行は、セルと横に重なる字形のある行に限る（縦の中央に置いたまとまりの名前の行を飛ばすため）。
    // 1 本の罫線が同じ行の 2 つ以上のセルの下を通れば、続いた線にする。
    let mut below: Vec<(usize, usize, bool)> = Vec::new();
    for (r, row) in grid.iter().enumerate() {
        let center = |c: &GridCell| (i64::from(c.left) + i64::from(c.right)) / 2;
        let under = |p: &Rect, c: &GridCell| {
            i64::from(p.x) <= center(c) && i64::from(p.right()) >= center(c)
        };
        for (k, c) in row.cells.iter().enumerate() {
            let limit = grid
                .iter()
                .skip(r + 1)
                .find(|n| n.cells.iter().any(|d| d.left < c.right && d.right > c.left))
                .map_or(region.rect.bottom(), |n| n.top);
            let rule = partial_rules.iter().find(|p| {
                let cy = center_y(p);
                cy > row.baseline && cy < limit && under(p, c)
            });
            if let Some(p) = rule {
                let joined = row.cells.iter().filter(|d| under(p, d)).count() > 1;
                below.push((r, k, joined));
            }
        }
    }
    for (r, k, joined) in below {
        if let Some(c) = grid.get_mut(r).and_then(|row| row.cells.get_mut(k)) {
            c.below = if joined { Below::Joined } else { Below::Own };
        }
    }
    let aligns = column_aligns(input, &grid, n_cols);
    let extents = column_extents(&grid, n_cols);
    merge_header_rows(&mut grid);
    let spans_down = group_labels(&mut grid);

    let mut out: Vec<DraftTableRow> = Vec::with_capacity(grid.len());
    for (r, row) in grid.iter().enumerate() {
        let mut cells = Vec::new();
        let mut next = 0usize;
        for c in &row.cells {
            // 上の行から縦に結合したセルの列は飛ばす。
            while next < c.first {
                if !covered(&spans_down, r, next) {
                    let mut e = empty_cell(region.page, aligns.get(next).copied());
                    e.rules = row.rules_of(next, next, Below::None);
                    cells.push(e);
                }
                next += 1;
            }
            let Ok(colspan) = u32::try_from(c.last - c.first + 1) else {
                return TableContent::Image;
            };
            let rowspan = spans_down
                .iter()
                .find(|s| s.row == r && s.column == c.first)
                .map_or(1, |s| s.rows);
            let align = if colspan > 1 {
                spanning_align(input, c, &extents)
            } else {
                aligns.get(c.first).copied().unwrap_or_default()
            };
            cells.push(DraftTableCell {
                colspan,
                rowspan,
                align,
                rules: row.rules_of(c.first, c.last, c.below),
                group: LineGroup {
                    page: region.page,
                    lines: c
                        .lines
                        .iter()
                        .filter_map(|l| lines::make_line(input, region.page, l.clone()))
                        .collect(),
                },
            });
            next = c.last + 1;
        }
        while next < n_cols {
            if !covered(&spans_down, r, next) {
                let mut e = empty_cell(region.page, aligns.get(next).copied());
                e.rules = row.rules_of(next, next, Below::None);
                cells.push(e);
            }
            next += 1;
        }
        out.push(DraftTableRow {
            header: row.header,
            rule_above: row.rule_above,
            heavy_rule_above: row.heavy_rule_above,
            cells,
        });
    }
    // 見出しの行は最初の 2 本の罫線の間の行なので、すでに先頭に並んでいる。
    // 表の上下の罫線（最初と最後の幅いっぱいの罫線）が細ければ、viewer も細く引く（条件の 9）。
    let thin_frame = match (wide_rules.first(), wide_rules.last()) {
        (Some(a), Some(b)) => !a.1 && !b.1,
        _ => true,
    };
    TableContent::Cells {
        columns,
        compact: compact_rows(input, &rows),
        thin_frame,
        rows: out,
    }
}

/// HTML の表の字の大きさ（設計書 5 章「変換の出力」の `fontSizes`）。
/// 表ごとのセルの行のフォントサイズ（`sizes`）のうち、最も多くの表のもの（同じ数なら小さいほう）。
/// 字形の数で数えると、小さい字で組んだ大きな表 1 つが、ほかのすべての表の字を小さくするため。
pub(crate) fn common_size(sizes: &[i32]) -> Option<i32> {
    let mut sorted = sizes.to_vec();
    sorted.sort_unstable();
    let mut best: Option<(i32, usize)> = None;
    for group in sorted.chunk_by(|a, b| a == b) {
        if let Some(&size) = group.first()
            && best.is_none_or(|(_, n)| group.len() > n)
        {
            best = Some((size, group.len()));
        }
    }
    best.map(|(size, _)| size)
}

/// 行のベースラインの差の中央値が、基準の字形のフォントサイズの中央値の 1.17 倍未満か（条件の 8）。
/// 行の間隔の詰まった表（LaTeX の `\hline` だけの表など）を、viewer が詰めて表示するのに使う。
fn compact_rows(input: &Input, rows: &[Row]) -> bool {
    let mut pitch: Vec<i64> = rows
        .windows(2)
        .filter_map(|w| match w {
            [a, b] => Some(i64::from(b.baseline) - i64::from(a.baseline)),
            _ => None,
        })
        .filter(|&d| d > 0)
        .collect();
    let mut sizes: Vec<i64> = rows
        .iter()
        .filter_map(|r| input.glyphs.get(r.reference).map(|g| i64::from(g.size)))
        .collect();
    pitch.sort_unstable();
    sizes.sort_unstable();
    match (pitch.get(pitch.len() / 2), sizes.get(sizes.len() / 2)) {
        (Some(&p), Some(&s)) => !thresholds::TABLE_LOOSE_ROW_PITCH.ge(p, s),
        _ => false,
    }
}

/// PDF でキャプションが表の範囲より下にあるか（設計書 9 章「表示の状態」）。
pub(crate) fn caption_below(region: &Region) -> bool {
    region
        .caption
        .first()
        .is_some_and(|l| l.bbox.y >= region.rect.bottom())
}

fn empty_cell(page: usize, align: Option<CellAlign>) -> DraftTableCell {
    DraftTableCell {
        colspan: 1,
        rowspan: 1,
        align: align.unwrap_or_default(),
        rules: CellRules::default(),
        group: LineGroup {
            page,
            lines: Vec::new(),
        },
    }
}

/// 列に分けた表の 1 行。
struct GridRow {
    header: bool,
    rule_above: bool,
    heavy_rule_above: bool,
    /// 前の行との間に、表の幅に届かないものも含めて水平の Rule があるか。
    ruled_above: bool,
    /// 字形の上端の最小。
    top: Coord,
    /// 基準の字形のベースライン。
    baseline: Coord,
    /// 右に縦の罫線のある列（重なってもよい）。
    vrules: Vec<usize>,
    /// 最初の列の左に縦の罫線があるか。
    outer_left: bool,
    /// 字形のあるセル（左から並び、列は重ならない）。
    cells: Vec<GridCell>,
}

/// 字形のあるセル。
struct GridCell {
    /// 最初の列。
    first: usize,
    /// 最後の列。
    last: usize,
    /// 字形の左端。
    left: Coord,
    /// 字形の右端。
    right: Coord,
    /// 下の、表の幅に届かない水平の罫線。
    below: Below,
    /// 字形の行（上から。行の中は x の順）。見出しの行をまとめたセルだけが 2 行以上になる。
    lines: Vec<Vec<usize>>,
}

impl GridRow {
    /// 列 `c` だけを占めるセル。
    fn single(&self, c: usize) -> Option<&GridCell> {
        self.cells.iter().find(|x| x.first == c && x.last == c)
    }

    /// 列 `first` から `last` までを占めるセルの周りの罫線。
    fn rules_of(&self, first: usize, last: usize, below: Below) -> CellRules {
        CellRules {
            left: first == 0 && self.outer_left,
            right: self.vrules.contains(&last),
            below: below != Below::None,
            below_joined: below == Below::Joined,
        }
    }

    /// 列 `c` に字形がないか。
    fn empty_at(&self, c: usize) -> bool {
        !self.cells.iter().any(|x| x.first <= c && c <= x.last)
    }
}

/// セルの下の、表の幅に届かない水平の罫線。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Below {
    /// ない。
    None,
    /// このセルだけの下を通る。
    Own,
    /// 同じ行のほかのセルの下にも続く。
    Joined,
}

/// 縦に結合したセル（`rowspan`）。
struct RowSpan {
    row: usize,
    column: usize,
    rows: u32,
}

/// 行 `r` の列 `c` が、上の行のセルの縦の結合に覆われるか。
fn covered(spans: &[RowSpan], r: usize, c: usize) -> bool {
    spans
        .iter()
        .any(|s| s.column == c && s.row < r && u32::try_from(r - s.row).is_ok_and(|d| d < s.rows))
}

/// セルの字形のフォントサイズ（最初の字形）。
fn cell_size(input: &Input, c: &GridCell) -> Coord {
    c.lines
        .iter()
        .flatten()
        .next()
        .and_then(|&gi| input.glyphs.get(gi))
        .map_or(0, |g| g.size)
}

/// セルが範囲 `[lo, hi]` の左端、右端、中心にそろうか（条件の 7）。
fn aligned(input: &Input, c: &GridCell, lo: Coord, hi: Coord) -> [bool; 3] {
    let size = i64::from(cell_size(input, c));
    let near = |d: i64| thresholds::TABLE_ALIGN_TOLERANCE.le(d.abs(), size);
    // 中心の差は 2 倍のまま比べる（2 で割らずに整数で比べるため）。
    let twice_center = |a: Coord, b: Coord| i64::from(a) + i64::from(b);
    [
        near(i64::from(c.left) - i64::from(lo)),
        near(i64::from(hi) - i64::from(c.right)),
        near((twice_center(c.left, c.right) - twice_center(lo, hi)) / 2),
    ]
}

/// 列ごとの、その列だけを占めるセルの字形の左端の最小と右端の最大。
fn column_extents(grid: &[GridRow], n_cols: usize) -> Vec<Option<(Coord, Coord)>> {
    let mut ext: Vec<Option<(Coord, Coord)>> = vec![None; n_cols];
    for row in grid {
        for c in row.cells.iter().filter(|c| c.first == c.last) {
            if let Some(e) = ext.get_mut(c.first) {
                *e = Some(e.map_or((c.left, c.right), |(l, r)| (l.min(c.left), r.max(c.right))));
            }
        }
    }
    ext
}

/// 列ごとのそろえ方。その列だけを占めるセルが、列の字形の左端、右端、中心のどれにそろうかを数え、
/// 最も多いものにする（3 つとも同じ数なら中央、そうでなく同じ数なら左、右、中央の順）。
fn column_aligns(input: &Input, grid: &[GridRow], n_cols: usize) -> Vec<CellAlign> {
    let ext = column_extents(grid, n_cols);
    (0..n_cols)
        .map(|k| {
            let Some(Some((lo, hi))) = ext.get(k).copied() else {
                return CellAlign::Left;
            };
            let mut votes = [0usize; 3];
            for row in grid {
                if let Some(c) = row.single(k) {
                    for (v, a) in votes.iter_mut().zip(aligned(input, c, lo, hi)) {
                        *v += usize::from(a);
                    }
                }
            }
            let [l, r, c] = votes;
            // どのセルも左、右、中央のすべてにそろう（幅がほぼ同じ）列は、中央にする。
            // 列にまたがる見出しが列を広げると、表示ではそろえ方の違いが見えるためである。
            if l == r && r == c {
                CellAlign::Center
            } else if l >= r && l >= c {
                CellAlign::Left
            } else if r >= c {
                CellAlign::Right
            } else {
                CellAlign::Center
            }
        })
        .collect()
}

/// 列にまたがるセルのそろえ方。またがる列の字形の範囲の中心にそろうなら中央、
/// そうでなく左か右の端にそろうならその向き、どれでもなければ中央にする。
fn spanning_align(input: &Input, c: &GridCell, ext: &[Option<(Coord, Coord)>]) -> CellAlign {
    let lo = ext
        .get(c.first)
        .copied()
        .flatten()
        .map_or(c.left, |e| e.0.min(c.left));
    let hi = ext
        .get(c.last)
        .copied()
        .flatten()
        .map_or(c.right, |e| e.1.max(c.right));
    match aligned(input, c, lo, hi) {
        [_, _, true] => CellAlign::Center,
        [true, _, _] => CellAlign::Left,
        [_, true, _] => CellAlign::Right,
        _ => CellAlign::Center,
    }
}

/// 見出しの行が 2 行以上あり、どの見出しのセルも列にまたがらず、見出しの行の間に水平の Rule がなければ、
/// 1 行にまとめる（条件の 5）。
/// セルの中で折り返した見出し（`GPU Power` と `consumption`）が、別の行に分かれないようにするため。
/// 列にまたがるセルのある見出しと、行の間に `\cmidrule` のある見出しは、段ごとに意味の違う見出しなので、まとめない。
fn merge_header_rows(grid: &mut Vec<GridRow>) {
    let n = grid.iter().take_while(|r| r.header).count();
    if n < 2 {
        return;
    }
    let separate = grid
        .iter()
        .take(n)
        .enumerate()
        .any(|(k, r)| r.cells.iter().any(|c| c.first != c.last) || (k > 0 && r.ruled_above));
    if separate {
        return;
    }
    let rest = grid.split_off(n);
    let rule_above = grid.first().is_some_and(|r| r.rule_above);
    let top = grid.first().map_or(0, |r| r.top);
    let baseline = grid.last().map_or(0, |r| r.baseline);
    let outer_left = grid.iter().any(|r| r.outer_left);
    let mut vrules: Vec<usize> = grid.iter().flat_map(|r| r.vrules.iter().copied()).collect();
    vrules.sort_unstable();
    vrules.dedup();
    let mut merged: Vec<GridCell> = Vec::new();
    for row in grid.drain(..) {
        for c in row.cells {
            match merged.iter_mut().find(|m| m.first == c.first) {
                Some(m) => {
                    m.left = m.left.min(c.left);
                    m.right = m.right.max(c.right);
                    if m.below == Below::None {
                        m.below = c.below;
                    }
                    m.lines.extend(c.lines);
                }
                None => merged.push(c),
            }
        }
    }
    merged.sort_by_key(|c| c.first);
    grid.push(GridRow {
        header: true,
        rule_above,
        heavy_rule_above: false,
        ruled_above: rule_above,
        top,
        baseline,
        vrules,
        outer_left,
        cells: merged,
    });
    grid.extend(rest);
}

/// 最初の列だけに字形のある行（`\multirow` で縦の中央に置いたまとまりの名前）を、
/// 上下に続く、最初の列が空の行と縦に結合したセルにする（条件の 6）。見出しの行と本文の行はまたがない。
/// 上と下の行の数がどちらも 1 以上で差が 1 以下、間に表の幅いっぱいの罫線がないときに限る。
/// 結合したセルは、まとまりの最初の行に置く。
fn group_labels(grid: &mut Vec<GridRow>) -> Vec<RowSpan> {
    let mut out: Vec<RowSpan> = Vec::new();
    let mut r = 0usize;
    while r < grid.len() {
        let header = grid.get(r).is_some_and(|row| row.header);
        // 最初の列が空で、ほかの列に字形のある、名前の行と同じ側（見出しか本文）の行か。
        let member =
            |row: &GridRow| row.header == header && row.empty_at(0) && !row.cells.is_empty();
        // 最初の列だけに字形のある行か。
        let first_only = |row: &GridRow| {
            row.cells.len() == 1
                && row
                    .cells
                    .first()
                    .is_some_and(|c| c.first == 0 && c.last == 0)
        };
        let label_only = grid
            .get(r)
            .is_some_and(|row| !row.rule_above && first_only(row));
        if !label_only {
            r += 1;
            continue;
        }
        let mut up = 0usize;
        while up < r
            && grid.get(r - up - 1).is_some_and(member)
            && grid.get(r - up).is_some_and(|row| !row.rule_above)
            && !covered(&out, r - up - 1, 0)
            && !out.iter().any(|s| s.row == r - up - 1)
        {
            up += 1;
        }
        let mut down = 0usize;
        while grid
            .get(r + down + 1)
            .is_some_and(|row| member(row) && !row.rule_above)
        {
            down += 1;
        }
        let Ok(rows) = u32::try_from(up + down) else {
            r += 1;
            continue;
        };
        // 上の行の続きのすぐ上が、最初の列だけに字形のある行（罫線をはさまない）なら、上の行はその行を見出しにした
        // まとまり（罫線のない表で、まとまりの名前を最初の行に置いたもの）なので、結合しない。
        let heading_above = up < r
            && grid.get(r - up).is_some_and(|row| !row.rule_above)
            && grid
                .get(r - up - 1)
                .is_some_and(|row| row.header == header && first_only(row));
        if up == 0 || down == 0 || up.abs_diff(down) > 1 || heading_above {
            r += 1;
            continue;
        }
        let label = grid.remove(r);
        let top = r - up;
        if let (Some(cell), Some(row)) = (label.cells.into_iter().next(), grid.get_mut(top)) {
            row.cells.insert(0, cell);
            out.push(RowSpan {
                row: top,
                column: 0,
                rows,
            });
        }
        r = top + up + down;
    }
    out
}

/// 列にまたがるスパンを、語の間の隙間で列ごとのまとまりに分ける（条件の 3）。
/// 語（字形の間の隙間がフォントサイズの 1/5 以上のところで分けたまとまり）ごとに、中心がどの本文の列の
/// 字形の範囲にあるかを求め、同じ列の語をつなぐ。どの語もどれかの列の範囲にあり、列が左から増えるときだけ分ける。
/// 隣り合う列の見出しや、幅の広い名前と隣の数字の間がフォントサイズの 0.5 倍より狭く 1 つのスパンになっても、
/// 列ごとのセルにするため。
/// 中心で確かめるのは、列にまたがる見出し（`\multicolumn`）の語を、それぞれの列に分けないため。
fn split_span(
    input: &Input,
    s: &Span,
    extents: &[Option<(Coord, Coord)>],
    columns_of: &dyn Fn(&Span) -> (usize, usize),
) -> Vec<Span> {
    let whole = || {
        vec![Span {
            left: s.left,
            right: s.right,
            glyphs: s.glyphs.clone(),
        }]
    };
    let (first, last) = columns_of(s);
    if first == last {
        return whole();
    }
    let mut words: Vec<Span> = Vec::new();
    for &gi in &s.glyphs {
        let Some(g) = input.glyphs.get(gi) else {
            continue;
        };
        let right = g.x.saturating_add(g.w);
        match words.last_mut() {
            Some(p)
                if !thresholds::TABLE_WORD_GAP
                    .ge(i64::from(g.x) - i64::from(p.right), i64::from(g.size)) =>
            {
                p.right = p.right.max(right);
                p.glyphs.push(gi);
            }
            _ => words.push(Span {
                left: g.x,
                right,
                glyphs: vec![gi],
            }),
        }
    }
    let column_at = |p: &Span| {
        let center = (i64::from(p.left) + i64::from(p.right)) / 2;
        extents
            .iter()
            .position(|e| e.is_some_and(|(l, r)| center >= i64::from(l) && center <= i64::from(r)))
    };
    let mut pieces: Vec<(usize, Span)> = Vec::new();
    for w in words {
        let Some(k) = column_at(&w) else {
            return whole();
        };
        match pieces.last_mut() {
            Some((pk, p)) if *pk == k => {
                p.right = p.right.max(w.right);
                p.glyphs.extend(w.glyphs);
            }
            Some((pk, _)) if *pk > k => return whole(),
            _ => pieces.push((k, w)),
        }
    }
    if pieces.len() < 2 {
        return whole();
    }
    pieces.into_iter().map(|(_, p)| p).collect()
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
fn column_boundaries(rows: &[&[Span]]) -> Vec<(Coord, Coord)> {
    let all = rows.iter().flat_map(|r| r.iter());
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

/// 範囲の中に中心のある Rule。
fn region_rules(input: &Input, region: &Region) -> Vec<Rect> {
    input
        .pages
        .get(region.page)
        .and_then(|info| input.rules.get(info.rules.range()))
        .unwrap_or(&[])
        .iter()
        .map(|r| r.rect)
        .filter(|r| center_in(r, &region.rect))
        .collect()
}

/// 範囲の中の水平の Rule。
fn horizontal_rules(input: &Input, region: &Region) -> Vec<Rect> {
    region_rules(input, region)
        .into_iter()
        .filter(horizontal)
        .collect()
}

/// 範囲の中の縦の Rule（高さが幅より大きい）。
fn vertical_rules(input: &Input, region: &Region) -> Vec<Rect> {
    region_rules(input, region)
        .into_iter()
        .filter(|r| r.h > r.w)
        .collect()
}

/// 範囲の中の水平の Rule の縦の中心（上から）。
fn horizontal_rule_centers(input: &Input, region: &Region) -> Vec<Coord> {
    let mut out: Vec<Coord> = horizontal_rules(input, region)
        .iter()
        .map(center_y)
        .collect();
    out.sort_unstable();
    out
}

/// 範囲の中の、範囲の幅の 80% 以上に広がる水平の Rule の（縦の中心、太いか）。上から並べる。
fn wide_rules(input: &Input, region: &Region) -> Vec<(Coord, bool)> {
    let mut wide: Vec<(Coord, bool)> = horizontal_rules(input, region)
        .into_iter()
        .filter(|r| thresholds::TABLE_WIDE_RULE.ge(i64::from(r.w), i64::from(region.rect.w)))
        .map(|r| (center_y(&r), r.h >= thresholds::TABLE_HEAVY_RULE))
        .collect();
    wide.sort_unstable();
    wide
}

/// 範囲の幅の 80% 以上に広がる水平の Rule のうち、最初の 2 本の間の縦の区間（「HTML の表にする条件」の 4）。
/// 同じ位置に重ねて描いた Rule は 1 本と数える。
fn header_band(input: &Input, region: &Region) -> Option<(Coord, Coord)> {
    let wide = wide_rules(input, region);
    let first = wide.first()?.0;
    let second = wide.iter().map(|r| r.0).find(|&c| c > first)?;
    Some((first, second))
}

#[cfg(test)]
mod tests;
