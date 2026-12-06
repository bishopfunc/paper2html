//! 題名の見出しの著者の欄を、著者ごとのまとまり（セル）を横に並べた格子にする（設計書 7 章「題名、著者、概要」の著者の格子、issue #84）。
//!
//! 担当：コアの文字の流れ。

use crate::lines;
use crate::thresholds;
use crate::types::{Coord, Input, Line};

/// 著者の欄の 1 つの文字のまとまり（太字、斜体、等幅、上付きが同じ字形の続き）。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct AuthorSpan {
    /// 文字列（エスケープしない生の UTF-8）。
    pub text: Vec<u8>,
    /// 太字か。
    pub bold: bool,
    /// 斜体か。
    pub italic: bool,
    /// 等幅か（[`mono_font`]）。
    pub mono: bool,
    /// 右肩の記号（上付き）か。
    pub sup: bool,
}

/// 著者の欄のセル（1 人か、横に並べた 1 つのまとまり）。行ごとのまとまりの列を持つ。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct AuthorCell {
    /// 行の列。
    pub lines: Vec<Vec<AuthorSpan>>,
}

/// 著者の欄の段（横に並ぶセルの列）。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct AuthorRow {
    /// セルの列（左から右）。
    pub cells: Vec<AuthorCell>,
}

/// 行を広い隙間で分けた断片（セルの 1 行ぶん）。
struct Segment {
    glyphs: Vec<usize>,
    left: Coord,
    right: Coord,
}

/// 著者の行を、段とセルの格子にする（設計書 7 章「題名、著者、概要」の著者の格子）。
///
/// - 入力：検査済みの `input`、著者のブロックの行 `author_lines`（順は問わない）。
/// - 出力：上から下への段の列。行がなければ空。
///
/// 1. 行を、字形の間がフォントサイズ（行の最頻値）より広く空いたところで断片に分ける。
/// 2. 行をベースラインの順に並べ、前の行と同じページで、ベースラインの差がフォントサイズの 1.6 倍以下で、
///    断片の数が同じで、どの断片も前の行の同じ位置の断片と横の範囲が重なるなら、同じ段にする。
/// 3. 段の中の同じ位置の断片を縦に積んで 1 つのセルにする。
///
/// Attention Is All You Need の 4 列の著者のまとまり（名前、所属、メール）は、行ごとにつなぐと誰の所属とメールかが分からないため。
pub fn grid(input: &Input, author_lines: &[&Line]) -> Vec<AuthorRow> {
    let mut sorted: Vec<&Line> = author_lines.to_vec();
    sorted.sort_by_key(|l| (l.page, l.baseline, l.bbox.x));
    let mut bands: Vec<Vec<(&Line, Vec<Segment>)>> = Vec::new();
    for line in sorted {
        let segs = segments(input, line);
        if segs.is_empty() {
            continue;
        }
        let joins = bands
            .last()
            .and_then(|b| b.last())
            .is_some_and(|(prev, prev_segs)| same_band(input, prev, prev_segs, line, &segs));
        match bands.last_mut() {
            Some(band) if joins => band.push((line, segs)),
            _ => bands.push(vec![(line, segs)]),
        }
    }
    bands
        .into_iter()
        .map(|band| {
            let columns = band.first().map_or(0, |(_, s)| s.len());
            let mut cells = vec![AuthorCell::default(); columns];
            for (line, segs) in &band {
                for (cell, seg) in cells.iter_mut().zip(segs) {
                    cell.lines.push(spans(input, line, &seg.glyphs));
                }
            }
            AuthorRow { cells }
        })
        .collect()
}

/// 行 `line` が、前の行 `prev` と同じ段か（[`grid`] の 2）。
fn same_band(
    input: &Input,
    prev: &Line,
    prev_segs: &[Segment],
    line: &Line,
    segs: &[Segment],
) -> bool {
    let size = lines::size_mode(input, prev).max(lines::size_mode(input, line));
    let delta = i64::from(line.baseline) - i64::from(prev.baseline);
    prev.page == line.page
        && thresholds::AUTHOR_BAND_SPACING.le(delta, i64::from(size))
        && prev_segs.len() == segs.len()
        && prev_segs
            .iter()
            .zip(segs)
            .all(|(a, b)| a.left < b.right && b.left < a.right)
}

/// 行を、字形の間がフォントサイズより広く空いたところで断片に分ける（[`grid`] の 1）。
fn segments(input: &Input, line: &Line) -> Vec<Segment> {
    let size = lines::size_mode(input, line);
    let mut out: Vec<Segment> = Vec::new();
    for &gi in &line.glyphs {
        let Some(g) = input.glyphs.get(gi) else {
            continue;
        };
        let right = g.x.saturating_add(g.w);
        match out.last_mut() {
            Some(seg)
                if !thresholds::AUTHOR_CELL_GAP
                    .ge(i64::from(g.x) - i64::from(seg.right), i64::from(size)) =>
            {
                seg.glyphs.push(gi);
                seg.right = seg.right.max(right);
            }
            _ => out.push(Segment {
                glyphs: vec![gi],
                left: g.x,
                right,
            }),
        }
    }
    out
}

/// 断片の字形を、太字、斜体、等幅、上付きの組が変わるところで分けたまとまりの列にする。
///
/// 上付きは、行のフォントサイズの 0.8 倍より小さく、ベースラインが行のベースラインよりフォントサイズの 0.1 倍以上上にある字形とする。
fn spans(input: &Input, line: &Line, glyphs: &[usize]) -> Vec<AuthorSpan> {
    let size = lines::size_mode(input, line);
    let mut out: Vec<AuthorSpan> = Vec::new();
    let mut prev_right: Option<Coord> = None;
    for &gi in glyphs {
        let Some(g) = input.glyphs.get(gi) else {
            continue;
        };
        let space = prev_right.is_some_and(|r| lines::needs_space(r, g));
        prev_right = Some(g.x.saturating_add(g.w));
        let font = input.glyph_font(gi);
        let raise = i64::from(line.baseline) - i64::from(g.y);
        let sup = thresholds::AUTHOR_SUP_SIZE.le(i64::from(g.size), i64::from(size))
            && thresholds::AUTHOR_SUP_RAISE.ge(raise, i64::from(size));
        let style = AuthorSpan {
            text: Vec::new(),
            bold: font.is_some_and(|f| f.bold()),
            italic: font.is_some_and(|f| f.italic()),
            mono: font.is_some_and(|f| mono_font(&f.name)),
            sup,
        };
        // 空白は前のまとまりの末尾に付ける。前のまとまりが上付きなら、次のまとまりの先頭に付ける。
        let mut pending_space = space;
        if space && let Some(last) = out.last_mut().filter(|s| !s.sup) {
            last.text.push(b' ');
            pending_space = false;
        }
        let same = out.last().is_some_and(|s| {
            (s.bold, s.italic, s.mono, s.sup) == (style.bold, style.italic, style.mono, style.sup)
        });
        if !same {
            out.push(style);
        }
        if let Some(last) = out.last_mut() {
            if pending_space {
                last.text.push(b' ');
            }
            last.text
                .extend_from_slice(&lines::decompose_ligatures(input.glyph_text(gi)));
        }
    }
    out
}

/// フォント名が等幅のフォントか（Computer Modern と Latin Modern のタイプライター体、Courier、Inconsolata、Nimbus Mono、名前に `Mono` を含むもの。`Monotype` は除く）。
///
/// 抽出 Worker は等幅のビットを渡さないので（設計書 5 章「受け渡しの型」の Font）、名前で見分ける。
pub fn mono_font(name: &[u8]) -> bool {
    let Ok(name) = core::str::from_utf8(name) else {
        return false;
    };
    let lower = name.to_ascii_lowercase();
    // Monotype 社の書体（MonotypeCorsiva、MonotypeSorts など）は、名前に `mono` を含むが等幅ではないので除く。
    let lower = lower.replace("monotype", "");
    [
        "cmtt",
        "sftt",
        "lmmono",
        "txtt",
        "courier",
        "inconsolata",
        "nimbusmon",
        "mono",
        "consolas",
        "menlo",
    ]
    .iter()
    .any(|k| lower.contains(k))
}

#[cfg(test)]
mod tests;
