//! ヘッダー、フッター、ページ番号を除き、段を読み順に並べる（設計書 7 章「段組みと読み順の復元」の 5、6）。
//!
//! 担当：コアの文字の流れ。
//!
//! [`glyph_partition`] は ADR-0006 の証明の候補 3 の対象で、Aeneas が扱える書き方（設計書 4 章「コアの書き方」）で書く。
//! ヘッダー、フッター、余白の数字だけの行の判定は、制約をかけない [`reading_order`] の側で行い、[`glyph_partition`] は結果を振り分けるだけにする。

use crate::lines;
use crate::thresholds;
use crate::types::{ColumnLines, Coord, Input, Line, PageLayout, ReadingOrder};
use std::collections::{BTreeMap, BTreeSet};

/// 全ページの帯と段から読み順を作る。
///
/// - 入力：検査済みの `input` と、ページの順に並べた [`crate::layout::layout_page`] の出力。
/// - 出力：段を読む順（ページの順、帯は上から下、帯の中では左の段から右の段）に並べた [`ReadingOrder`]。
///   ヘッダー、フッター、ページ番号の行と、版面の左右の外にある数字だけの行は段から外し、その字形を `furniture` に入れる（手順 6）。
///   ページの上端と下端の行の重なりで除いた行より外側の行と、1 ページ目の題名より上の上端の重なりの本文より小さい行も除く。
///   行のなくなった段は消す。
///   `columns` の行の字形、`outside`、`furniture` を合わせると、入力の字形の番号 0〜n−1 をちょうど 1 回ずつ含む
///   （[`glyph_partition`] と proptest で確かめる）。
pub fn reading_order(input: &Input, pages: Vec<PageLayout>) -> ReadingOrder {
    // 本文のフォントサイズは全文書の字形から求めるので、ページごとに求め直さず 1 回だけ求める。
    let body = lines::body_font_size(input);
    let same_row = thresholds::FRAGMENT_BASELINE_JOIN.of(body);
    let stacks: Vec<EdgeStacks> = pages
        .iter()
        .map(|layout| edge_stacks(input, layout, same_row, body))
        .collect();
    let furniture = furniture_keys(input, &pages, &stacks, same_row);
    let block = text_block(input, &pages);
    let title_top = first_page_title_top(input, &pages);
    let mut order = ReadingOrder::default();
    for (layout, stack) in pages.into_iter().zip(stacks.iter()) {
        let removed = removed_lines(
            input,
            &layout,
            stack,
            &furniture,
            margin_limits(input, layout.page, block, body),
            title_top.filter(|_| layout.page == 0),
            body,
        );
        order.outside.extend(layout.outside);
        for band in layout.bands {
            for column in band.columns {
                let mut kept = Vec::with_capacity(column.lines.len());
                for line in column.lines {
                    if line_key(&line).is_some_and(|k| removed.contains(&k)) {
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

/// 行を表す番号（最初の字形の番号）。字形のない行は `None`。
fn line_key(line: &Line) -> Option<usize> {
    line.glyphs.first().copied()
}

/// ページの行（帯と段の順）。
fn page_lines(layout: &PageLayout) -> impl Iterator<Item = &Line> {
    layout
        .bands
        .iter()
        .flat_map(|b| b.columns.iter())
        .flat_map(|c| c.lines.iter())
}

/// ページの中で除く行の番号（[`line_key`]）の集合（手順 6）。
///
/// ヘッダーとフッターの候補で、数字だけの行か、`furniture` の文字列に当たる行と、版面の左右の外にある数字だけの行を除く。
/// さらに、行の重なりの中で除いた行より外側の重なりの行と、1 ページ目では題名より上にある上端の重なりの候補の行のうち
/// 本文より小さい行（`title_top` は題名の行の上端。1 ページ目でなければ `None`）も除く。
fn removed_lines(
    input: &Input,
    layout: &PageLayout,
    stack: &EdgeStacks,
    furniture: &BTreeSet<Vec<u8>>,
    block: Option<(Coord, Coord)>,
    title_top: Option<Coord>,
    body: Coord,
) -> BTreeSet<usize> {
    let same_row = thresholds::FRAGMENT_BASELINE_JOIN.of(body);
    let outer = outer_baselines(layout);
    let mut removed = BTreeSet::new();
    // 除いた行のうち、上端の重なりで最も内側（下）のベースラインと、下端の重なりで最も内側（上）のベースライン。
    let mut top_cut: Option<Coord> = None;
    let mut bottom_cut: Option<Coord> = None;
    let mut top_candidates: Vec<(usize, Coord)> = Vec::new();
    for line in page_lines(layout) {
        let Some(k) = line_key(line) else {
            continue;
        };
        let zone = zone_key(input, line, outer, same_row, stack);
        // 題名より上で除くのは、本文より小さい行に限る（重なりの上へ続く行と同じ条件）。
        // Attention Is All You Need の題名の上の 12 pt の許諾の文の 1 行目は最も上の行なので重なりに入るが、
        // ランニングヘッダーではなく、題名の脚注にするため（設計書 7 章「段組みと読み順の復元」の 6）。
        if zone.is_some() && stack.top.contains(&k) && lines::size_mode(input, line) < body {
            top_candidates.push((k, line.baseline));
        }
        // 数字だけの行を繰り返しなしで除くのは、6% の範囲にあるか、版面の左右の外にあるときだけにする。
        // 6〜12% の範囲では、下端に置いた数字の表の最後の行のような本文の行がページの最も下の行になるため。
        let remove = match zone {
            Some(key) => {
                (key.digits_only && (key.near || lone_page_number(input, line, body)))
                    || furniture.contains(&key.text)
            }
            None => false,
        } || (block.is_some_and(|b| outside_block(line, b))
            && single_number(&lines::line_text(input, line)));
        if !remove {
            continue;
        }
        removed.insert(k);
        if stack.top.contains(&k) {
            top_cut = Some(top_cut.map_or(line.baseline, |c| c.max(line.baseline)));
        }
        if stack.bottom.contains(&k) {
            bottom_cut = Some(bottom_cut.map_or(line.baseline, |c| c.min(line.baseline)));
        }
    }
    // 重なりの中で、除いた行より外側（ページの端の側）の行も除く。
    // Kim18a の 1 ページ目の著作権の欄では、2 行目と 3 行目の折り返しがほかのページと違い、繰り返しの条件で除けないため。
    for line in page_lines(layout) {
        let Some(k) = line_key(line) else {
            continue;
        };
        let beyond_top = stack.top.contains(&k) && top_cut.is_some_and(|c| line.baseline < c);
        let beyond_bottom =
            stack.bottom.contains(&k) && bottom_cut.is_some_and(|c| line.baseline > c);
        if beyond_top || beyond_bottom {
            removed.insert(k);
        }
    }
    // 1 ページ目の題名より上にある上端の重なりの候補（1 ページ目にだけ刷る学会の名前と巻と号のランニングヘッダー）。
    if let Some(top) = title_top {
        for (k, baseline) in top_candidates {
            if baseline < top {
                removed.insert(k);
            }
        }
    }
    removed
}

/// ページの上端と下端の行の重なり（手順 6）。行は [`line_key`] で表す。
#[derive(Debug, Default)]
struct EdgeStacks {
    top: BTreeSet<usize>,
    bottom: BTreeSet<usize>,
}

/// ページの上端と下端の行の重なりを求める（手順 6）。
///
/// 下端の重なりは、ページの最も下の行（ベースラインの最大値から `same_row` 以内）と、そこから上へ続く行である。
/// 上へ続く行は、1 つ下の重なりの行とのベースラインの差が 2 行のフォントサイズの大きいほうの 1.5 倍以内で、
/// フォントサイズ（行の字形の最頻値）が本文より小さく、中心が下端から 20% の範囲にある行とする。
/// 最も下の行の中心が 12% の範囲になければ、上へは続けない。上端も向きを逆にして同じく求める。
/// 本文より小さい行に限るのは、段の最後の短い本文の行（`of a line.` など）を重なりに入れないため。
///
/// `body` は本文のフォントサイズ（[`lines::body_font_size`]）。
fn edge_stacks(input: &Input, layout: &PageLayout, same_row: i64, body: Coord) -> EdgeStacks {
    let Some(height) = input.pages.get(layout.page).map(|p| p.height) else {
        return EdgeStacks::default();
    };
    // (ベースライン, 中心の y, フォントサイズ, 行の番号)
    let mut rows: Vec<(Coord, i64, Coord, usize)> = page_lines(layout)
        .filter_map(|l| {
            let k = line_key(l)?;
            Some((
                l.baseline,
                i64::from(lines::center(&l.bbox).1),
                lines::size_mode(input, l),
                k,
            ))
        })
        .collect();
    rows.sort_unstable();
    let far = thresholds::FURNITURE_BAND.of(height);
    let reach = thresholds::PAGE_NUMBER_BAND.of(height);
    let h = i64::from(height);
    let top = stack_from(&rows, same_row, body, |cy| cy < far, |cy| cy < reach);
    rows.reverse();
    let bottom = stack_from(
        &rows,
        same_row,
        body,
        |cy| h - cy < far,
        |cy| h - cy < reach,
    );
    EdgeStacks { top, bottom }
}

/// ページの端に近い順に並べた行から、行の重なりを求める（[`edge_stacks`]）。
///
/// `in_far` は中心が 12% の範囲にあるか、`in_reach` は 20% の範囲にあるか。
fn stack_from(
    rows: &[(Coord, i64, Coord, usize)],
    same_row: i64,
    body: Coord,
    in_far: impl Fn(i64) -> bool,
    in_reach: impl Fn(i64) -> bool,
) -> BTreeSet<usize> {
    let mut out = BTreeSet::new();
    let Some(&(edge, _, _, _)) = rows.first() else {
        return out;
    };
    let mut i = 0;
    let mut outer_in_far = false;
    let mut prev: Option<(Coord, Coord)> = None;
    // ページの最も外側の行（ベースラインの差が same_row 以内）。
    while let Some(&(base, cy, size, k)) = rows.get(i) {
        if (i64::from(base) - i64::from(edge)).abs() > same_row {
            break;
        }
        out.insert(k);
        outer_in_far |= in_far(cy);
        prev = Some((base, size));
        i += 1;
    }
    if !outer_in_far {
        return out;
    }
    // 内側へ続く行。
    while let (Some(&(base, cy, size, k)), Some((pb, ps))) = (rows.get(i), prev) {
        let gap = (i64::from(base) - i64::from(pb)).abs();
        let close = thresholds::FURNITURE_STACK_SPACING.le(gap, i64::from(size.max(ps)));
        if !close || size >= body || !in_reach(cy) {
            break;
        }
        out.insert(k);
        prev = Some((base, size));
        i += 1;
    }
    out
}

/// 1 ページ目の題名の行の上端（手順 6。「目次と見出し」の「題名、著者、概要」と同じ題名の決め方）。
///
/// 1 ページ目の上半分で、フォントサイズ（行の字形の最頻値）が最も大きく、本文より 1 pt 以上大きい行のうち、最も上の行の上端。
/// そういう行がなければ `None`。
fn first_page_title_top(input: &Input, pages: &[PageLayout]) -> Option<Coord> {
    let layout = pages.iter().find(|l| l.page == 0)?;
    let half = input.pages.first()?.height / 2;
    let body = lines::body_font_size(input);
    let mut best: Option<(Coord, Coord)> = None;
    for line in page_lines(layout) {
        if lines::center(&line.bbox).1 >= half {
            continue;
        }
        let size = lines::size_mode(input, line);
        best = match best {
            Some((s, top)) if s > size || (s == size && top <= line.bbox.y) => Some((s, top)),
            _ => Some((size, line.bbox.y)),
        };
    }
    let (size, top) = best?;
    (i64::from(size) - i64::from(body) >= i64::from(thresholds::HEADING_SIZE_DIFF)).then_some(top)
}

/// 版面の左右（左端の最小値、右端の最大値）。文字を含む段の行で求める（手順 6）。
/// 文字を含む行がなければ `None`。
fn text_block(input: &Input, pages: &[PageLayout]) -> Option<(Coord, Coord)> {
    let mut block: Option<(Coord, Coord)> = None;
    for layout in pages {
        for band in &layout.bands {
            for column in &band.columns {
                for line in &column.lines {
                    // 本文のフォントサイズの行だけでは決めない。本文のフォントサイズが参考文献の小さい字のサイズになる文書で、
                    // 参考文献が片方の段だけにあると、版面がその段になり、もう片方の段の数字だけの行が消えるため。
                    if !has_letter(&lines::line_text(input, line)) {
                        continue;
                    }
                    let (x, right) = (line.bbox.x, line.bbox.right());
                    block = Some(match block {
                        None => (x, right),
                        Some((a, b)) => (a.min(x), b.max(right)),
                    });
                }
            }
        }
    }
    block
}

/// 行が `limits`（[`margin_limits`]）の左右の外にあるか（行の右端が左の境以下か、行の左端が右の境以上）。
fn outside_block(line: &Line, (left, right): (Coord, Coord)) -> bool {
    line.bbox.right() <= left || line.bbox.x >= right
}

/// 版面の左右の外にある数字だけの行を除くときの、ページごとの左右の境（手順 6）。
///
/// 版面（[`text_block`]）の左右を、本文のフォントサイズ（`body`）だけ外へ広げた位置とする。
/// 右寄せした数字の列が版面の端のすぐ外に少しはみ出しただけで消えないようにするため。
/// 版面の幅がそのページの横幅の 1/3 に満たないときは、版面を信用せず `None` にする
/// （文字を含む行が短い列見出しだけの、罫線のない数字の表で、数字の列を消さないため）。
fn margin_limits(
    input: &Input,
    page: usize,
    block: Option<(Coord, Coord)>,
    body: Coord,
) -> Option<(Coord, Coord)> {
    let (left, right) = block?;
    let page_width = input.pages.get(page)?.width;
    let width = i64::from(right) - i64::from(left);
    if !thresholds::MARGIN_DIGITS_BLOCK_MIN.ge(width, i64::from(page_width)) {
        return None;
    }
    let gap = thresholds::MARGIN_DIGITS_GAP.of(body);
    let clamp = |v: i64| Coord::try_from(v).unwrap_or(if v < 0 { Coord::MIN } else { Coord::MAX });
    Some((clamp(i64::from(left) - gap), clamp(i64::from(right) + gap)))
}

/// 1 ページだけの文書で、行が空白を含まない 1 つの数字で、行の横の中央がページの横の中央から本文のフォントサイズ以内にあるか（手順 6）。
///
/// 1 ページだけの文書では、ほかのページとの繰り返しでページ番号を見分けられないため、ページの中央に置いた 1 つの数字をページ番号とみなす。
/// 表の行（`2019 128 7`）のように空白で区切った数字の列と、左右に寄せた数字は除かない。
fn lone_page_number(input: &Input, line: &Line, body: Coord) -> bool {
    if input.pages.len() != 1 {
        return false;
    }
    let Some(page) = input.pages.get(line.page) else {
        return false;
    };
    let text = lines::line_text(input, line);
    if text.contains(&b' ') {
        return false;
    }
    let (cx, _) = lines::center(&line.bbox);
    (i64::from(cx) - i64::from(page.width / 2)).abs() <= i64::from(body)
}

/// 空白を含まない、数字だけの文字列か（版面の左右の外の論文番号のタブ。手順 6）。
/// 空白で区切った数字の列（見出しのない数字の表の行）は、文字の行より右にあっても本文なので除かない。
fn single_number(text: &[u8]) -> bool {
    !text.contains(&b' ') && digits_only(text)
}

/// 文字（Unicode の字母）を 1 つ以上含む文字列か。数字、空白、記号だけの文字列は含まない。
fn has_letter(text: &[u8]) -> bool {
    String::from_utf8_lossy(text)
        .chars()
        .any(char::is_alphabetic)
}

/// 数字と空白だけで、数字を 1 つ以上含む文字列か。
fn digits_only(text: &[u8]) -> bool {
    text.iter().any(u8::is_ascii_digit) && text.iter().all(|b| b.is_ascii_digit() || *b == b' ')
}

/// ヘッダーとフッターの範囲にある行の、比べるための文字列。
#[derive(Debug, PartialEq, Eq)]
struct ZoneKey {
    /// 数字の続きを 1 つの記号（`#`）に置き換え、合字を分けた文字列。
    text: Vec<u8>,
    /// 数字（と空白）だけの行か。
    digits_only: bool,
    /// 上端か下端からページの高さの 6% の範囲にあるか。
    near: bool,
}

/// ページの行のベースラインの最小値と最大値（ページの最も上の行と最も下の行）。行がなければ `None`。
fn outer_baselines(layout: &PageLayout) -> Option<(Coord, Coord)> {
    let mut out: Option<(Coord, Coord)> = None;
    for line in layout
        .bands
        .iter()
        .flat_map(|b| b.columns.iter())
        .flat_map(|c| c.lines.iter())
    {
        let b = line.baseline;
        out = Some(match out {
            None => (b, b),
            Some((lo, hi)) => (lo.min(b), hi.max(b)),
        });
    }
    out
}

/// 行がヘッダーとフッターの候補なら、比べるための文字列を返す（手順 6）。
///
/// 候補は、ページの上端か下端からページの高さの 6% の範囲にある行と、12% の範囲にあってページの上端か下端の行の重なり
/// （[`edge_stacks`]。ページの最も上か最も下の行と、そこから内側へ続く本文より小さい行）に入る行と、
/// 重なりの内側へ続けた行（20% の範囲まで）である。範囲にあるかは、行の外接矩形の中心で決める。
/// 6% より内側では重なりに限るのは、段の最後の行のような本文の短い行（`of a line.` など）が、
/// 下端の近くで偶然ほかのページと同じ文字列になったときに除かないため。
/// `outer` はページの行のベースラインの最小値と最大値（[`outer_baselines`]）。ページの最も上か最も下の行は、ここから求める。
/// 6% の範囲にあるかを `near` に入れる。数字だけの行を繰り返しなしで除くのは、その範囲に限るため。
fn zone_key(
    input: &Input,
    line: &Line,
    outer: Option<(Coord, Coord)>,
    same_row: i64,
    stack: &EdgeStacks,
) -> Option<ZoneKey> {
    let height = input.pages.get(line.page)?.height;
    let (_, cy) = lines::center(&line.bbox);
    let cy = i64::from(cy);
    let from_bottom = i64::from(height) - cy;
    let near = thresholds::HEADER_FOOTER_BAND.of(height);
    let far = thresholds::FURNITURE_BAND.of(height);
    let base = i64::from(line.baseline);
    let topmost = outer.is_some_and(|(lo, _)| base - i64::from(lo) <= same_row);
    let bottommost = outer.is_some_and(|(_, hi)| i64::from(hi) - base <= same_row);
    let page_number_band = thresholds::PAGE_NUMBER_BAND.of(height);
    let in_near = cy < near || from_bottom < near;
    let key = line_key(line);
    let in_top = key.is_some_and(|k| stack.top.contains(&k));
    let in_bottom = key.is_some_and(|k| stack.bottom.contains(&k));
    // 重なりの内側へ続けた行は、12〜20% の範囲にあっても候補にする（edge_stacks が 20% の範囲に限って続ける）。
    let inner = (in_top && !topmost) || (in_bottom && !bottommost);
    let candidate = in_near || (cy < far && in_top) || (from_bottom < far && in_bottom) || inner;
    let outer_in_page_number_band =
        (cy < page_number_band && topmost) || (from_bottom < page_number_band && bottommost);
    if !candidate && !outer_in_page_number_band {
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
    let digits_only = digits > 0 && others == 0;
    // 12〜20% の範囲では、ページの最も上か最も下の数字だけの行（ページ番号）だけを候補にする。
    // 標準の `article` の 1 段組みのページ番号は、US Letter でも A4 でも下端から約 16.5% にあり、12% の範囲に入らないため。
    // 繰り返しのない数字だけの行は除かない（near が偽なので、furniture_keys の条件に当たるときだけ除く）。
    if !candidate && !digits_only {
        return None;
    }
    Some(ZoneKey {
        text,
        digits_only,
        near: in_near,
    })
}

/// ヘッダーとフッターとして除く文字列の集合（手順 6 の 2 つ目と 3 つ目の条件）。
///
/// - 半分以上のページ（2 ページ以上）に、同じ文字列で現れる。
/// - 偶数のページだけか奇数のページだけで数えて、その半分以上（2 ページ以上）に同じ文字列で現れる。
fn furniture_keys(
    input: &Input,
    pages: &[PageLayout],
    stacks: &[EdgeStacks],
    same_row: i64,
) -> BTreeSet<Vec<u8>> {
    // 文字列ごとに、現れたページの番号の集合。
    let mut seen: BTreeMap<Vec<u8>, BTreeSet<usize>> = BTreeMap::new();
    for (layout, stack) in pages.iter().zip(stacks) {
        let outer = outer_baselines(layout);
        for line in page_lines(layout) {
            if let Some(key) = zone_key(input, line, outer, same_row, stack) {
                seen.entry(key.text).or_default().insert(layout.page);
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
