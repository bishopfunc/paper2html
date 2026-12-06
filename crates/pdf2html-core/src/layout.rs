//! ページを帯に分け、帯ごとに段を見つけ、段の中で行の断片をつなぎ直す（設計書 7 章「段組みと読み順の復元」の 3〜5）。
//!
//! 担当：コアの文字の流れ。
//!
//! 段の境は、ページ全体ではなく帯ごとに探す。
//! 全幅の題名、概要、キャプション、ヘッダーが段間を覆うと、ページ全体の x のヒストグラムでは段間が見つからないため
//! （Phase 0 の Kim18a の実測、2026-12-04）。

use crate::lines::{self, center};
use crate::thresholds;
use crate::types::{Band, Column, Coord, Input, Line, PageLayout, Rect};

/// x の区間 `[start, end)`（1/64 pt）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct XRange {
    /// 左端。
    pub start: Coord,
    /// 右端（含まない）。
    pub end: Coord,
}

impl XRange {
    /// 区間の中央。
    pub fn center(&self) -> Coord {
        self.start
            .saturating_add(self.end.saturating_sub(self.start) / 2)
    }

    /// 矩形が区間と重なるか。
    pub fn crossed_by(&self, r: &Rect) -> bool {
        r.x < self.end && r.right() > self.start
    }

    /// 矩形が段の境の候補の区間を横切るか（設計書 7 章「段組みと読み順の復元」の 3、4）。
    /// 区間の端から 1 区間（1 pt）より深く入り込むものだけを横切るとする。
    /// 候補の端はヒストグラムの区間の境にそろうので、1 区間より細かい位置は決まっていない。
    /// 段の左端より 1 pt 足らず左から始まる行（LLaMA の 3 ページ目で、右の段の行が候補に 2/64 pt 入っていた、2026-12-07）を、
    /// 横切る行として全幅にしないため。
    pub fn crosses(&self, r: &Rect) -> bool {
        let bin = thresholds::COLUMN_HISTOGRAM_BIN;
        r.x < self.end.saturating_sub(bin) && r.right() > self.start.saturating_add(bin)
    }
}

/// 1 ページの行の断片を、帯と段に分ける。
///
/// - 入力：検査済みの `input`、ページの番号 `page`、[`crate::lines::build_page_lines`] が作った断片と、
///   ページの外にあるとして除いた字形の番号 `outside`、本文のフォントサイズ `body_size`。
/// - 出力：帯を上から下、帯の中の段を左から右に並べた [`PageLayout`]。段の中の行は上から下の順。
///   同じ段の中の断片は、手順 5 の条件でつなぎ直したあとの行にする。
///   入力の断片の字形は、どれかの段の行にちょうど 1 回ずつ入れ、落とさない（`outside` はそのまま渡す）。
/// - Rule、PathBox、ImageRef は帯を分ける手がかりにだけ使う（手順 4）。
/// - 段の境の候補が見つからないページは、全幅の帯 1 つ、段 1 つにする（手順 3）。
pub fn layout_page(
    input: &Input,
    page: usize,
    lines: Vec<Line>,
    outside: Vec<usize>,
    body_size: i32,
) -> PageLayout {
    let width = input.pages.get(page).map_or(0, |p| p.width);
    let height = input.pages.get(page).map_or(0, |p| p.height);
    let bands = match column_gap_candidate(&lines, width, height, body_size) {
        None => {
            if lines.is_empty() {
                Vec::new()
            } else {
                wrap::full_width_bands(input, page, lines, body_size)
            }
        }
        Some(gap) => {
            let full = full_width_flags(input, page, &lines, gap, body_size);
            split_bands(input, page, lines, &full, gap, body_size)
        }
    };
    PageLayout {
        page,
        bands,
        outside,
    }
}

/// ページの横幅の中央 3 分の 1 の範囲。
fn search_range(width: Coord) -> XRange {
    let inner = thresholds::COLUMN_SEARCH_CENTER.of(width);
    let start = (i64::from(width) - inner) / 2;
    let start = Coord::try_from(start).unwrap_or(0);
    let inner = Coord::try_from(inner).unwrap_or(0);
    XRange {
        start,
        end: start.saturating_add(inner),
    }
}

/// `range` を 1 pt ごとの区間に分け、区間ごとに覆う矩形の数を数える（x のヒストグラム）。
fn histogram<'a>(rects: impl Iterator<Item = &'a Rect>, range: XRange) -> Vec<u32> {
    let bin = thresholds::COLUMN_HISTOGRAM_BIN;
    let n = usize::try_from(range.end.saturating_sub(range.start) / bin).unwrap_or(0);
    // 差分の列で数え、矩形の数と区間の数の和に比例する時間で終える。
    let mut diff = vec![0i64; n + 1];
    for r in rects {
        if !range.crossed_by(r) {
            continue;
        }
        let lo = (i64::from(r.x) - i64::from(range.start)).max(0) / i64::from(bin);
        // 右端の区間は、矩形の右端が区間の左端より右にあるときだけ覆う。
        let hi =
            (i64::from(r.right()) - i64::from(range.start) + i64::from(bin) - 1) / i64::from(bin);
        let lo = usize::try_from(lo).unwrap_or(0).min(n);
        let hi = usize::try_from(hi).unwrap_or(0).min(n);
        if lo < hi {
            if let Some(d) = diff.get_mut(lo) {
                *d += 1;
            }
            if let Some(d) = diff.get_mut(hi) {
                *d -= 1;
            }
        }
    }
    let mut out = Vec::with_capacity(n);
    let mut acc = 0i64;
    for d in diff.iter().take(n) {
        acc += d;
        out.push(u32::try_from(acc.max(0)).unwrap_or(u32::MAX));
    }
    out
}

/// 段の境の候補の最小の幅（8 pt）にあたる区間の数。
fn min_gap_bins() -> usize {
    usize::try_from(thresholds::COLUMN_GAP_MIN / thresholds::COLUMN_HISTOGRAM_BIN)
        .unwrap_or(1)
        .max(1)
}

/// 幅 8 pt 以上の区間の連なりのうち、覆う行の数の最大値が最も小さいものの、その最大値。
/// 区間が 8 pt に満たなければ `None`。
fn least_covered(hist: &[u32]) -> Option<u32> {
    hist.windows(min_gap_bins())
        .filter_map(|w| w.iter().copied().max())
        .min()
}

/// ヒストグラムの中で、値が `value` 以下の区間の連なりのうち、幅が 8 pt 以上のものを左から順に返す。
fn runs_at_most(hist: &[u32], value: u32, range: XRange) -> Vec<XRange> {
    let bin = thresholds::COLUMN_HISTOGRAM_BIN;
    let min_bins = min_gap_bins();
    let mut out = Vec::new();
    let mut start: Option<usize> = None;
    for i in 0..=hist.len() {
        let hit = hist.get(i).is_some_and(|&c| c <= value);
        match (hit, start) {
            (true, None) => start = Some(i),
            (false, Some(s)) => {
                if i - s >= min_bins {
                    let to = |k: usize| {
                        range
                            .start
                            .saturating_add(Coord::try_from(k).unwrap_or(0).saturating_mul(bin))
                    };
                    out.push(XRange {
                        start: to(s),
                        end: to(i),
                    });
                }
                start = None;
            }
            _ => {}
        }
    }
    out
}

/// 行の外接矩形の中心が、ページの上端か下端からページの高さの 6% の範囲（手順 6 のヘッダーとフッターの範囲）にあるか。
pub fn in_furniture_zone(line: &Line, height: Coord) -> bool {
    let band = thresholds::HEADER_FOOTER_BAND.of(height);
    let (_, cy) = center(&line.bbox);
    let cy = i64::from(cy);
    cy <= band || cy >= i64::from(height) - band
}

/// 手順 3：段の境の候補。幅 8 pt 以上の区間の連なりのうち、覆う行の数が最も少ないもの（同じなら最も広いもの）。
/// 候補より左だけにある断片が、候補を横切る断片をはさまずに縦に 5 行以上並ぶ箇所がなければ `None`。
///
/// ヘッダーとフッターの範囲の行は、ヒストグラムにも行の数にも数えない。
/// `twoside` で版面が中央からずれると、ページ番号が段間に置かれて段間を覆い、段の境が見つからなくなるため。
pub fn column_gap_candidate(
    lines: &[Line],
    width: Coord,
    height: Coord,
    body_size: i32,
) -> Option<XRange> {
    let range = search_range(width);
    let body: Vec<&Line> = lines
        .iter()
        .filter(|l| !in_furniture_zone(l, height))
        .collect();
    let hist = histogram(body.iter().map(|l| &l.bbox), range);
    let least = least_covered(&hist)?;
    let gap = runs_at_most(&hist, least, range)
        .into_iter()
        .max_by_key(|r| (r.end - r.start, core::cmp::Reverse(r.start)))?;
    if left_column_rows(&body, gap, body_size) >= thresholds::LEFT_COLUMN_MIN_LINES {
        Some(gap)
    } else {
        None
    }
}

/// 候補より左だけにあって左の段の幅の 90% 以上に広がる断片が、候補を横切る断片をはさまずに縦に並ぶ行の数の最大値。
/// ベースラインの差が本文のフォントサイズの 0.2 倍以下の断片は、同じ行として数える。
///
/// 左の段の幅は、ページの断片（ヘッダーとフッターの範囲を除く）のうちフォントサイズが本文以上のものの左端の最小値から、
/// 候補の左端までとする。候補より左だけにある断片から求めないのは、中央に寄せた表の行しか候補の左にないとき、表の行が段の幅いっぱいに見えるため。
/// 幅の狭い断片を数えないのは、1 段組みのページの別行数式や表の行のように、ページの左に寄った短い行が縦に並ぶと、
/// 右の余白の手前に段の境の候補が見つかり、ページが 2 段組みとして扱われるためである（`math-cm.tex`、`tables.tex` で起きた）。
/// 幅の狭い断片（段落の最後の行、見出し）は数えないが、続きを切りもしない。
fn left_column_rows(lines: &[&Line], gap: XRange, body_size: i32) -> usize {
    let mut order: Vec<&Line> = lines.to_vec();
    order.sort_by_key(|l| (l.baseline, l.bbox.x));
    let left_edge = order
        .iter()
        .filter(|l| l.size >= body_size)
        .map(|l| l.bbox.x)
        .min()
        .unwrap_or(gap.start);
    let column_width = i64::from(gap.start) - i64::from(left_edge);
    let same_row = thresholds::FRAGMENT_BASELINE_JOIN.of(body_size);
    let mut best = 0usize;
    let mut run = 0usize;
    let mut last: Option<Coord> = None;
    for l in order {
        if gap.crosses(&l.bbox) {
            run = 0;
            last = None;
        } else if l.bbox.right() <= gap.start
            && thresholds::BODY_LINE_WIDTH.ge(i64::from(l.bbox.w), column_width)
        {
            let new_row = last.is_none_or(|b| i64::from(l.baseline) - i64::from(b) > same_row);
            if new_row {
                run += 1;
                last = Some(l.baseline);
            }
            best = best.max(run);
        }
    }
    best
}

/// 縦の範囲 `[top, bottom]`。
#[derive(Clone, Copy, Debug)]
struct YRange {
    top: Coord,
    bottom: Coord,
}

impl YRange {
    fn contains(&self, y: Coord) -> bool {
        y >= self.top && y <= self.bottom
    }
}

/// 手順 4：全幅の行の印。候補を横切る行と、候補を横切る要素の縦の範囲にある行、
/// 全幅の帯のすぐ上か下の短い行とキャプションを全幅にする。
fn full_width_flags(
    input: &Input,
    page: usize,
    lines: &[Line],
    gap: XRange,
    body_size: i32,
) -> Vec<bool> {
    let mut full: Vec<bool> = lines.iter().map(|l| gap.crosses(&l.bbox)).collect();
    let elements = full_width_elements(input, page, lines, gap, body_size);
    mark_by_ranges(lines, &mut full, &elements);
    mark_straddling_rows(lines, &mut full, gap, body_size);
    absorb_neighbors(input, lines, &mut full, gap, body_size);
    full
}

/// 全幅の帯のすぐ上か下から、段の境をまたいで中央に寄せた行（`\and` で並べた著者など）をたどって全幅にする（手順 4）。
///
/// 当てはまる行は、同じ高さの断片が段の境の候補の左と右の両方にあり、横切る断片がなく、
/// 左右の断片がどれも段の境の候補から本文のフォントサイズの 1.5 倍以上、段の外側の端から 2 倍以上離れている行である。
/// 2 段組みの本文の行は、段の端（左の段の左端、右の段の右端）か段の境の近く（段落の行の右端、字下げした行の左端）に
/// かかるので当てはまらない。題名の下の著者の行は、どちらの断片も段の境を横切らず、そのままでは左右の段に分かれるため。
fn mark_straddling_rows(lines: &[Line], full: &mut [bool], gap: XRange, body_size: i32) {
    let left_edge = lines
        .iter()
        .filter(|l| side(l, gap) < 0)
        .map(|l| l.bbox.x)
        .min();
    let right_edge = lines
        .iter()
        .filter(|l| side(l, gap) > 0)
        .map(|l| l.bbox.right())
        .max();
    let (Some(left_edge), Some(right_edge)) = (left_edge, right_edge) else {
        return;
    };
    let gap_clear = thresholds::STRADDLE_GAP_CLEARANCE.of(body_size);
    let edge_clear = thresholds::STRADDLE_EDGE_CLEARANCE.of(body_size);
    let straddles = |row: &[usize]| {
        let mut left = false;
        let mut right = false;
        for &i in row {
            let Some(l) = lines.get(i) else { return false };
            let (x, r) = (i64::from(l.bbox.x), i64::from(l.bbox.right()));
            match side(l, gap) {
                s if s < 0 => {
                    left = true;
                    if i64::from(gap.start) - r < gap_clear || x - i64::from(left_edge) < edge_clear
                    {
                        return false;
                    }
                }
                s if s > 0 => {
                    right = true;
                    if x - i64::from(gap.end) < gap_clear || i64::from(right_edge) - r < edge_clear
                    {
                        return false;
                    }
                }
                _ => return false,
            }
        }
        left && right
    };
    let order = by_baseline(lines);
    let rows = rows_of(
        lines,
        &order,
        thresholds::FRAGMENT_BASELINE_JOIN.of(body_size),
    );
    let row_full =
        |full: &[bool], row: &[usize]| row.iter().all(|&i| full.get(i).copied().unwrap_or(false));
    let mut marked: Vec<usize> = Vec::new();
    for (ri, row) in rows.iter().enumerate() {
        if !row_full(full, row) {
            continue;
        }
        for down in [true, false] {
            let mut k = ri;
            loop {
                let next = if down {
                    k.checked_add(1)
                } else {
                    k.checked_sub(1)
                };
                let Some((n, r)) = next.and_then(|n| rows.get(n).map(|r| (n, r))) else {
                    break;
                };
                if row_full(full, r) || !straddles(r) {
                    break;
                }
                marked.extend(r.iter().copied());
                k = n;
            }
        }
    }
    for i in marked {
        if let Some(f) = full.get_mut(i) {
            *f = true;
        }
    }
}

/// 全幅の行の縦の範囲に中心がある行と、全幅の要素の縦の範囲に中心がある行を全幅にする。
fn mark_by_ranges(lines: &[Line], full: &mut [bool], elements: &[YRange]) {
    let mut ranges: Vec<YRange> = elements.to_vec();
    for (l, f) in lines.iter().zip(full.iter()) {
        if *f {
            ranges.push(YRange {
                top: l.bbox.y,
                bottom: l.bbox.bottom(),
            });
        }
    }
    // 重なる範囲をまとめて上から並べ、行ごとに二分探索する。行の数と範囲の数の積に比例する時間をかけないため。
    ranges.sort_by_key(|r| (r.top, r.bottom));
    let mut merged: Vec<YRange> = Vec::with_capacity(ranges.len());
    for r in ranges {
        match merged.last_mut() {
            Some(m) if r.top <= m.bottom => m.bottom = m.bottom.max(r.bottom),
            _ => merged.push(r),
        }
    }
    for (l, f) in lines.iter().zip(full.iter_mut()) {
        let (_, cy) = center(&l.bbox);
        let k = merged.partition_point(|r| r.top <= cy);
        let inside = k
            .checked_sub(1)
            .and_then(|k| merged.get(k))
            .is_some_and(|r| r.contains(cy));
        if !*f && inside {
            *f = true;
        }
    }
}

/// 候補を横切る横長の Rule、条件を満たす ImageRef と PathBox、組にした Rule の間の縦の範囲（手順 4）。
fn full_width_elements(
    input: &Input,
    page: usize,
    lines: &[Line],
    gap: XRange,
    body_size: i32,
) -> Vec<YRange> {
    let Some(info) = input.pages.get(page) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    let mut wide_rules: Vec<Rect> = Vec::new();
    let (widths, by_center) = column_widths(input, lines, gap, body_size);
    // 要素が候補から左右の両方の段へ、それぞれの段の幅の 4 分の 1 以上入り込むか。
    let reaches_both = |r: &Rect| {
        let into_left = i64::from(gap.start) - i64::from(r.x);
        let into_right = i64::from(r.right()) - i64::from(gap.end);
        thresholds::FULL_WIDTH_ELEMENT_REACH.ge(into_left, widths.0)
            && thresholds::FULL_WIDTH_ELEMENT_REACH.ge(into_right, widths.1)
    };
    // 横長の Rule も、両方の段へ段の幅の 4 分の 1 以上入り込むときだけ全幅にする。
    // 段の幅より少し広い表の罫線が段間に入り込んだときに、隣の段の行を全幅の帯に入れないため
    // （LLaMA の 10 ページの表 13 の罫線が段間に 2.6 pt 入り込み、右の段の最初の行が表の見出しの行とつながった、2026-12-07）。
    for r in input.rules.get(info.rules.range()).unwrap_or(&[]) {
        if r.rect.w > r.rect.h && gap.crosses(&r.rect) && reaches_both(&r.rect) {
            out.push(YRange {
                top: r.rect.y,
                bottom: r.rect.bottom(),
            });
            wide_rules.push(r.rect);
        }
    }
    // ImageRef と PathBox は、両方の段へ段の幅の 4 分の 1 以上入り込み、縦の範囲に 2 段組みの本文がないときだけ全幅にする。
    // 段の中の図が段間に少しはみ出したときや、クリップの外まで広がった外接矩形が隣の段の本文に重なったときに、
    // 左右の段の行を 1 つの全幅の帯に入れて交互に並べないため。
    let boxes = input
        .paths
        .get(info.paths.range())
        .unwrap_or(&[])
        .iter()
        .map(|p| p.rect)
        .chain(
            input
                .images
                .get(info.images.range())
                .unwrap_or(&[])
                .iter()
                .map(|m| m.rect),
        );
    for r in boxes {
        if !gap.crosses(&r) || !reaches_both(&r) {
            continue;
        }
        let range = YRange {
            top: r.y,
            bottom: r.bottom(),
        };
        if body_text_between(input, &by_center, range, gap, widths, body_size) {
            continue;
        }
        out.push(range);
    }
    out.extend(rule_pairs(
        input,
        lines,
        &wide_rules,
        gap,
        info.height,
        body_size,
    ));
    out
}

/// 上下に続く 2 本の横長の Rule の間の縦の範囲（手順 4）。表の罫線の間にあるセルの行を全幅にするため。
/// ヘッダーとフッターの範囲の Rule は数えず、間に 2 段組みの本文の行が 2 行以上続く組は使わない。
fn rule_pairs(
    input: &Input,
    lines: &[Line],
    rules: &[Rect],
    gap: XRange,
    height: Coord,
    body_size: i32,
) -> Vec<YRange> {
    let band = thresholds::HEADER_FOOTER_BAND.of(height);
    let mut rs: Vec<Rect> = rules
        .iter()
        .copied()
        .filter(|r| {
            let (_, cy) = center(r);
            i64::from(cy) > band && i64::from(cy) < i64::from(height) - band
        })
        .collect();
    rs.sort_by_key(|r| (r.y, r.x));
    let (widths, by_center) = column_widths(input, lines, gap, body_size);
    let mut out = Vec::new();
    for pair in rs.windows(2) {
        let [a, b] = pair else { continue };
        let tolerance = i64::from(body_size);
        let aligned = (i64::from(a.x) - i64::from(b.x)).abs() <= tolerance
            && (i64::from(a.right()) - i64::from(b.right())).abs() <= tolerance;
        if !aligned {
            continue;
        }
        let between = YRange {
            top: a.y,
            bottom: b.bottom(),
        };
        if body_text_between(input, &by_center, between, gap, widths, body_size) {
            continue;
        }
        out.push(between);
    }
    out
}

/// 左右の段の幅と、行を外接矩形の中心の y の順に並べた列（中心の y、行）。
/// 段の幅は、候補より左の行の左端の最小値から候補の左端まで、候補の右端から候補より右の行の右端の最大値までとする。
/// 端は、フォントサイズの最頻値が本文のフォントサイズに等しい行で求める（そういう行が片側になければ、その側のすべての行）。
/// 余白に刷った論文番号のような本文でない行が段の幅を広げると、本文の行が段の幅の 90% に届かず、本文として数えられないため。
fn column_widths<'a>(
    input: &Input,
    lines: &'a [Line],
    gap: XRange,
    body_size: i32,
) -> ((i64, i64), Vec<(Coord, &'a Line)>) {
    let edge = |left: bool| {
        let on_side = |l: &&Line| {
            if left {
                l.bbox.right() <= gap.start
            } else {
                l.bbox.x >= gap.end
            }
        };
        let pick = |ls: &mut dyn Iterator<Item = &Line>| {
            if left {
                ls.map(|l| l.bbox.x).min()
            } else {
                ls.map(|l| l.bbox.right()).max()
            }
        };
        let body = pick(
            &mut lines
                .iter()
                .filter(on_side)
                .filter(|l| lines::size_mode(input, l) == body_size),
        );
        body.or_else(|| pick(&mut lines.iter().filter(on_side)))
            .unwrap_or(if left { gap.start } else { gap.end })
    };
    let left_edge = edge(true);
    let right_edge = edge(false);
    let widths = (
        i64::from(gap.start) - i64::from(left_edge),
        i64::from(right_edge) - i64::from(gap.end),
    );
    let mut by_center: Vec<(Coord, &Line)> = lines.iter().map(|l| (center(&l.bbox).1, l)).collect();
    by_center.sort_by_key(|(cy, _)| *cy);
    (widths, by_center)
}

/// 範囲の中に、本文のフォントサイズで左か右の段の幅の 90% 以上に広がる行が、同じ段の中で 2 行以上続くか。
/// `by_center` は行を外接矩形の中心の y の順に並べたもの（中心の y、行）。
/// 段ごとに数えるのは、左右の段の行を 1 本の列にすると、片方の段の短い行が間に入るたびに続く数が 0 に戻るため。
fn body_text_between(
    input: &Input,
    by_center: &[(Coord, &Line)],
    range: YRange,
    gap: XRange,
    widths: (i64, i64),
    body_size: i32,
) -> bool {
    let from = by_center.partition_point(|(cy, _)| *cy < range.top);
    let to = by_center.partition_point(|(cy, _)| *cy <= range.bottom);
    let inside = by_center.get(from..to).unwrap_or(&[]);
    for (left, width) in [(true, widths.0), (false, widths.1)] {
        if width <= 0 {
            continue;
        }
        let mut column: Vec<&Line> = inside
            .iter()
            .map(|(_, l)| *l)
            .filter(|l| {
                if left {
                    l.bbox.right() <= gap.start
                } else {
                    l.bbox.x >= gap.end
                }
            })
            .collect();
        column.sort_by_key(|l| (l.baseline, l.bbox.x));
        let mut run = 0usize;
        for l in column {
            let wide = lines::size_mode(input, l) == body_size
                && thresholds::BODY_LINE_WIDTH.ge(i64::from(l.bbox.w), width);
            if wide {
                run += 1;
                if run >= thresholds::BODY_LINE_MIN_RUN {
                    return true;
                }
            } else {
                run = 0;
            }
        }
    }
    false
}

/// 断片の並び。ベースラインの順に並べた断片の位置の列。
fn by_baseline(lines: &[Line]) -> Vec<usize> {
    let mut order: Vec<usize> = (0..lines.len()).collect();
    order.sort_by_key(|&i| lines.get(i).map(|l| (l.baseline, l.bbox.x)));
    order
}

/// 段の側（候補より左、右、横切る）。
fn side(l: &Line, gap: XRange) -> i8 {
    if gap.crosses(&l.bbox) {
        0
    } else if center(&l.bbox).0 < gap.center() {
        -1
    } else {
        1
    }
}

/// ページの行間の中央値。段の側ごとに、ベースラインの順に続く行のベースラインの差を集める。
/// 2 段組みでは左右の段の行が交互に並ぶので、側を分けずに差をとると行間が半分に見えるため。
fn page_line_spacing(lines: &[Line], gap: XRange, body_size: i32) -> Option<i64> {
    let same_row = thresholds::FRAGMENT_BASELINE_JOIN.of(body_size);
    let mut deltas = Vec::new();
    for s in [-1i8, 0, 1] {
        let mut last: Option<Coord> = None;
        for i in by_baseline(lines) {
            let Some(l) = lines.get(i) else { continue };
            if side(l, gap) != s {
                continue;
            }
            if let Some(b) = last {
                let d = i64::from(l.baseline) - i64::from(b);
                if d > same_row {
                    deltas.push(d);
                    last = Some(l.baseline);
                }
            } else {
                last = Some(l.baseline);
            }
        }
    }
    median(&mut deltas)
}

/// 中央値（偶数個なら小さいほう）。空なら `None`。
pub fn median(values: &mut [i64]) -> Option<i64> {
    if values.is_empty() {
        return None;
    }
    values.sort_unstable();
    values.get((values.len() - 1) / 2).copied()
}

/// 全幅の帯のすぐ上か下の、全幅でない短い行とキャプションを全幅の帯に入れる（手順 4 の後半）。
fn absorb_neighbors(input: &Input, lines: &[Line], full: &mut [bool], gap: XRange, body_size: i32) {
    let Some(spacing) = page_line_spacing(lines, gap, body_size) else {
        return;
    };
    let limit = spacing.saturating_mul(thresholds::FULL_WIDTH_ABSORB_SPACING.num)
        / thresholds::FULL_WIDTH_ABSORB_SPACING.den;
    let same_row = thresholds::FRAGMENT_BASELINE_JOIN.of(body_size);
    let order = by_baseline(lines);
    // キャプションの始まりの行とその続きを、行間の条件だけで全幅の帯に入れる。
    let captions = caption_blocks(input, lines, &order, gap, limit);
    for block in &captions {
        let (Some(&first), Some(&last)) = (block.first(), block.last()) else {
            continue;
        };
        let (Some(fl), Some(ll)) = (lines.get(first), lines.get(last)) else {
            continue;
        };
        let near_full = order.iter().any(|&j| {
            let Some(l) = lines.get(j) else { return false };
            if !full.get(j).copied().unwrap_or(false) || block.contains(&j) {
                return false;
            }
            let above = i64::from(fl.baseline) - i64::from(l.baseline);
            let below = i64::from(l.baseline) - i64::from(ll.baseline);
            (above > 0 && above <= limit) || (below > 0 && below <= limit)
        });
        if near_full {
            for &k in block {
                if let Some(f) = full.get_mut(k) {
                    *f = true;
                }
            }
        }
    }
    // 全幅の帯のすぐ上とすぐ下から、行間とフォントサイズの条件を満たす全幅でない行をたどり、
    // 2 行以下で途切れたら全幅の帯に入れる。帯の間の全幅でない行の続き全体の数で決めると、
    // 全幅の概要の最後の短い行が、すぐ下に続く 2 段組みの本文と一緒に数えられて入らないため。
    let rows = rows_of(lines, &order, same_row);
    let snapshot: Vec<bool> = full.to_vec();
    let row_full = |row: &[usize]| {
        row.iter()
            .all(|&i| snapshot.get(i).copied().unwrap_or(false))
    };
    let row_baseline = |row: &[usize]| row.first().and_then(|&i| lines.get(i)).map(|l| l.baseline);
    let mut absorbed: Vec<usize> = Vec::new();
    for (ri, row) in rows.iter().enumerate() {
        if !row_full(row) {
            continue;
        }
        let (Some(size), Some(base)) = (
            row.first()
                .and_then(|&i| lines.get(i))
                .map(|l| lines::size_mode(input, l)),
            row_baseline(row),
        ) else {
            continue;
        };
        for down in [true, false] {
            let mut chain: Vec<usize> = Vec::new();
            let mut prev = base;
            let mut k = ri;
            loop {
                let next = if down {
                    k.checked_add(1)
                } else {
                    k.checked_sub(1)
                };
                let Some(r) = next.and_then(|n| rows.get(n)) else {
                    break;
                };
                let Some(b) = row_baseline(r) else { break };
                let d = (i64::from(b) - i64::from(prev)).abs();
                let same_size = r.iter().all(|&i| {
                    lines
                        .get(i)
                        .is_some_and(|l| lines::size_mode(input, l) == size)
                });
                if row_full(r) || d > limit || !same_size {
                    break;
                }
                chain.push(next.unwrap_or(k));
                if chain.len() > thresholds::FULL_WIDTH_ABSORB_LINES {
                    break;
                }
                prev = b;
                k = next.unwrap_or(k);
            }
            if chain.len() <= thresholds::FULL_WIDTH_ABSORB_LINES {
                for &c in &chain {
                    absorbed.extend(rows.get(c).into_iter().flatten().copied());
                }
            }
        }
    }
    for i in absorbed {
        if let Some(f) = full.get_mut(i) {
            *f = true;
        }
    }
    // 吸い込んだ行と同じ高さの行も全幅にそろえる（同じ行の断片が別の帯に分かれないように）。
    mark_by_ranges(lines, full, &[]);
}

/// ベースラインの順に並べた行の位置 `order` を、ベースラインの差が `same_row` 以下の断片ごとの行にまとめる。
fn rows_of(lines: &[Line], order: &[usize], same_row: i64) -> Vec<Vec<usize>> {
    let mut rows: Vec<Vec<usize>> = Vec::new();
    let mut first: Option<Coord> = None;
    for &i in order {
        let Some(l) = lines.get(i) else { continue };
        let new_row = first.is_none_or(|b| i64::from(l.baseline) - i64::from(b) > same_row);
        if new_row {
            rows.push(Vec::new());
            first = Some(l.baseline);
        }
        if let Some(r) = rows.last_mut() {
            r.push(i);
        }
    }
    rows
}

/// キャプションの始まりの行と、その続きの行（同じ側で、行間が `limit` 以下で続く行）の位置の列。
fn caption_blocks(
    input: &Input,
    lines: &[Line],
    order: &[usize],
    gap: XRange,
    limit: i64,
) -> Vec<Vec<usize>> {
    let mut out = Vec::new();
    for (p, &i) in order.iter().enumerate() {
        let Some(l) = lines.get(i) else { continue };
        if !caption_start(input, l) {
            continue;
        }
        let s = side(l, gap);
        let mut block = vec![i];
        let mut last = l.baseline;
        for &j in order.get(p + 1..).unwrap_or(&[]) {
            let Some(n) = lines.get(j) else { continue };
            if side(n, gap) != s {
                continue;
            }
            let d = i64::from(n.baseline) - i64::from(last);
            if d > limit || caption_start(input, n) {
                break;
            }
            block.push(j);
            last = n.baseline;
        }
        out.push(block);
    }
    out
}

/// キャプションの始まりの行か（設計書 7 章「図の範囲」「表の範囲」）。
///
/// 行頭が `Figure 番号`、`Fig. 番号`、`Table 番号` で、番号の直後が `:`、`.`、`|`、`—`、`–` のどれかか、
/// 番号で行が終わるか、`Figure 番号` までが太字でその直後の字形が太字でない行。
/// 番号は、数字のほかに付録の接頭辞と枝番を含む形（`3`、`A.1`、`S1`、`2a`）も許す。
pub fn caption_start(input: &Input, line: &Line) -> bool {
    let (text, owners) = lines::line_text_with_glyphs(input, line);
    let rest = if let Some(r) = text.strip_prefix(b"Figure ") {
        r
    } else if let Some(r) = text.strip_prefix(b"Fig. ") {
        r
    } else if let Some(r) = text.strip_prefix(b"Table ") {
        r
    } else {
        return false;
    };
    let n = caption_number_len(rest);
    if n == 0 {
        return false;
    }
    let label_len = text.len() - rest.len() + n;
    let after = text.get(label_len..).unwrap_or(&[]);
    if after.is_empty() {
        return true;
    }
    for p in [&b":"[..], b".", b"|", "—".as_bytes(), "–".as_bytes()] {
        if after.starts_with(p) {
            return true;
        }
    }
    // `Figure 番号` までが太字で、その直後の字形が太字でない。
    let bold = |gi: usize| input.glyph_font(gi).is_some_and(|f| f.bold());
    let label_bold = owners
        .get(..label_len)
        .unwrap_or(&[])
        .iter()
        .flatten()
        .all(|&gi| bold(gi));
    let next = owners
        .get(label_len..)
        .unwrap_or(&[])
        .iter()
        .flatten()
        .next();
    label_bold && next.is_some_and(|&gi| !bold(gi))
}

/// キャプションの番号（`3`、`A.1`、`S1`、`2a`）のバイト数。番号でなければ 0。
fn caption_number_len(s: &[u8]) -> usize {
    let mut i = 0;
    let upper = s.first().is_some_and(u8::is_ascii_uppercase);
    if upper {
        i = 1;
    }
    let digits = |from: usize| {
        s.get(from..)
            .unwrap_or(&[])
            .iter()
            .take_while(|b| b.is_ascii_digit())
            .count()
    };
    let d = digits(i);
    if d == 0 && !upper {
        return 0;
    }
    i += d;
    // 枝番（`.1`）を続ける。
    loop {
        if s.get(i) == Some(&b'.') {
            let d = digits(i + 1);
            if d > 0 {
                i += 1 + d;
                continue;
            }
        }
        break;
    }
    if i == 1 && upper {
        // 英字 1 文字だけ（`A`）は番号にしない。
        return 0;
    }
    if s.get(i).is_some_and(u8::is_ascii_lowercase)
        && !s.get(i + 1).is_some_and(u8::is_ascii_alphabetic)
    {
        i += 1;
    }
    i
}

/// 手順 4、5：全幅の印から帯を作り、全幅でない帯は段に分ける。
fn split_bands(
    input: &Input,
    page: usize,
    lines: Vec<Line>,
    full: &[bool],
    gap: XRange,
    body_size: i32,
) -> Vec<Band> {
    let width = input.pages.get(page).map_or(0, |p| p.width);
    let height = input.pages.get(page).map_or(0, |p| p.height);
    let order = by_baseline(&lines);
    let mut slots: Vec<Option<Line>> = lines.into_iter().map(Some).collect();
    let mut bands = Vec::new();
    let mut k = 0;
    while k < order.len() {
        let flag = order
            .get(k)
            .and_then(|&i| full.get(i))
            .copied()
            .unwrap_or(false);
        let mut members = Vec::new();
        while k < order.len() {
            let Some(&i) = order.get(k) else { break };
            if full.get(i).copied().unwrap_or(false) != flag {
                break;
            }
            if let Some(l) = slots.get_mut(i).and_then(Option::take) {
                members.push(l);
            }
            k += 1;
        }
        if members.is_empty() {
            continue;
        }
        if flag {
            bands.extend(wrap::full_width_bands(input, page, members, body_size));
        } else {
            bands.push(Band {
                full_width: false,
                columns: split_columns(input, members, gap, width, height, body_size),
            });
        }
    }
    bands
}

/// 手順 5：全幅でない帯の行を段に分ける。帯の中の行だけで x のヒストグラムを作り、
/// 候補の区間を覆う行が 0 ならその中央を、0 でなければ中央 3 分の 1 の中で覆う行が 0 の幅 8 pt 以上の区間の中央を、段の境にする。
/// 手順 3 と同じく、ヘッダーとフッターの範囲の行はヒストグラムに数えない。
fn split_columns(
    input: &Input,
    members: Vec<Line>,
    gap: XRange,
    width: Coord,
    height: Coord,
    body_size: i32,
) -> Vec<Column> {
    let range = search_range(width);
    let counted: Vec<&Line> = members
        .iter()
        .filter(|l| !in_furniture_zone(l, height))
        .collect();
    let hist = histogram(counted.iter().map(|l| &l.bbox), range);
    let gap_clear = !counted.iter().any(|l| gap.crosses(&l.bbox));
    let zero_runs = if gap_clear {
        Vec::new()
    } else {
        runs_at_most(&hist, 0, range)
    };
    let mut borders: Vec<Coord> = if gap_clear {
        vec![gap.center()]
    } else {
        zero_runs.iter().map(XRange::center).collect()
    };
    borders.sort_unstable();
    borders.dedup();
    let mut buckets: Vec<Vec<Line>> = vec![Vec::new(); borders.len() + 1];
    for l in members {
        let (cx, _) = center(&l.bbox);
        let k = borders.iter().take_while(|&&b| cx >= b).count();
        if let Some(bucket) = buckets.get_mut(k) {
            bucket.push(l);
        }
    }
    buckets
        .into_iter()
        .filter(|b| !b.is_empty())
        .map(|b| make_column(input, b, body_size))
        .collect()
}

/// 1 つの段の断片をつなぎ直し、上から下に並べた段にする（手順 5）。
fn make_column(input: &Input, fragments: Vec<Line>, body_size: i32) -> Column {
    let lines = join_fragments(input, fragments, body_size);
    let x_min = lines.iter().map(|l| l.bbox.x).min().unwrap_or(0);
    let x_max = lines.iter().map(|l| l.bbox.right()).max().unwrap_or(0);
    Column {
        x_min,
        x_max,
        lines,
    }
}

/// 同じ段の中で、基準の字形の縦の範囲が背の低いほうの高さの半分以上重なり、ベースラインの差が本文のフォントサイズの
/// 0.2 倍以下の断片を 1 つの行につなぐ（手順 5）。わずかに重なるだけの上下の行の断片を、1 つの行にしないため。
pub fn join_fragments(input: &Input, mut fragments: Vec<Line>, body_size: i32) -> Vec<Line> {
    lines::sort_lines(&mut fragments);
    let limit = thresholds::FRAGMENT_BASELINE_JOIN.of(body_size);
    // つなぐ先の行ごとに、基準の字形（最もフォントサイズの大きい字形）のベースライン、縦の範囲、フォントサイズと、
    // つなぐ断片の位置を集め、最後に 1 回だけ行を作る。断片をつなぐたびに行を作り直すと、
    // 1 本の行に断片が多いときに、断片の数の 2 乗に比例する時間がかかるため。
    struct Group {
        baseline: Coord,
        rect: Option<Rect>,
        size: Coord,
        members: Vec<usize>,
    }
    let mut groups: Vec<Group> = Vec::new();
    for (fi, f) in fragments.iter().enumerate() {
        let base = lines::base_glyph(input, f);
        let base_f = base.map(|g| g.rect());
        let mut target = None;
        for (k, m) in groups.iter().enumerate().rev() {
            let d = i64::from(f.baseline) - i64::from(m.baseline);
            // 断片はベースラインの順に並べたが、行の基準のベースラインは、つないだ断片の分（最大で limit）だけ下にずれうる。
            // そのずれを見込んで、2 倍より上の行で打ち切る。
            if d > limit.saturating_mul(2) {
                break;
            }
            let overlap = match (base_f, m.rect) {
                (Some(a), Some(b)) => lines::overlaps_enough(&a, &b),
                _ => false,
            };
            if overlap && d.abs() <= limit {
                target = Some(k);
                break;
            }
        }
        match target.and_then(|k| groups.get_mut(k)) {
            Some(m) => {
                m.members.push(fi);
                if f.size > m.size {
                    m.baseline = f.baseline;
                    m.rect = base_f;
                    m.size = f.size;
                }
            }
            None => groups.push(Group {
                baseline: f.baseline,
                rect: base_f,
                size: f.size,
                members: vec![fi],
            }),
        }
    }
    let mut slots: Vec<Option<Line>> = fragments.into_iter().map(Some).collect();
    let mut out: Vec<Line> = Vec::with_capacity(groups.len());
    for g in groups {
        let mut parts: Vec<Line> = g
            .members
            .iter()
            .filter_map(|&fi| slots.get_mut(fi).and_then(Option::take))
            .collect();
        if parts.len() == 1 {
            out.extend(parts.pop());
            continue;
        }
        let page = parts.first().map_or(0, |l| l.page);
        let glyphs: Vec<usize> = parts.into_iter().flat_map(|l| l.glyphs).collect();
        out.extend(lines::make_line(input, page, glyphs));
    }
    lines::sort_lines(&mut out);
    out
}

mod wrap;

#[cfg(test)]
mod tests;
