//! 全幅の帯の中で、本文を横に回り込ませた図と表（wrapfigure、wraptable）の縦の範囲を、2 段の帯に分ける
//! （設計書 7 章「段組みと読み順の復元」の 4 の最後の箇条）。
//!
//! 1 段のページの右に寄せた図と表では、横の本文の行とキャプションや表のセルの行が同じ高さに並ぶ。
//! 1 段のまま行をつなぐと、本文の行と表のセルが 1 つの行になり、キャプションの行が本文の行の間に交互に入るため。

use super::{in_furniture_zone, make_column};
use crate::thresholds;
use crate::types::{Band, Coord, Input, Line, Rect};

/// 回り込みの元にする要素（ImageRef、PathBox、左右の端のそろった横長の Rule の組）。
fn float_boxes(input: &Input, page: usize, height: Coord, body_size: i32) -> Vec<Rect> {
    let Some(info) = input.pages.get(page) else {
        return Vec::new();
    };
    let big = |r: &Rect| {
        thresholds::UNCAPTIONED_IMAGE_MIN.ge(i64::from(r.w), i64::from(body_size))
            && thresholds::UNCAPTIONED_IMAGE_MIN.ge(i64::from(r.h), i64::from(body_size))
    };
    let mut out: Vec<Rect> = input
        .images
        .get(info.images.range())
        .unwrap_or(&[])
        .iter()
        .map(|m| m.rect)
        .chain(
            input
                .paths
                .get(info.paths.range())
                .unwrap_or(&[])
                .iter()
                .map(|p| p.rect),
        )
        .filter(big)
        .collect();
    // 表の罫線：左右の端のずれが本文のフォントサイズ以内の横長の Rule が 2 本以上あれば、その外接矩形を表とみなす。
    let mut rules: Vec<Rect> = input
        .rules
        .get(info.rules.range())
        .unwrap_or(&[])
        .iter()
        .map(|r| r.rect)
        .filter(|r| r.w > r.h)
        .collect();
    rules.sort_by_key(|r| (r.y, r.x));
    let tol = i64::from(body_size);
    let mut used = vec![false; rules.len()];
    for i in 0..rules.len() {
        if used.get(i).copied().unwrap_or(true) {
            continue;
        }
        let Some(first) = rules.get(i).copied() else {
            continue;
        };
        let mut rect = first;
        let mut n = 0usize;
        for (j, r) in rules.iter().enumerate().skip(i) {
            let aligned = (i64::from(r.x) - i64::from(first.x)).abs() <= tol
                && (i64::from(r.right()) - i64::from(first.right())).abs() <= tol;
            if aligned && !used.get(j).copied().unwrap_or(true) {
                if let Some(u) = used.get_mut(j) {
                    *u = true;
                }
                rect = rect.union(r);
                n += 1;
            }
        }
        if n >= 2 {
            out.push(rect);
        }
    }
    out.retain(|r| {
        let cy = i64::from(r.y) + i64::from(r.h) / 2;
        let band = thresholds::HEADER_FOOTER_BAND.of(height);
        cy > band && cy < i64::from(height) - band
    });
    out
}

/// 行の断片の、回り込みの境 `boundary` に対する側。
#[derive(Clone, Copy, PartialEq, Eq)]
enum Side {
    /// 本文の側。
    Text,
    /// 図や表の側。
    Float,
    /// 境を横切る。
    Crossing,
}

/// 回り込みの範囲（縦の範囲と、本文の側と図の側を分ける境）。
struct Wrap {
    top: Coord,
    bottom: Coord,
    boundary: Coord,
    /// 図や表が右にあるか。
    float_right: bool,
}

impl Wrap {
    fn side(&self, l: &Line, tol: Coord) -> Side {
        let b = &l.bbox;
        if self.float_right {
            if b.right() <= self.boundary {
                Side::Text
            } else if b.x >= self.boundary.saturating_sub(tol) {
                Side::Float
            } else {
                Side::Crossing
            }
        } else if b.x >= self.boundary {
            Side::Text
        } else if b.right() <= self.boundary.saturating_add(tol) {
            Side::Float
        } else {
            Side::Crossing
        }
    }

    fn contains(&self, l: &Line) -> bool {
        let cy = l.bbox.y.saturating_add(l.bbox.h / 2);
        cy >= self.top && cy <= self.bottom
    }
}

/// 要素 `f` を元にした回り込みの範囲。条件に合わなければ `None`。
///
/// - 要素が帯の片側に寄り、反対側に帯の幅の 4 分の 1 以上の空きがある。
/// - 要素の縦の範囲から上下へ、要素の側にある断片（キャプション、表のセル）をたどって範囲を広げる。
///   本文の側の断片は飛ばし、境を横切る断片か、本文のフォントサイズの 2 倍を超える空きで止める。
/// - 範囲の中に境を横切る断片がなく、本文の側に本文のフォントサイズの断片が 5 行以上ある。
fn wrap_of(f: &Rect, fragments: &[&Line], body_size: i32) -> Option<Wrap> {
    let left = fragments.iter().map(|l| l.bbox.x).min()?;
    let right = fragments.iter().map(|l| l.bbox.right()).max()?;
    let width = i64::from(right) - i64::from(left);
    let tol = Coord::try_from(thresholds::PARAGRAPH_INDENT.of(body_size)).unwrap_or(0);
    let room_left = i64::from(f.x) - i64::from(left);
    let room_right = i64::from(right) - i64::from(f.right());
    let enough = |room: i64| thresholds::WRAP_TEXT_MIN_WIDTH.ge(room, width);
    let float_right = if enough(room_left) && room_right <= i64::from(body_size) {
        true
    } else if enough(room_right) && room_left <= i64::from(body_size) {
        false
    } else {
        return None;
    };
    let mut wrap = Wrap {
        top: f.y,
        bottom: f.bottom(),
        boundary: if float_right { f.x } else { f.right() },
        float_right,
    };
    let gap = thresholds::WRAP_CAPTION_GAP.of(body_size);
    // 下へ広げる。
    let mut below: Vec<&&Line> = fragments
        .iter()
        .filter(|l| l.bbox.y.saturating_add(l.bbox.h / 2) > wrap.bottom)
        .collect();
    below.sort_by_key(|l| l.bbox.y);
    for l in below {
        match wrap.side(l, tol) {
            Side::Text => continue,
            Side::Crossing => break,
            Side::Float => {
                if i64::from(l.bbox.y) - i64::from(wrap.bottom) > gap {
                    break;
                }
                wrap.bottom = wrap.bottom.max(l.bbox.bottom());
            }
        }
    }
    // 上へ広げる。
    let mut above: Vec<&&Line> = fragments
        .iter()
        .filter(|l| l.bbox.y.saturating_add(l.bbox.h / 2) < wrap.top)
        .collect();
    above.sort_by_key(|l| core::cmp::Reverse(l.bbox.bottom()));
    for l in above {
        match wrap.side(l, tol) {
            Side::Text => continue,
            Side::Crossing => break,
            Side::Float => {
                if i64::from(wrap.top) - i64::from(l.bbox.bottom()) > gap {
                    break;
                }
                wrap.top = wrap.top.min(l.bbox.y);
            }
        }
    }
    let inside: Vec<&&Line> = fragments.iter().filter(|l| wrap.contains(l)).collect();
    if inside.iter().any(|l| wrap.side(l, tol) == Side::Crossing) {
        return None;
    }
    let text_rows = inside
        .iter()
        .filter(|l| wrap.side(l, tol) == Side::Text && l.size == body_size)
        .count();
    if text_rows < thresholds::LEFT_COLUMN_MIN_LINES {
        return None;
    }
    Some(wrap)
}

/// 全幅の帯の行の断片 `fragments` を、回り込みの範囲ごとに 2 段の帯に分けた帯の列にする。
/// 回り込みの範囲がなければ、全幅の帯 1 つにする（これまでと同じ）。
pub(super) fn full_width_bands(
    input: &Input,
    page: usize,
    fragments: Vec<Line>,
    body_size: i32,
) -> Vec<Band> {
    let height = input.pages.get(page).map_or(0, |p| p.height);
    let tol = Coord::try_from(thresholds::PARAGRAPH_INDENT.of(body_size)).unwrap_or(0);
    let mut wraps: Vec<Wrap> = Vec::new();
    {
        let body: Vec<&Line> = fragments
            .iter()
            .filter(|l| !in_furniture_zone(l, height))
            .collect();
        for f in float_boxes(input, page, height, body_size) {
            if let Some(w) = wrap_of(&f, &body, body_size)
                && !wraps.iter().any(|o| o.top <= w.bottom && w.top <= o.bottom)
            {
                wraps.push(w);
            }
        }
    }
    if wraps.is_empty() {
        return vec![Band {
            full_width: true,
            columns: vec![make_column(input, fragments, body_size)],
        }];
    }
    wraps.sort_by_key(|w| w.top);
    // 断片を、上から順に、全幅の帯か回り込みの範囲に振り分ける。
    let mut sorted = fragments;
    sorted.sort_by_key(|l| (l.bbox.y.saturating_add(l.bbox.h / 2), l.bbox.x));
    let mut bands: Vec<Band> = Vec::new();
    let mut full: Vec<Line> = Vec::new();
    let mut text: Vec<Line> = Vec::new();
    let mut float: Vec<Line> = Vec::new();
    let mut current: Option<usize> = None;
    let flush_wrap =
        |bands: &mut Vec<Band>, text: &mut Vec<Line>, float: &mut Vec<Line>, w: &Wrap| {
            let t = make_column(input, core::mem::take(text), body_size);
            let f = make_column(input, core::mem::take(float), body_size);
            let mut columns = vec![t, f];
            if !w.float_right {
                columns.reverse();
            }
            columns.retain(|c| !c.lines.is_empty());
            if !columns.is_empty() {
                bands.push(Band {
                    full_width: false,
                    columns,
                });
            }
        };
    for l in sorted {
        let hit = wraps.iter().position(|w| w.contains(&l));
        if hit != current {
            if let Some(w) = current.and_then(|k| wraps.get(k)) {
                flush_wrap(&mut bands, &mut text, &mut float, w);
            } else if !full.is_empty() {
                bands.push(Band {
                    full_width: true,
                    columns: vec![make_column(input, core::mem::take(&mut full), body_size)],
                });
            }
            current = hit;
        }
        match hit.and_then(|k| wraps.get(k)) {
            Some(w) => {
                if w.side(&l, tol) == Side::Text {
                    text.push(l);
                } else {
                    float.push(l);
                }
            }
            None => full.push(l),
        }
    }
    if let Some(w) = current.and_then(|k| wraps.get(k)) {
        flush_wrap(&mut bands, &mut text, &mut float, w);
    } else if !full.is_empty() {
        bands.push(Band {
            full_width: true,
            columns: vec![make_column(input, full, body_size)],
        });
    }
    bands
}
