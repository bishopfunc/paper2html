//! 字形から行を作る（設計書 7 章「段組みと読み順の復元」の 1 と 2）と、行の文字列と本文のフォントサイズ。
//!
//! 担当：コアの文字の流れ。
//! 今は仮の実装で、ページの中の字形を入力の順に 1 本の行にまとめるだけである。

use crate::thresholds;
use crate::types::{Input, Line, Rect};
use std::collections::BTreeMap;

/// 1 ページの字形から行を作る。
///
/// - 入力：検査済みの `input` と、ページの番号 `page`（`input.pages` の中の位置）。
/// - 出力：行の列（ページの中の上から下、同じ高さなら左から右の順）と、ページの外にあるとして除いた字形の番号。
///   行の字形と除いた字形を合わせると、そのページの字形の番号をちょうど 1 回ずつ含む。
/// - 行は、段を見つけるために横の隙間で仮に分けた断片でよい（手順 2）。
///   断片のつなぎ直しは [`crate::layout::layout_page`] が段を決めたあとに行う（手順 5）。
///
/// 設計書 7 章「段組みと読み順の復元」の 1、2 で実装する（今は仮の実装）。
pub fn build_page_lines(input: &Input, page: usize) -> (Vec<Line>, Vec<usize>) {
    let mut glyphs = Vec::new();
    let mut outside = Vec::new();
    let info = match input.pages.get(page) {
        Some(p) => p,
        None => return (Vec::new(), Vec::new()),
    };
    let page_rect = Rect {
        x: 0,
        y: 0,
        w: info.width,
        h: info.height,
    };
    for gi in info.glyphs.range() {
        match input.glyphs.get(gi) {
            Some(g) if page_rect.contains_point(g.x, g.y) => glyphs.push(gi),
            _ => outside.push(gi),
        }
    }
    let mut lines = Vec::new();
    if let Some(line) = make_line(input, page, glyphs) {
        lines.push(line);
    }
    (lines, outside)
}

/// 字形の番号の列から [`Line`] を作る。外接矩形と、基準の字形（最もフォントサイズの大きい字形、
/// 同じなら最初の字形）のベースラインとフォントサイズを求める。列が空なら `None`。
pub fn make_line(input: &Input, page: usize, glyphs: Vec<usize>) -> Option<Line> {
    let mut bbox: Option<Rect> = None;
    let mut baseline = 0;
    let mut size = 0;
    for &gi in &glyphs {
        if let Some(g) = input.glyphs.get(gi) {
            let r = g.rect();
            bbox = Some(match bbox {
                Some(b) => b.union(&r),
                None => r,
            });
            if g.size > size {
                size = g.size;
                baseline = g.y;
            }
        }
    }
    bbox.map(|bbox| Line {
        page,
        glyphs,
        bbox,
        baseline,
        size,
    })
}

/// 行の文字列（生の UTF-8）。字形の間の隙間が、後ろの字形のフォントサイズの 0.15 倍を超えたら空白を 1 つ入れる
/// （設計書 7 章「段組みと読み順の復元」の 2。空白は字形の隙間だけから決める）。
pub fn line_text(input: &Input, line: &Line) -> Vec<u8> {
    let mut out = Vec::new();
    let mut prev_right: Option<i32> = None;
    for &gi in &line.glyphs {
        let g = match input.glyphs.get(gi) {
            Some(g) => g,
            None => continue,
        };
        if let Some(right) = prev_right {
            let gap = i64::from(g.x) - i64::from(right);
            if gap > thresholds::SPACE_GAP.of(g.size) {
                out.push(b' ');
            }
        }
        out.extend_from_slice(input.glyph_text(gi));
        prev_right = Some(g.x.saturating_add(g.w));
    }
    out
}

/// 本文のフォントサイズ：すべての字形のフォントサイズのうち最も多いもの（設計書 7 章「本文のフォントサイズ」）。
/// 同じ数なら小さいほうにする。字形がなければ 10 pt。
pub fn body_font_size(input: &Input) -> i32 {
    let mut counts: BTreeMap<i32, u64> = BTreeMap::new();
    for g in &input.glyphs {
        let c = counts.entry(g.size).or_insert(0);
        *c = c.saturating_add(1);
    }
    let mut best = 10 * crate::types::PT;
    let mut best_count = 0u64;
    for (&size, &count) in &counts {
        if count > best_count {
            best = size;
            best_count = count;
        }
    }
    best
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::{one_page_input, push_glyph};
    use crate::types::PT;

    #[test]
    fn 字形の隙間がフォントサイズの_0_15_倍を超えたら空白を入れる() {
        let mut input = one_page_input();
        input.glyphs.clear();
        input.text.clear();
        // 10 pt の字形で、幅 5 pt。隙間 1 pt（0.1 倍）では空白を入れず、2 pt（0.2 倍）では入れる。
        push_glyph(&mut input, "a", 0, 100 * PT);
        push_glyph(&mut input, "b", 6 * PT, 100 * PT);
        push_glyph(&mut input, "c", 13 * PT, 100 * PT);
        input.pages[0].glyphs.len = input.glyphs.len();
        let (lines, _) = build_page_lines(&input, 0);
        assert_eq!(line_text(&input, &lines[0]), b"ab c".to_vec());
    }

    #[test]
    fn ページの外の字形を除く() {
        let mut input = one_page_input();
        push_glyph(&mut input, "z", -5 * PT, 100 * PT);
        input.pages[0].glyphs.len = input.glyphs.len();
        let (lines, outside) = build_page_lines(&input, 0);
        assert_eq!(outside, vec![input.glyphs.len() - 1]);
        assert_eq!(lines.len(), 1);
    }

    #[test]
    fn 本文のフォントサイズは最も多いフォントサイズにする() {
        let mut input = one_page_input();
        push_glyph(&mut input, "x", 0, 0);
        let last = input.glyphs.len() - 1;
        input.glyphs[last].size = 20 * PT;
        assert_eq!(body_font_size(&input), 10 * PT);
    }
}
