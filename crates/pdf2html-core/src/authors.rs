//! 著者の欄の格子（設計書 7 章「題名、著者、概要」の著者の欄の格子、5 章「変換の出力」の `authorRows`）。
//!
//! 著者のブロックの行を、横の大きな隙間で断片に分け、x の範囲の重なりと縦の近さで 1 人ごとのセルにまとめ、
//! セルを段（著者の並ぶ横の帯）に並べる。

use crate::lines;
use crate::math;
use crate::thresholds;
use crate::types::{AuthorCell, AuthorLine, AuthorPart, AuthorRow, Coord, Input, Line, LineGroup};

/// 等幅のフォントとみなすフォント名の一部（大文字小文字を区別しない）。
/// `SFTT` は EC フォントの等幅（Attention Is All You Need のメールは `SFTT1000`。実測、2026-12-07）、
/// `NimbusMon` は times のパッケージの `\texttt` の Nimbus Mono L（`NimbusMonL-Regu`）、`Cursor` は TeX Gyre Cursor、
/// `Consola` は Consolas。
const MONO_NAMES: [&[u8]; 9] = [
    b"mono",
    b"nimbusmon",
    b"courier",
    b"cmtt",
    b"sftt",
    b"typewriter",
    b"cursor",
    b"inconsolata",
    b"consola",
];

/// フォント名から、等幅のフォントか（設計書 7 章「題名、著者、概要」の著者の欄の格子の 5）。
pub fn is_mono(name: &[u8]) -> bool {
    MONO_NAMES
        .iter()
        .any(|m| name.len() >= m.len() && name.windows(m.len()).any(|w| w.eq_ignore_ascii_case(m)))
}

/// 著者の行の 1 つの断片と、断片が入る帯。
struct Fragment {
    line: Line,
    band: usize,
}

/// 作りかけのセル。
struct CellDraft {
    /// 断片（`Fragment` の列の中の位置。上から順）。
    fragments: Vec<usize>,
    first_band: usize,
    last_band: usize,
    page: usize,
    last_baseline: Coord,
    /// セルの x の範囲（断片の範囲を合わせたもの）。
    x0: i64,
    x1: i64,
}

/// 著者のブロックの行から、著者の欄の格子を作る。
///
/// - 入力：検査済みの `input`、著者のブロックの行 `author_lines`（順は問わない）。
/// - 出力：段の列（上から順）。段はセルを左から順に、セルは行を上から順に持つ。行がなければ空。
///   すべての字形はちょうど 1 つの行の部分に入る（右肩の記号は記号の部分に）。
///
/// 設計書 7 章「題名、著者、概要」の著者の欄の格子の 1〜5 の規則で作る。
pub fn grid(input: &Input, author_lines: &[&Line]) -> Vec<AuthorRow> {
    // 1. 行を断片に分ける。
    let mut frags: Vec<Fragment> = Vec::new();
    for line in author_lines {
        for glyphs in split_line(input, line) {
            if let Some(l) = lines::make_line(input, line.page, glyphs) {
                frags.push(Fragment { line: l, band: 0 });
            }
        }
    }
    // 2. ベースラインの順に並べ、帯に分ける。
    frags.sort_by_key(|f| (f.line.page, f.line.baseline, f.line.bbox.x));
    let mut band = 0;
    for k in 1..frags.len() {
        let (Some(prev), Some(cur)) = (frags.get(k - 1), frags.get(k)) else {
            continue;
        };
        let size = prev.line.size.min(cur.line.size);
        let dy = i64::from(cur.line.baseline) - i64::from(prev.line.baseline);
        if cur.line.page != prev.line.page || dy > thresholds::AUTHOR_BAND_JOIN.of(size) {
            band += 1;
        }
        if let Some(f) = frags.get_mut(k) {
            f.band = band;
        }
    }
    // 3. 帯を上から、断片を左から順にセルに入れる。帯の中は x の順に並べ直す。
    let mut order: Vec<usize> = (0..frags.len()).collect();
    order.sort_by_key(|&k| frags.get(k).map(|f| (f.band, f.line.bbox.x)));
    let mut cells: Vec<CellDraft> = Vec::new();
    for k in order {
        let Some(f) = frags.get(k) else { continue };
        let fx0 = i64::from(f.line.bbox.x);
        let fx1 = i64::from(f.line.bbox.right());
        let mut best: Option<(usize, i64)> = None;
        for (ci, c) in cells.iter().enumerate() {
            if c.page != f.line.page || c.last_band >= f.band {
                continue;
            }
            let dy = i64::from(f.line.baseline) - i64::from(c.last_baseline);
            if !thresholds::AUTHOR_CELL_SPACING.le(dy, i64::from(f.line.size)) {
                continue;
            }
            let overlap = fx1.min(c.x1) - fx0.max(c.x0);
            if overlap > 0 && best.is_none_or(|(_, o)| overlap > o) {
                best = Some((ci, overlap));
            }
        }
        match best.and_then(|(ci, _)| cells.get_mut(ci)) {
            Some(c) => {
                c.fragments.push(k);
                c.last_band = f.band;
                c.last_baseline = f.line.baseline;
                c.x0 = c.x0.min(fx0);
                c.x1 = c.x1.max(fx1);
            }
            None => cells.push(CellDraft {
                fragments: vec![k],
                first_band: f.band,
                last_band: f.band,
                page: f.line.page,
                last_baseline: f.line.baseline,
                x0: fx0,
                x1: fx1,
            }),
        }
    }
    // 4. セルを段に並べる。
    cells.sort_by_key(|c| (c.first_band, c.x0));
    let mut rows: Vec<Vec<CellDraft>> = Vec::new();
    let mut span: Option<(usize, usize)> = None;
    for c in cells {
        match (rows.last_mut(), span) {
            (Some(row), Some((first, last))) if c.first_band >= first && c.first_band <= last => {
                span = Some((first, last.max(c.last_band)));
                row.push(c);
            }
            _ => {
                span = Some((c.first_band, c.last_band));
                rows.push(vec![c]);
            }
        }
    }
    // 5. セルの行（断片）ごとに、部分と書体を決める。
    rows.into_iter()
        .map(|mut row| {
            row.sort_by_key(|c| c.x0);
            AuthorRow {
                cells: row
                    .iter()
                    .map(|c| AuthorCell {
                        lines: c
                            .fragments
                            .iter()
                            .filter_map(|&k| frags.get(k))
                            .map(|f| author_line(input, &f.line))
                            .collect(),
                    })
                    .collect(),
            }
        })
        .collect()
}

/// 行を、字形の間の横の隙間が行のフォントサイズ以上のところで分けた、字形の番号の列（左から順）。
fn split_line(input: &Input, line: &Line) -> Vec<Vec<usize>> {
    let gap = thresholds::AUTHOR_FRAGMENT_GAP.of(line.size);
    let mut out: Vec<Vec<usize>> = Vec::new();
    let mut cur: Vec<usize> = Vec::new();
    let mut right: Option<i64> = None;
    for &gi in &line.glyphs {
        let Some(g) = input.glyphs.get(gi) else {
            continue;
        };
        if let Some(r) = right
            && i64::from(g.x) - r >= gap
            && !cur.is_empty()
        {
            out.push(core::mem::take(&mut cur));
        }
        // 字形が重なって並ぶこと（アクセントや右肩の記号）があるので、右端は最も右のものにする。
        let gr = i64::from(g.x) + i64::from(g.w);
        right = Some(right.map_or(gr, |r| r.max(gr)));
        cur.push(gi);
    }
    if !cur.is_empty() {
        out.push(cur);
    }
    out
}

/// 断片から、セルの 1 行を作る。
///
/// 右肩の記号は、本文のフォントサイズの代わりに断片のフォントサイズを基準にして探す。
/// 著者の欄は本文と違う大きさで組まれることがあり、本文より大きい名前の右肩の記号が、本文より小さいとは限らないため。
fn author_line(input: &Input, line: &Line) -> AuthorLine {
    let group = LineGroup {
        page: line.page,
        lines: vec![line.clone()],
    };
    let marks: Vec<usize> = math::find_marks(input, &group, line.size)
        .into_iter()
        .flatten()
        .collect();
    let mut parts: Vec<AuthorPart> = Vec::new();
    let (mut bold, mut italic, mut mono, mut counted) = (0usize, 0usize, 0usize, 0usize);
    let mut prev_right: Option<Coord> = None;
    for &gi in &line.glyphs {
        let Some(g) = input.glyphs.get(gi) else {
            continue;
        };
        let space = prev_right.is_some_and(|r| lines::needs_space(r, g));
        prev_right = Some(g.x.saturating_add(g.w));
        let mark = marks.contains(&gi);
        let text = lines::decompose_ligatures(input.glyph_text(gi));
        if !mark {
            if let Some(f) = input.glyph_font(gi) {
                bold += usize::from(f.bold());
                italic += usize::from(f.italic());
                mono += usize::from(is_mono(&f.name));
            }
            counted += 1;
        }
        match parts.last_mut() {
            // 記号の続きは空白を入れずにつなぐ（`∗†` は 1 つの部分。設計書 7 章の著者の欄の格子の 5）。
            Some(p) if p.mark && mark => p.text.extend_from_slice(&text),
            Some(p) if !p.mark && !mark => {
                if space {
                    p.text.push(b' ');
                }
                p.text.extend_from_slice(&text);
            }
            // 記号の前の空白は入れない。記号は上付きにして名前の右肩に付けるため。
            Some(_) if mark => parts.push(AuthorPart { text, mark }),
            Some(_) => {
                let mut t = Vec::with_capacity(text.len().saturating_add(1));
                if space {
                    t.push(b' ');
                }
                t.extend_from_slice(&text);
                parts.push(AuthorPart { text: t, mark });
            }
            None => parts.push(AuthorPart { text, mark }),
        }
    }
    AuthorLine {
        bold: bold * 2 > counted,
        italic: italic * 2 > counted,
        mono: mono * 2 > counted,
        parts,
    }
}

#[cfg(test)]
mod tests;
