//! 行を段落にまとめ、段とページをまたいでつなぎ、合字を分けて行末のハイフンをつなぐ
//! （設計書 7 章「段組みと読み順の復元」の 8〜10）。
//!
//! 担当：コアの文字の流れ。
//! 今は仮の実装で、段ごとに 1 つの段落にまとめ、合字もハイフンもそのままにする。

use crate::lines;
use crate::math;
use crate::thresholds;
use crate::types::{DraftBlock, Inline, Input, LineGroup, MathSpan, ReadingOrder, Region};

/// 読み順の行を、段落の候補、別行数式、図、表のブロックに並べる。
///
/// - 入力：検査済みの `input`、図と表の字形を外したあとの読み順 `order`、図の範囲 `figures`、表の範囲 `tables`、
///   本文のフォントサイズ `body_size`。
/// - 出力：読み順に並べた [`DraftBlock`] の列。
///   - 段ごとに、先に [`math::find_display`] で別行数式を切り出し、残りの行を手順 8 の条件で段落の候補にまとめる。
///   - 段とページをまたぐ段落を手順 9 の条件でつなぐ。
///   - 図と表は、範囲の位置に [`DraftBlock::Figure`]、[`DraftBlock::Table`] として置く（`figures`、`tables` の中の位置）。
///     つないだ段落の間にはさまる図と表は、つないだ段落の後ろに置く（手順 9）。
///   - `figures` と `tables` のすべての要素を、ちょうど 1 回ずつ置く。
///
/// 設計書 7 章「段組みと読み順の復元」の 8、9 で実装する（今は仮の実装で、段ごとに 1 つの段落にし、
/// 図と表をそのページの最後に置く）。
pub fn group_blocks(
    input: &Input,
    order: &ReadingOrder,
    figures: &[Region],
    tables: &[Region],
    body_size: i32,
) -> Vec<DraftBlock> {
    let mut blocks = Vec::new();
    let mut ci = 0;
    while ci < order.columns.len() {
        let Some(column) = order.columns.get(ci) else {
            break;
        };
        let display = math::find_display(input, &column.lines, body_size);
        let mut used = vec![false; column.lines.len()];
        let mut pending: Vec<(usize, DraftBlock)> = Vec::new();
        for d in display {
            let first = d.lines.iter().copied().min().unwrap_or(0);
            for &li in &d.lines {
                if let Some(u) = used.get_mut(li) {
                    *u = true;
                }
            }
            pending.push((first, DraftBlock::DisplayMath(d.span)));
        }
        let mut group = LineGroup {
            page: column.page,
            lines: Vec::new(),
        };
        for (li, line) in column.lines.iter().enumerate() {
            let mut k = 0;
            while k < pending.len() {
                if pending.get(k).is_some_and(|(first, _)| *first == li) {
                    if !group.lines.is_empty() {
                        blocks.push(DraftBlock::Lines(LineGroup {
                            page: column.page,
                            lines: core::mem::take(&mut group.lines),
                        }));
                    }
                    let (_, b) = pending.remove(k);
                    blocks.push(b);
                } else {
                    k += 1;
                }
            }
            if !used.get(li).copied().unwrap_or(false) {
                group.lines.push(line.clone());
            }
        }
        if !group.lines.is_empty() {
            blocks.push(DraftBlock::Lines(group));
        }
        let last_of_page = order
            .columns
            .get(ci + 1)
            .is_none_or(|next| next.page != column.page);
        if last_of_page {
            push_anchors(&mut blocks, column.page, figures, tables);
        }
        ci += 1;
    }
    // 読み順に段のないページ（図だけのページなど）の図と表も落とさない。
    let mut placed_pages: Vec<usize> = order.columns.iter().map(|c| c.page).collect();
    placed_pages.dedup();
    let mut rest_pages: Vec<usize> = figures
        .iter()
        .chain(tables.iter())
        .map(|r| r.page)
        .filter(|p| !placed_pages.contains(p))
        .collect();
    rest_pages.sort_unstable();
    rest_pages.dedup();
    for p in rest_pages {
        push_anchors(&mut blocks, p, figures, tables);
    }
    blocks
}

fn push_anchors(blocks: &mut Vec<DraftBlock>, page: usize, figures: &[Region], tables: &[Region]) {
    for (i, f) in figures.iter().enumerate() {
        if f.page == page {
            blocks.push(DraftBlock::Figure(i));
        }
    }
    for (i, t) in tables.iter().enumerate() {
        if t.page == page {
            blocks.push(DraftBlock::Table(i));
        }
    }
}

/// 段落の候補の行から、[`Inline`] の列を作る。
///
/// - 入力：検査済みの `input`、段落の行 `group`、インライン数式 `math`（`Document::math` の中の位置と、数式の字形）。
/// - 出力：読み順の [`Inline`] の列。数式の字形は、その数式の最初の字形の位置に [`Inline::Math`] を 1 つ置き、
///   文字列には入れない。行と行の間には空白を 1 つ入れる。
///   合字を構成する文字に分け、行末のハイフンをつなぐ（手順 10）。太字と斜体はフォントから決める。
///
/// 設計書 7 章「段組みと読み順の復元」の 10 で実装する（今は仮の実装で、合字もハイフンもそのままにし、
/// 太字と斜体を区別しない）。
pub fn inlines(input: &Input, group: &LineGroup, math: &[(usize, &MathSpan)]) -> Vec<Inline> {
    let mut out = Vec::new();
    let mut text: Vec<u8> = Vec::new();
    let mut placed = vec![false; math.len()];
    for (li, line) in group.lines.iter().enumerate() {
        if li > 0 {
            text.push(b' ');
        }
        let mut prev_right: Option<i32> = None;
        for &gi in &line.glyphs {
            let Some(g) = input.glyphs.get(gi) else {
                continue;
            };
            let owner = math.iter().position(|(_, s)| s.glyphs.contains(&gi));
            if let Some(m) = owner {
                if !placed.get(m).copied().unwrap_or(true) {
                    if !text.is_empty() {
                        out.push(text_inline(core::mem::take(&mut text)));
                    }
                    if let (Some(p), Some((index, _))) = (placed.get_mut(m), math.get(m)) {
                        *p = true;
                        out.push(Inline::Math(*index));
                    }
                }
            } else {
                if let Some(right) = prev_right {
                    let gap = i64::from(g.x) - i64::from(right);
                    if gap > thresholds::SPACE_GAP.of(g.size) {
                        text.push(b' ');
                    }
                }
                text.extend_from_slice(input.glyph_text(gi));
            }
            prev_right = Some(g.x.saturating_add(g.w));
        }
    }
    if !text.is_empty() {
        out.push(text_inline(text));
    }
    out
}

fn text_inline(text: Vec<u8>) -> Inline {
    Inline::Text {
        text,
        bold: false,
        italic: false,
    }
}

/// 段落の候補の文字列（見出しの判定などで比べるためのもの）。行を空白でつなぐ。
pub fn group_text(input: &Input, group: &LineGroup) -> Vec<u8> {
    let mut out = Vec::new();
    for (i, line) in group.lines.iter().enumerate() {
        if i > 0 {
            out.push(b' ');
        }
        out.extend_from_slice(&lines::line_text(input, line));
    }
    out
}
