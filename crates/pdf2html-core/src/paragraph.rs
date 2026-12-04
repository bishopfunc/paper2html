//! 行を段落にまとめ、段とページをまたいでつなぎ、合字を分けて行末のハイフンをつなぐ
//! （設計書 7 章「段組みと読み順の復元」の 8〜10）。
//!
//! 担当：コアの文字の流れ。

use crate::layout::median;
use crate::lines;
use crate::math;
use crate::thresholds;
use crate::types::{
    ColumnLines, Coord, DraftBlock, Inline, Input, Line, LineGroup, MathSpan, ReadingOrder, Region,
};
use std::collections::BTreeSet;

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
/// 図と表の位置は、同じページの段のうち範囲と x の範囲が重なる段で、外接矩形の中心が範囲の中心より下にある最初の行の前とする。
/// そういう行がなければ、そのページの最後の段の後ろ（段のないページなら、次のページの最初の段の前）に置く。
pub fn group_blocks(
    input: &Input,
    order: &ReadingOrder,
    figures: &[Region],
    tables: &[Region],
    body_size: i32,
) -> Vec<DraftBlock> {
    let mut anchors: Vec<Anchor> = Vec::with_capacity(figures.len() + tables.len());
    for (k, r) in figures.iter().enumerate() {
        anchors.push(Anchor {
            at: anchor_position(order, r),
            page: r.page,
            y: r.rect.y,
            block: DraftBlock::Figure(k),
        });
    }
    for (k, r) in tables.iter().enumerate() {
        anchors.push(Anchor {
            at: anchor_position(order, r),
            page: r.page,
            y: r.rect.y,
            block: DraftBlock::Table(k),
        });
    }
    // 同じ位置の図と表は、ページの順、ページの中では範囲の上端の順に置く。
    // 段のないページが続くと、それらのページの図と表が同じ位置に集まるため、ページの順も比べる。
    anchors.sort_by_key(|a| (a.at, a.page, a.y));
    let mut queue = AnchorQueue { anchors, next: 0 };

    let mut items: Vec<Item> = Vec::new();
    for (ci, column) in order.columns.iter().enumerate() {
        items.push(Item::Break);
        let display = math::find_display(input, &column.lines, body_size);
        let mut used = vec![false; column.lines.len()];
        let mut pending: Vec<(usize, MathSpan)> = Vec::new();
        for d in display {
            let first = d.lines.iter().copied().min().unwrap_or(0);
            for &li in &d.lines {
                if let Some(u) = used.get_mut(li) {
                    *u = true;
                }
            }
            pending.push((first, d.span));
        }
        let spacing = column_line_spacing(column, body_size);
        let mut group: Vec<Line> = Vec::new();
        let flush = |items: &mut Vec<Item>, group: &mut Vec<Line>| {
            if let Some(first) = group.first() {
                items.push(Item::Lines {
                    indented: indented(input, column, first),
                    group: LineGroup {
                        page: first.page,
                        lines: core::mem::take(group),
                    },
                });
            }
        };
        for (li, line) in column.lines.iter().enumerate() {
            if queue.due((ci, li)) {
                flush(&mut items, &mut group);
                queue.take(&mut items, (ci, li));
            }
            let mut k = 0;
            while k < pending.len() {
                if pending.get(k).is_some_and(|(first, _)| *first == li) {
                    flush(&mut items, &mut group);
                    let (_, span) = pending.remove(k);
                    items.push(Item::Display(span));
                } else {
                    k += 1;
                }
            }
            if used.get(li).copied().unwrap_or(false) {
                continue;
            }
            let continues = group
                .last()
                .is_some_and(|prev| same_paragraph(input, prev, line, spacing));
            if !continues {
                flush(&mut items, &mut group);
            }
            group.push(line.clone());
        }
        flush(&mut items, &mut group);
        // 行の列の外を指す別行数式も落とさない。
        for (_, span) in pending {
            items.push(Item::Display(span));
        }
        queue.take(&mut items, (ci, column.lines.len()));
    }
    queue.take(&mut items, (usize::MAX, usize::MAX));
    join_across(input, items)
}

/// 図か表を置く位置（段の位置と、その段の中の行の位置。行の位置が行の数なら段の後ろ）。
#[derive(Debug)]
struct Anchor {
    at: (usize, usize),
    page: usize,
    y: Coord,
    block: DraftBlock,
}

/// 位置の順に並べた図と表と、次に置くものの位置。
struct AnchorQueue {
    anchors: Vec<Anchor>,
    next: usize,
}

impl AnchorQueue {
    /// 位置 `at` より前に置く図か表が残っているか。
    fn due(&self, at: (usize, usize)) -> bool {
        self.anchors.get(self.next).is_some_and(|a| a.at <= at)
    }

    /// 位置 `at` より前に置く図と表を `items` に足す。
    fn take(&mut self, items: &mut Vec<Item>, at: (usize, usize)) {
        while let Some(a) = self.anchors.get(self.next) {
            if a.at > at {
                break;
            }
            items.push(Item::Anchor(a.block.clone()));
            self.next += 1;
        }
    }
}

/// 段落をつなぐ前の並び。
#[derive(Debug)]
enum Item {
    /// 段の始まり。
    Break,
    /// 段落の候補。`indented` は最初の行が字下げされているか。
    Lines { group: LineGroup, indented: bool },
    /// 別行数式。
    Display(MathSpan),
    /// 図か表。
    Anchor(DraftBlock),
}

fn anchor_position(order: &ReadingOrder, region: &Region) -> (usize, usize) {
    let (_, region_cy) = lines::center(&region.rect);
    let mut last_of_page: Option<usize> = None;
    for (ci, column) in order.columns.iter().enumerate() {
        if column.page < region.page {
            continue;
        }
        if column.page > region.page {
            // 範囲のページに段がなければ、次のページの最初の段の前に置く。
            return match last_of_page {
                Some(c) => (c, order.columns.get(c).map_or(0, |c| c.lines.len())),
                None => (ci, 0),
            };
        }
        last_of_page = Some(ci);
        let overlaps = column.x_min < region.rect.right() && column.x_max > region.rect.x;
        if !overlaps {
            continue;
        }
        for (li, line) in column.lines.iter().enumerate() {
            let (_, cy) = lines::center(&line.bbox);
            if cy > region_cy {
                return (ci, li);
            }
        }
    }
    match last_of_page {
        Some(c) => (c, order.columns.get(c).map_or(0, |c| c.lines.len())),
        None => (usize::MAX, usize::MAX),
    }
}

/// 段の行間の中央値：続く行のベースラインの差のうち、本文のフォントサイズの 0.2 倍を超えるものの中央値。
fn column_line_spacing(column: &ColumnLines, body_size: i32) -> Option<i64> {
    let same_row = thresholds::FRAGMENT_BASELINE_JOIN.of(body_size);
    let mut deltas: Vec<i64> = column
        .lines
        .windows(2)
        .filter_map(|w| match w {
            [a, b] => Some(i64::from(b.baseline) - i64::from(a.baseline)),
            _ => None,
        })
        .filter(|&d| d > same_row)
        .collect();
    median(&mut deltas)
}

/// 行の左端が、段の左端からフォントサイズ（行の最頻値）の 0.5 倍以上右に寄っているか（手順 8 の字下げ）。
fn indented(input: &Input, column: &ColumnLines, line: &Line) -> bool {
    let size = lines::size_mode(input, line);
    let shift = i64::from(line.bbox.x) - i64::from(column.x_min);
    thresholds::PARAGRAPH_INDENT.ge(shift, i64::from(size))
}

/// 手順 8：前の行 `prev` と次の行 `next` を同じ段落にまとめるか。
///
/// 字下げは、段の左端ではなく前の行の左端と比べる（設計書 7 章「段組みと読み順の復元」の 8）。
/// 段の左端と比べると、概要や引用のように左右を狭めて組んだ段落の行が、どれも字下げとみなされて 1 行ずつに分かれるため。
fn same_paragraph(input: &Input, prev: &Line, next: &Line, spacing: Option<i64>) -> bool {
    let delta = i64::from(next.baseline) - i64::from(prev.baseline);
    let spaced = match spacing {
        Some(s) => thresholds::PARAGRAPH_LINE_SPACING.le(delta, s),
        None => true,
    };
    let size = lines::size_mode(input, next);
    let shift = i64::from(next.bbox.x) - i64::from(prev.bbox.x);
    spaced
        && lines::size_mode(input, prev) == size
        && !thresholds::PARAGRAPH_INDENT.ge(shift, i64::from(size))
        && mostly_bold(input, prev) == mostly_bold(input, next)
}

/// 行の字形の半分を超えるものが太字か。
///
/// 太字の行と太字でない行を同じ段落にしないのは、本文と同じフォントサイズの太字の見出し（`\subsubsection`、
/// 概要の見出しの `Abstract`）が、続く段落の 1 行目にまとめられて見出しにならないため（設計書 7 章「段組みと読み順の復元」の 8）。
pub fn mostly_bold(input: &Input, line: &Line) -> bool {
    let bold = line
        .glyphs
        .iter()
        .filter(|&&gi| input.glyph_font(gi).is_some_and(|f| f.bold()))
        .count();
    bold * 2 > line.glyphs.len()
}

/// 手順 9：段と段、ページとページ、図と表をはさんだ段落をつなぎ、[`DraftBlock`] の列にする。
///
/// 前の段落が文末記号（`.`、`?`、`!`、`:`）で終わらず、次の段落が字下げなしで小文字から始まるなら、1 つにつなぐ。
/// 間にはさまる図と表は、つないだ段落の後ろに残る。
fn join_across(input: &Input, items: Vec<Item>) -> Vec<DraftBlock> {
    let mut out: Vec<DraftBlock> = Vec::new();
    // 最後に出した段落の位置と、その後ろに段の区切りか図と表だけが続いているか。
    let mut open: Option<usize> = None;
    let mut crossed = false;
    for item in items {
        match item {
            Item::Break => crossed = true,
            Item::Anchor(b) => {
                crossed = true;
                out.push(b);
            }
            Item::Display(span) => {
                open = None;
                out.push(DraftBlock::DisplayMath(span));
            }
            Item::Lines { group, indented } => {
                let joinable = crossed
                    && !indented
                    && starts_lowercase(input, &group)
                    && open.is_some_and(|k| match out.get(k) {
                        Some(DraftBlock::Lines(prev)) => !ends_sentence(input, prev),
                        _ => false,
                    });
                match (joinable, open.and_then(|k| out.get_mut(k))) {
                    (true, Some(DraftBlock::Lines(prev))) => prev.lines.extend(group.lines),
                    _ => {
                        open = Some(out.len());
                        out.push(DraftBlock::Lines(group));
                    }
                }
                crossed = false;
            }
        }
    }
    out
}

/// 段落の最後の文字が文末記号（`.`、`?`、`!`、`:`）か。
fn ends_sentence(input: &Input, group: &LineGroup) -> bool {
    let last = group
        .lines
        .last()
        .and_then(|l| l.glyphs.last())
        .map(|&gi| input.glyph_text(gi));
    match last.and_then(|t| core::str::from_utf8(t).ok()) {
        Some(t) => t.ends_with(['.', '?', '!', ':']),
        None => false,
    }
}

/// 段落の最初の文字が小文字か。
fn starts_lowercase(input: &Input, group: &LineGroup) -> bool {
    let first = group
        .lines
        .first()
        .and_then(|l| l.glyphs.first())
        .map(|&gi| input.glyph_text(gi));
    first
        .and_then(|t| core::str::from_utf8(t).ok())
        .and_then(|t| t.chars().next())
        .is_some_and(char::is_lowercase)
}

/// 文書の中で、行の途中にハイフンを含んで現れた語（英小文字にしたもの）の集合（手順 10）。
///
/// 行末のハイフンが本来のハイフンか、語を行末で分けたものかを、辞書を持たずに見分けるために使う。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct HyphenWords(BTreeSet<Vec<u8>>);

impl HyphenWords {
    /// `word`（英小文字にしたもの）が、行の途中にハイフンを含んで現れたか。
    pub fn contains(&self, word: &[u8]) -> bool {
        self.0.contains(word)
    }
}

/// 読み順の行から、行の途中にハイフンを含んで現れた語を集める（手順 10）。
/// 語は、英字の続きを `-` でつないだもの（両側に英字のある `-` を 1 つ以上含む）とする。
pub fn hyphenated_words(input: &Input, order: &ReadingOrder) -> HyphenWords {
    let mut set = BTreeSet::new();
    for column in &order.columns {
        for line in &column.lines {
            let text = lines::decompose_ligatures(&lines::line_text(input, line));
            let Ok(s) = core::str::from_utf8(&text) else {
                continue;
            };
            for token in s.split(|c: char| !(c.is_alphabetic() || c == '-')) {
                let token = token.trim_matches('-');
                if token.contains('-') && !token.contains("--") {
                    set.insert(token.to_lowercase().into_bytes());
                }
            }
        }
    }
    HyphenWords(set)
}

/// 行の最後の字形が、つなぎ直すハイフン（`-` か U+00AD）か。
fn trailing_hyphen(input: &Input, line: &Line) -> bool {
    let last = line.glyphs.last().map(|&gi| input.glyph_text(gi));
    matches!(last, Some(b"-" | [0xC2, 0xAD]))
}

/// 手順 10 の後半：行 `line` の最後のハイフンを除いて次の行 `next` とつなぐか、ハイフンを残してつなぐか。
/// ハイフンの前が 2 文字以上の英字で、次の行が小文字から始まるときだけ `Some` を返す。
/// `Some(true)` はハイフンを除く、`Some(false)` は残す。
fn hyphen_join(input: &Input, line: &Line, next: &Line, words: &HyphenWords) -> Option<bool> {
    if !trailing_hyphen(input, line) {
        return None;
    }
    let text = lines::decompose_ligatures(&lines::line_text(input, line));
    let text = core::str::from_utf8(&text).ok()?;
    let mut chars = text.chars();
    chars.next_back();
    let before: String = chars
        .rev()
        .take_while(|c| c.is_alphabetic())
        .collect::<Vec<char>>()
        .into_iter()
        .rev()
        .collect();
    if before.chars().count() < 2 {
        return None;
    }
    let next_text = lines::decompose_ligatures(&lines::line_text(input, next));
    let next_text = core::str::from_utf8(&next_text).ok()?;
    if !next_text.chars().next().is_some_and(char::is_lowercase) {
        return None;
    }
    let after: String = next_text
        .chars()
        .take_while(|c| c.is_alphabetic())
        .collect();
    let word = format!("{before}-{after}").to_lowercase();
    Some(!words.contains(word.as_bytes()))
}

/// 段落の候補の行から、[`Inline`] の列を作る。
///
/// - 入力：検査済みの `input`、段落の行 `group`、インライン数式 `math`（`Document::math` の中の位置と、数式の字形）、
///   行の途中にハイフンを含んで現れた語の集合 `words`（[`hyphenated_words`]）。
/// - 出力：読み順の [`Inline`] の列。数式の字形は、その数式の最初の字形の位置に [`Inline::Math`] を 1 つ置き、
///   文字列には入れない。行と行の間には空白を 1 つ入れる。
///   合字を構成する文字に分け、行末のハイフンをつなぐ（手順 10）。太字と斜体は字形のフォントから決め、
///   太字と斜体の組が変わるところで [`Inline::Text`] を分ける。
pub fn inlines(
    input: &Input,
    group: &LineGroup,
    math: &[(usize, &MathSpan)],
    words: &HyphenWords,
) -> Vec<Inline> {
    let mut out = Vec::new();
    let mut run = TextRun::default();
    let mut placed = vec![false; math.len()];
    let line_count = group.lines.len();
    for (li, line) in group.lines.iter().enumerate() {
        let next = group.lines.get(li + 1);
        // 行末のハイフンとその前の英字の字形、または次の行の先頭の字形が数式なら、ハイフンのつなぎ直しをしない。
        // `hyphen_join` は数式を区別しない行の文字列から前後の語を読むので、数式の `-` や変数を語の一部と取り違えるため。
        let in_math =
            |gi: Option<&usize>| gi.is_some_and(|g| math.iter().any(|(_, s)| s.glyphs.contains(g)));
        let tail_in_math = in_math(line.glyphs.last())
            || line
                .glyphs
                .iter()
                .rev()
                .skip(1)
                .take_while(|&&gi| {
                    let t = input.glyph_text(gi);
                    !t.is_empty()
                        && core::str::from_utf8(t).is_ok_and(|t| t.chars().all(char::is_alphabetic))
                })
                .any(|gi| in_math(Some(gi)));
        let hyphen = next
            .filter(|n| !tail_in_math && !in_math(n.glyphs.first()))
            .and_then(|n| hyphen_join(input, line, n, words));
        let mut prev_right: Option<i32> = None;
        let glyph_count = line.glyphs.len();
        for (k, &gi) in line.glyphs.iter().enumerate() {
            let Some(g) = input.glyphs.get(gi) else {
                continue;
            };
            let space = prev_right.is_some_and(|r| lines::needs_space(r, g));
            prev_right = Some(g.x.saturating_add(g.w));
            let owner = math.iter().position(|(_, s)| s.glyphs.contains(&gi));
            if let Some(m) = owner {
                if !placed.get(m).copied().unwrap_or(true) {
                    if space {
                        run.text.push(b' ');
                    }
                    run.flush(&mut out);
                    if let (Some(p), Some((index, _))) = (placed.get_mut(m), math.get(m)) {
                        *p = true;
                        out.push(Inline::Math(*index));
                    }
                }
                continue;
            }
            // 行末のハイフンを除いてつなぐときは、ハイフンの字形を出さない。
            if hyphen == Some(true) && k + 1 == glyph_count {
                continue;
            }
            let (bold, italic) = input
                .glyph_font(gi)
                .map_or((false, false), |f| (f.bold(), f.italic()));
            if space {
                run.text.push(b' ');
            }
            if !run.text.is_empty() && (run.bold, run.italic) != (bold, italic) {
                run.flush(&mut out);
            }
            run.bold = bold;
            run.italic = italic;
            run.text
                .extend_from_slice(&lines::decompose_ligatures(input.glyph_text(gi)));
        }
        if li + 1 < line_count && hyphen.is_none() {
            run.text.push(b' ');
        }
    }
    run.flush(&mut out);
    out
}

/// 作りかけの [`Inline::Text`]。
#[derive(Default)]
struct TextRun {
    text: Vec<u8>,
    bold: bool,
    italic: bool,
}

impl TextRun {
    /// 文字列を [`Inline::Text`] にして `out` に足し、太字と斜体を戻す。
    /// 戻さないと、数式の直後の空白だけが、数式の前の太字か斜体を引き継ぐため。
    fn flush(&mut self, out: &mut Vec<Inline>) {
        if !self.text.is_empty() {
            out.push(Inline::Text {
                text: core::mem::take(&mut self.text),
                bold: self.bold,
                italic: self.italic,
            });
        }
        self.bold = false;
        self.italic = false;
    }
}

/// 段落の候補の文字列（見出しの判定、題名、`alt` などに使う）。行を空白でつなぎ、合字を構成する文字に分ける。
pub fn group_text(input: &Input, group: &LineGroup) -> Vec<u8> {
    let mut out = Vec::new();
    for (i, line) in group.lines.iter().enumerate() {
        if i > 0 {
            out.push(b' ');
        }
        out.extend_from_slice(&lines::decompose_ligatures(&lines::line_text(input, line)));
    }
    out
}

#[cfg(test)]
mod tests;
