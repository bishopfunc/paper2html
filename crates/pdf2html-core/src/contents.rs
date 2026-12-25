//! 論文に刷られた目次の行を本文から除く（設計書 7 章「刷られた目次」）。
//!
//! 担当：コアの文字の流れ。

use crate::lines;
use crate::thresholds;
use crate::types::{Coord, DraftBlock, Input, Line, LineGroup};

/// 刷られた目次の見出しの名前（小文字で比べる）。
const NAMES: [&str; 3] = ["contents", "table of contents", "目次"];

/// 刷られた目次（見出しと項目の行）を除いたブロックの列と、除いた字形の数を返す。
///
/// 名前が [`NAMES`] に合う 1 行のブロックのすぐ後ろに、項目の行が [`thresholds::CONTENTS_MIN_ENTRIES`] 本以上続くときだけ除く。
/// 項目の行は、行末がページ番号で、その前に点線か広い空きがあり、番号の右端が同じページの項目の間でそろい、ページ番号が減らない行とする。
/// 2 行に折り返した項目の 1 行目は、すぐ下の行が項目なら一緒に除く。
pub fn remove(input: &Input, blocks: Vec<DraftBlock>, body_size: i32) -> (Vec<DraftBlock>, u64) {
    let mut out: Vec<DraftBlock> = Vec::with_capacity(blocks.len());
    let mut removed = 0u64;
    let mut i = 0;
    while let Some(block) = blocks.get(i) {
        let n = if is_contents_heading(input, block) {
            entry_lines(input, blocks.get(i + 1..).unwrap_or(&[]), body_size)
        } else {
            0
        };
        if n == 0 {
            out.push(block.clone());
            i += 1;
            continue;
        }
        removed = removed.saturating_add(glyphs_of(block, usize::MAX));
        i += 1;
        let mut left = n;
        while left > 0
            && let Some(DraftBlock::Lines(g)) = blocks.get(i)
        {
            removed = removed.saturating_add(glyphs_of(&DraftBlock::Lines(g.clone()), left));
            // 項目の行の後ろに別の行が続くブロックは、続きの行だけを残す。
            let rest: Vec<Line> = g.lines.iter().skip(left).cloned().collect();
            if let Some(first) = rest.first() {
                out.push(DraftBlock::Lines(LineGroup {
                    page: first.page,
                    lines: rest,
                }));
            }
            left = left.saturating_sub(g.lines.len());
            i += 1;
        }
    }
    (out, removed)
}

/// ブロックの先頭の `n` 行の字形の数。
fn glyphs_of(block: &DraftBlock, n: usize) -> u64 {
    match block {
        DraftBlock::Lines(g) => g.lines.iter().take(n).map(|l| l.glyphs.len() as u64).sum(),
        _ => 0,
    }
}

fn text_of(input: &Input, line: &Line) -> String {
    String::from_utf8(lines::line_text(input, line)).unwrap_or_default()
}

fn is_contents_heading(input: &Input, block: &DraftBlock) -> bool {
    let DraftBlock::Lines(g) = block else {
        return false;
    };
    let [line] = g.lines.as_slice() else {
        return false;
    };
    let text = text_of(input, line).trim().to_lowercase();
    NAMES.contains(&text.as_str())
}

/// 先頭から続く目次の項目の行の数。項目が足りなければ 0。
fn entry_lines(input: &Input, blocks: &[DraftBlock], body_size: i32) -> usize {
    let lines: Vec<&Line> = blocks
        .iter()
        .map_while(|b| match b {
            DraftBlock::Lines(g) => Some(g.lines.iter()),
            _ => None,
        })
        .flatten()
        .collect();
    let mut entries = 0usize;
    let mut end = 0usize;
    let mut last_number = 0u32;
    // 今のページの、ページ番号の右端。
    let mut right: Option<(usize, Coord)> = None;
    let mut wrapped = false;
    let mut prev_page = None;
    for (k, line) in lines.iter().enumerate() {
        // 折り返した項目の 1 行目と 2 行目は同じページにある。
        if wrapped && prev_page != Some(line.page) {
            break;
        }
        prev_page = Some(line.page);
        let aligned = right.is_none_or(|(page, x)| {
            page != line.page
                || !thresholds::PARAGRAPH_INDENT.ge(
                    (i64::from(line.bbox.right()) - i64::from(x)).abs(),
                    i64::from(body_size),
                )
        });
        match page_number(input, line) {
            Some(n) if aligned && n >= last_number => {
                last_number = n;
                right = Some((line.page, line.bbox.right()));
                entries += 1;
                end = k + 1;
                wrapped = false;
            }
            // 折り返した項目の 1 行目かもしれないので、次の行が項目かを見てから決める。
            None if !wrapped => wrapped = true,
            _ => break,
        }
    }
    if entries >= thresholds::CONTENTS_MIN_ENTRIES {
        end
    } else {
        0
    }
}

/// 目次の項目の行の、行末のページ番号。題の部分に文字がないか、番号の前に点線も広い空きもなければ `None`。
///
/// 点線か空きを求めるのは、両端をそろえた本文の行が年号や表の番号で終わると、右端も番号の順も項目と同じになり、
/// 本文が消えるためである（PR #99 のレビュー、2026-12-26）。
fn page_number(input: &Input, line: &Line) -> Option<u32> {
    let text = text_of(input, line);
    let (title, number) = text.trim().rsplit_once(' ')?;
    if number.len() > 4 || !number.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    if !title.chars().any(char::is_alphabetic) {
        return None;
    }
    let dotted = title.ends_with("..") || title.ends_with(". .");
    if !dotted && !wide_gap_before(input, line, number.len()) {
        return None;
    }
    number.parse().ok()
}

/// 行末の `digits` 個の字形の前に、広い空き（[`thresholds::CONTENTS_NUMBER_GAP`]）があるか。
fn wide_gap_before(input: &Input, line: &Line, digits: usize) -> bool {
    let Some(at) = line.glyphs.len().checked_sub(digits) else {
        return false;
    };
    let glyph = |k: usize| line.glyphs.get(k).and_then(|&gi| input.glyphs.get(gi));
    let (Some(prev), Some(first)) = (at.checked_sub(1).and_then(glyph), glyph(at)) else {
        return false;
    };
    let gap = i64::from(first.x) - i64::from(prev.x) - i64::from(prev.w);
    thresholds::CONTENTS_NUMBER_GAP.ge(gap, i64::from(first.size))
}

#[cfg(test)]
mod tests;
