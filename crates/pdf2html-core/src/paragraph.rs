//! 行を段落にまとめ、段とページをまたいでつなぎ、合字を分けて行末のハイフンをつなぐ
//! （設計書 7 章「段組みと読み順の復元」の 8〜10）。
//!
//! 担当：コアの文字の流れ。

use crate::layout::median;
use crate::lines;
use crate::math;
use crate::thresholds;
use crate::types::{
    ColumnLines, Coord, DraftBlock, FootnoteDraft, Inline, Input, Line, LineGroup, MathSpan,
    ReadingOrder, Region,
};
use std::collections::{BTreeMap, BTreeSet};

/// 読み順の行を、段落の候補、別行数式、図、表のブロックに並べる。
///
/// - 入力：検査済みの `input`、図と表の字形を外したあとの読み順 `order`、図の範囲 `figures`、表の範囲 `tables`、
///   本文のフォントサイズ `body_size`。
/// - 出力：読み順に並べた [`DraftBlock`] の列。
///   - 段ごとに、先に [`math::find_display`] で別行数式を切り出し、残りの行を手順 8 の条件で段落の候補にまとめる。
///   - 段とページをまたぐ段落を手順 9 の条件でつなぐ。
///   - 段の下端の欄のうち、行頭が上付きの記号の行を含むもの（脚注の欄）は、記号の行ごとに [`DraftBlock::Footnote`] に分ける
///     （設計書 7 章「脚注の見分け方と分け方」）。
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
        let display = math::find_display_in_column(
            input,
            &column.lines,
            column.x_min,
            column.x_max,
            body_size,
        );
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
        let (column_lines, absorbed) = attach_script_lines(input, &column.lines, &used, body_size);
        // 行間の中央値は、添字だけの行を入れた後の行で求める。添字だけの行のベースラインは本文の行の間にあり、
        // 差を小さく見せて、本文の行間を段落の間と取り違えるため。
        let kept: Vec<&Line> = column_lines
            .iter()
            .zip(&absorbed)
            .filter(|&(_, &a)| !a)
            .map(|(l, _)| l)
            .collect();
        let spacing = column_line_spacing(&kept, body_size);
        let mut group: Vec<Line> = Vec::new();
        let flush = |items: &mut Vec<Item>, group: &mut Vec<Line>| {
            if let Some(first) = group.first() {
                items.push(Item::Lines {
                    indented: indented(input, column, first),
                    right: column.x_max,
                    group: LineGroup {
                        page: first.page,
                        lines: core::mem::take(group),
                    },
                });
            }
        };
        for (li, line) in column_lines.iter().enumerate() {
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
            if used.get(li).copied().unwrap_or(false) || absorbed.get(li).copied().unwrap_or(false)
            {
                continue;
            }
            let continues = group
                .last()
                .is_some_and(|prev| same_paragraph(input, group.first(), prev, line, spacing));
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
    join_across(input, items, body_size)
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
    /// 段落の候補。`indented` は最初の行が字下げされているか。`right` は段の右端。
    Lines {
        group: LineGroup,
        indented: bool,
        right: Coord,
    },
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

/// 手順 8 の前に、添字だけの行を隣の行に入れる（設計書 7 章「段組みと読み順の復元」の 8）。
///
/// - 入力：段の行 `lines`、別行数式に使った行の印 `used`、本文のフォントサイズ `body_size`。
/// - 出力：添字だけの行を入れた後の行の列（`lines` と同じ長さで、同じ位置に同じ行を置く）と、隣の行に入れた行の印。
///   入れた行の字形は、入れた先の行にちょうど 1 回ずつ移る。
///
/// 添字だけの行は、どの字形もフォントサイズが隣の行の基準の字形の 0.85 倍より小さく、どれかの字形がその基準の字形と
/// 縦の範囲で少しでも重なり、横の範囲が隣の行の横の範囲を左右に本文のフォントサイズの分だけ広げた範囲に入る行とする。
/// 隣の行は、別行数式に使っていない直前か直後の行で、直前を先に見る。
fn attach_script_lines(
    input: &Input,
    lines: &[Line],
    used: &[bool],
    body_size: i32,
) -> (Vec<Line>, Vec<bool>) {
    let mut out: Vec<Line> = lines.to_vec();
    let mut absorbed = vec![false; lines.len()];
    // ほかの行を入れた行。入れた行ごと別の行に入れると、入れた字形が消えるので、添字だけの行として見ない。
    let mut hosted = vec![false; lines.len()];
    let free = |k: usize| !used.get(k).copied().unwrap_or(true);
    let margin = i64::from(body_size);
    let attaches = |script: &Line, host: &Line| {
        let Some(base) = lines::base_glyph(input, host) else {
            return false;
        };
        let base_rect = base.rect();
        let mut overlap = false;
        for &gi in &script.glyphs {
            let Some(g) = input.glyphs.get(gi) else {
                return false;
            };
            if thresholds::SCRIPT_SIZE.ge(i64::from(g.size), i64::from(base.size)) {
                return false;
            }
            overlap |= lines::vertical_overlap(&g.rect(), &base_rect) > 0;
        }
        let inside = i64::from(script.bbox.x) >= i64::from(host.bbox.x) - margin
            && i64::from(script.bbox.right()) <= i64::from(host.bbox.right()) + margin;
        overlap && inside && script.page == host.page
    };
    for k in 0..lines.len() {
        if !free(k) || hosted.get(k).copied().unwrap_or(true) {
            continue;
        }
        let Some(script) = lines.get(k) else { continue };
        // 入れる先は、まだほかの行に入れていない行に限る（添字だけの行どうしを連鎖させない）。
        let host = [k.checked_sub(1), k.checked_add(1)]
            .into_iter()
            .flatten()
            .find(|&h| {
                free(h)
                    && !absorbed.get(h).copied().unwrap_or(true)
                    && out.get(h).is_some_and(|host| attaches(script, host))
            });
        let Some(h) = host else { continue };
        let Some(target) = out.get(h) else { continue };
        let mut glyphs = target.glyphs.clone();
        glyphs.extend(script.glyphs.iter().copied());
        if let Some(merged) = lines::make_line(input, target.page, glyphs)
            && let (Some(slot), Some(mark)) = (out.get_mut(h), absorbed.get_mut(k))
        {
            *slot = merged;
            *mark = true;
            if let Some(h) = hosted.get_mut(h) {
                *h = true;
            }
        }
    }
    (out, absorbed)
}

/// 段の行間の中央値：続く行のベースラインの差のうち、本文のフォントサイズの 0.2 倍を超えるものの中央値。
fn column_line_spacing(lines: &[&Line], body_size: i32) -> Option<i64> {
    let same_row = thresholds::FRAGMENT_BASELINE_JOIN.of(body_size);
    let mut deltas: Vec<i64> = lines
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
/// `first` は、まとめている段落の最初の行。箇条書きの項目なら、次の行がぶら下げの字下げより左に出たところで項目を終える。
fn same_paragraph(
    input: &Input,
    first: Option<&Line>,
    prev: &Line,
    next: &Line,
    spacing: Option<i64>,
) -> bool {
    let delta = i64::from(next.baseline) - i64::from(prev.baseline);
    // 行の外接矩形の間の空き。背の高いインライン数式を含む行は行間が広がっても、ここはほとんど空かない。
    let blank = i64::from(next.bbox.y) - i64::from(prev.bbox.bottom());
    let spaced = match spacing {
        Some(s) => {
            // 行間が 1.25 倍を超え、外接矩形の間も空いていれば、段落の間の空き（`\parskip`、定理の前後）とみなす。
            let skip = !thresholds::PARAGRAPH_SKIP.le(delta, s)
                && thresholds::PARAGRAPH_SKIP_BLANK.ge(blank, s);
            thresholds::PARAGRAPH_LINE_SPACING.le(delta, s) && !skip
        }
        None => true,
    };
    let size = lines::size_mode(input, next);
    // 箇条書きの項目の 2 行目は、行頭の記号の後ろの文字の左端にそろえて組まれる（ぶら下げの字下げ）。
    // 前の行の左端と比べると字下げに見えるので、行頭の記号の後ろの最初の字形の左端と比べる。
    let left = match bullet_text_left(input, prev) {
        Some(x) => x,
        None => prev.bbox.x,
    };
    let shift = i64::from(next.bbox.x) - i64::from(left);
    // 項目の後ろに字下げなしで続く段落（`itemize` の直後の行）は、項目の 2 行目より左から始まる。
    let leaves_item = first
        .and_then(|f| bullet_text_left(input, f))
        .is_some_and(|x| {
            thresholds::PARAGRAPH_INDENT.ge(i64::from(x) - i64::from(next.bbox.x), i64::from(size))
        });
    spaced
        && same_size(input, prev, next)
        && !thresholds::PARAGRAPH_INDENT.ge(shift, i64::from(size))
        && !starts_with_bullet(input, next)
        && !leaves_item
        && (heading_bold(input, prev) == mostly_bold(input, next)
            || bold_inside(input, first, prev, next))
        && !(starts_run_in(input, next) && line_ends_with(input, prev, SENTENCE_END))
}

/// 太字の行と太字でない行の境目が、見出しと本文の境目ではなく、段落の途中の太字の語句の端か（手順 8）。
///
/// 次のどちらかに当たれば真にする。
///
/// - 前の行が太字でなく、文末記号で終わらず、太字の次の行が小文字で始まる。見出しは文の途中から小文字で始まらないため。
/// - 前の行が太字で、まとめている段落の最初の行 `first` が太字でない。太字の行を既に本文の段落の途中とみなしているため。
///
/// 等幅のフォントの行は除く。プログラムの太字の予約語（`except:`）は、小文字で始まる別の行であるため。
///
/// 太字の語句が行の半分を超えて 2 行にまたがる段落が 3 つに分かれ、途中の行が見出しになったため
/// （Nemotron-Cascade、arXiv 2512.13607v2 の 4.5.2 節、2026-12-26）。
fn bold_inside(input: &Input, first: Option<&Line>, prev: &Line, next: &Line) -> bool {
    let lower = next
        .glyphs
        .first()
        .and_then(|&gi| core::str::from_utf8(input.glyph_text(gi)).ok())
        .and_then(|t| t.chars().next())
        .is_some_and(char::is_lowercase);
    let mono = next.glyphs.first().is_some_and(|&gi| {
        input
            .glyph_font(gi)
            .is_some_and(|f| crate::authors::mono_font(&f.name))
    });
    !mono
        && if heading_bold(input, prev) {
            first.is_some_and(|f| !heading_bold(input, f))
        } else {
            lower && !line_ends_with(input, prev, SENTENCE_END)
        }
}

/// 2 つの行のフォントサイズが同じとみなせるか（手順 8）。
///
/// 最頻値が同じか、上付きと下付きの字形を除いて数えた最頻値（[`base_size_mode`]）が同じなら同じとみなす。
/// 段落の最後の行がインライン数式だけ（`PE_{pos}.`）だと、添字の字形が行の半分以上を占めて最頻値が小さくなり、
/// その行だけが別の段落に分かれるためである（Transformer と LLaMA の論文の PDF、2026-12-07）。
/// 除いた最頻値だけで比べないのは、本文より大きい字形を含む行では本文の字形のほうが除かれるためである。
fn same_size(input: &Input, a: &Line, b: &Line) -> bool {
    lines::size_mode(input, a) == lines::size_mode(input, b)
        || base_size_mode(input, a) == base_size_mode(input, b)
}

/// 行の字形のうち、フォントサイズが行の基準の字形の 0.85 倍より小さい字形（上付きと下付き）を除いた、
/// フォントサイズの最頻値（同じ数なら小さいほう）。除くと字形が残らなければ行の `size`。
fn base_size_mode(input: &Input, line: &Line) -> Coord {
    let mut counts: BTreeMap<Coord, usize> = BTreeMap::new();
    for &gi in &line.glyphs {
        if let Some(g) = input.glyphs.get(gi)
            && thresholds::SCRIPT_SIZE.ge(i64::from(g.size), i64::from(line.size))
        {
            *counts.entry(g.size).or_insert(0) += 1;
        }
    }
    let mut best = line.size;
    let mut best_count = 0;
    for (&size, &count) in &counts {
        if count > best_count {
            best = size;
            best_count = count;
        }
    }
    best
}

/// 文末記号（手順 8、9）。
const SENTENCE_END: &[char] = &['.', '?', '!', ':'];

/// 段落の終わりにならない区切りの記号（手順 9）。
const CLAUSE_END: &[char] = &[',', ';'];

/// 前の行として見たときに太字の行か（手順 8）。字形の半分を超えるものが太字で、最後の字形も太字の行。
///
/// 最後の字形が太字でない行は、段落の頭の太字の見出し（`\paragraph`）の後ろに本文が続く 1 行目なので、
/// 太字の見出しの行として扱わない（LLaMA の論文の PDF の `English CommonCrawl [67%]. We preprocess`、2026-12-07）。
///
/// 最後の字形は、上付きと下付きの小さい字形を除いて選ぶ。太字の著者名の行の右肩の `∗` は太字でないため。
fn heading_bold(input: &Input, line: &Line) -> bool {
    let last_bold = line
        .glyphs
        .iter()
        .rev()
        .find(|&&gi| {
            input.glyphs.get(gi).is_some_and(|g| {
                thresholds::SCRIPT_SIZE.ge(i64::from(g.size), i64::from(line.size))
            })
        })
        .is_some_and(|&gi| input.glyph_font(gi).is_some_and(|f| f.bold()));
    last_bold && mostly_bold(input, line)
}

/// 行が段落の頭の太字の見出し（`Definition 1.`、`DPO outline.`）で始まるか（手順 8）。
///
/// 行頭から続く 2 字以上の太字の字形が文末記号で終わり、その後ろに太字でない字形が続く行とする。
fn starts_run_in(input: &Input, line: &Line) -> bool {
    let bold = |gi: usize| input.glyph_font(gi).is_some_and(|f| f.bold());
    let n = line.glyphs.iter().take_while(|&&gi| bold(gi)).count();
    let Some(&last) = n.checked_sub(1).and_then(|k| line.glyphs.get(k)) else {
        return false;
    };
    let ends = core::str::from_utf8(input.glyph_text(last))
        .ok()
        .is_some_and(|t| t.ends_with(SENTENCE_END));
    n >= 2 && n < line.glyphs.len() && ends
}

/// 段落 `prev` が `,` か `;` で終わり、段落 `next` の最初の行が、箇条書きの記号で始まらず、`prev` の最後の行と
/// フォントサイズの最頻値が同じで、どちらも太字の行か、どちらも太字の行でないか（手順 9）。
///
/// 箇条書きの記号を見るのは、`;` で終わる項目の次の項目（字下げなしで組んだもの）を前の項目につながないためである。
///
/// フォントサイズと太字を比べるのは、`,` や `;` で終わる札の行（CCS Concepts の語の列）の後ろの、段の始まりの
/// 見出し（`1 Introduction`）をつながないためである（`cgf-footer.tex`）。
fn continues_clause(input: &Input, prev: &LineGroup, next: &LineGroup) -> bool {
    let (Some(a), Some(b)) = (prev.lines.last(), next.lines.first()) else {
        return false;
    };
    line_ends_with(input, a, CLAUSE_END)
        && !starts_with_bullet(input, b)
        && lines::size_mode(input, a) == lines::size_mode(input, b)
        && mostly_bold(input, a) == mostly_bold(input, b)
}

/// 行の最後の字形の文字列が `ends` のどれかで終わるか。
fn line_ends_with(input: &Input, line: &Line, ends: &[char]) -> bool {
    line.glyphs
        .last()
        .and_then(|&gi| core::str::from_utf8(input.glyph_text(gi)).ok())
        .is_some_and(|t| t.ends_with(ends))
}

/// 箇条書きの行頭の記号（`itemize` の各段の記号と、よく使われる記号）。
const BULLETS: &[char] = &['•', '◦', '▪', '‣', '∙', '●', '■', '□', '○'];

/// 行が箇条書きの記号で始まるか（手順 8）。
///
/// 記号で始まる行は新しい段落（項目）の始まりとみなす。
/// 項目の 2 行目より左に記号が突き出るので、字下げの条件だけでは、前の項目の続きの行にまとめられるため
/// （ACM TOG の論文の PDF で起きた、2026-12-04）。
fn starts_with_bullet(input: &Input, line: &Line) -> bool {
    let (Some(&first), Some(&second)) = (line.glyphs.first(), line.glyphs.get(1)) else {
        return false;
    };
    let bullet = core::str::from_utf8(input.glyph_text(first))
        .ok()
        .and_then(|t| t.chars().next())
        .is_some_and(|c| BULLETS.contains(&c));
    // 記号の後ろに空きのある行だけにする。ACM の CCS Concepts の `•Computing methodologies` のように、
    // 記号に続けて組んだ行は、項目の始まりではないため（Kim18a で確かめた、2026-12-04）。
    let spaced = match (input.glyphs.get(first), input.glyphs.get(second)) {
        (Some(a), Some(b)) => lines::needs_space(a.rect().right(), b),
        _ => false,
    };
    bullet && spaced
}

/// 行が箇条書きの記号で始まるなら、記号の後ろの最初の字形の左端。
fn bullet_text_left(input: &Input, line: &Line) -> Option<Coord> {
    if !starts_with_bullet(input, line) {
        return None;
    }
    let gi = *line.glyphs.get(1)?;
    input.glyphs.get(gi).map(|g| g.x)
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
fn join_across(input: &Input, mut items: Vec<Item>, body_size: i32) -> Vec<DraftBlock> {
    let areas = footnote_items(input, &items, body_size);
    carry_mark_lines(input, &mut items, &areas);
    let mut out: Vec<DraftBlock> = Vec::new();
    // 最後に出した段落の位置と、その後ろに段の区切りか図と表だけが続いているか。
    let mut open: Option<usize> = None;
    let mut crossed = false;
    for (k, item) in items.into_iter().enumerate() {
        let area = areas.get(k).copied().unwrap_or(FootArea::No);
        match item {
            // 段の最後の脚注は、図や表と同じく、つなぐ段落の間にはさまっても、つないだ段落の後ろに残す。
            Item::Lines { group, right, .. } if area == FootArea::Notes => {
                out.extend(
                    split_notes(input, group, right)
                        .into_iter()
                        .map(DraftBlock::Footnote),
                );
            }
            Item::Lines { group, .. } if area == FootArea::Plain => {
                out.push(DraftBlock::Lines(group));
            }
            Item::Break => crossed = true,
            Item::Anchor(b) => {
                crossed = true;
                out.push(b);
            }
            Item::Display(span) => {
                open = None;
                out.push(DraftBlock::DisplayMath(span));
            }
            Item::Lines {
                group, indented, ..
            } => {
                // `,` と `;` で終わる段落は、次の段落が数字や大文字で始まっても続き（`(Smith et al.,` と `2022)`）。
                let lower = starts_lowercase(input, &group);
                let joinable = crossed
                    && !indented
                    && open.is_some_and(|k| match out.get(k) {
                        Some(DraftBlock::Lines(prev)) => {
                            (lower && !ends_sentence(input, prev))
                                || continues_clause(input, prev, &group)
                        }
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

/// 段の下端の欄の印（手順 9、設計書 7 章「脚注の見分け方と分け方」）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum FootArea {
    /// 段の下端の欄ではない。
    No,
    /// 段の下端の欄だが、行頭が上付きの記号の行がない。これまでどおり段落として、つないだ段落の後ろに置く。
    Plain,
    /// 脚注の欄。記号の行ごとに脚注に分ける。
    Notes,
}

/// 段の最後の脚注の段落の候補の印（手順 9）。
///
/// 脚注は、段の区切りの直前（間に図と表だけがはさまるものを含む）に続く、どの行もフォントサイズの最頻値が本文より小さい
/// 段落の候補の続きで、最初の字形が脚注の記号（数字、`*`、`∗`、`†`、`‡`、`§`、`¶`、`‖`）の段落の候補を 1 つ以上含むものとする。
/// 段の下端の脚注が、段をまたぐ段落の前半の後ろに来て、手順 9 のつなぎ方を止めるため（ACM TOG の論文の PDF で起きた、2026-12-04）。
/// そのうち、どれかの候補に行頭が上付きの記号の行があるものを脚注の欄（[`FootArea::Notes`]）とする。
/// 2 段組みの参考文献が `1.` のような番号で始まり、小さい字で段の下端まで続くと、前の条件だけでは脚注に見えるため。
fn footnote_items(input: &Input, items: &[Item], body_size: i32) -> Vec<FootArea> {
    let mut marks = vec![FootArea::No; items.len()];
    let small = |group: &LineGroup| {
        group
            .lines
            .first()
            .is_some_and(|l| lines::size_mode(input, l) < body_size)
            && group
                .lines
                .iter()
                .all(|l| lines::size_mode(input, l) < body_size)
    };
    let marked = |group: &LineGroup| {
        group
            .lines
            .first()
            .and_then(|l| l.glyphs.first())
            .and_then(|&gi| core::str::from_utf8(input.glyph_text(gi)).ok())
            .and_then(|t| t.chars().next())
            .is_some_and(|c| c.is_ascii_digit() || FOOTNOTE_MARKS.contains(&c))
    };
    // 段の終わりから前へ、図と表を飛ばしながら、本文より小さい段落の候補をたどる。
    let mut k = items.len();
    while k > 0 {
        // k は段の終わり（次の段の区切りか列の終わり）。
        let mut start = k;
        while start > 0 && !matches!(items.get(start - 1), Some(Item::Break)) {
            start -= 1;
        }
        // 段の中の [start, k) を後ろから見る。
        let mut run: Vec<usize> = Vec::new();
        let mut j = k;
        while j > start {
            j -= 1;
            match items.get(j) {
                Some(Item::Anchor(_)) => {}
                Some(Item::Lines { group, .. }) if small(group) => run.push(j),
                _ => break,
            }
        }
        // 小さい段落の候補の続きに、脚注の記号で始まるものが 1 つでもあれば、続き全体を脚注の欄とする。
        // acmart の 1 ページ目の左の段の下端では、記号のない著者の連絡先と著作権の欄が、記号で始まる行と同じ欄に続くため。
        let any_marked = run.iter().any(|&i| match items.get(i) {
            Some(Item::Lines { group, .. }) => marked(group),
            _ => false,
        });
        if any_marked {
            // 記号だけの行が別の段落の候補に分かれていても見つけられるよう、欄の行を上から順に並べてからつなぐ
            // （run は後ろから集めたので、逆にたどる）。
            let lines: Vec<Line> = run
                .iter()
                .rev()
                .filter_map(|&i| match items.get(i) {
                    Some(Item::Lines { group, .. }) => Some(group.lines.iter().cloned()),
                    _ => None,
                })
                .flatten()
                .collect();
            let notes = merge_mark_lines(input, lines)
                .iter()
                .any(|l| leading_mark(input, l) > 0);
            let area = if notes {
                FootArea::Notes
            } else {
                FootArea::Plain
            };
            for &i in &run {
                if let Some(m) = marks.get_mut(i) {
                    *m = area;
                }
            }
        }
        k = start.saturating_sub(1);
    }
    marks
}

/// 脚注の記号（数字のほか）。
const FOOTNOTE_MARKS: &[char] = &['*', '∗', '†', '‡', '§', '¶', '‖'];

/// 行頭の上付きの記号の字形の数（設計書 7 章「脚注の見分け方と分け方」）。記号の行でなければ 0。
///
/// 記号は、脚注の記号の文字で、フォントサイズが行の基準の字形の 0.85 倍より小さく、ベースラインが行のベースラインより
/// 行のフォントサイズの 0.2 倍以上高い字形の、行頭からの続きとする。後ろに記号でない字形が続かなければ 0。
fn leading_mark(input: &Input, line: &Line) -> usize {
    let raised = |gi: usize| {
        let Some(g) = input.glyphs.get(gi) else {
            return false;
        };
        let mark = core::str::from_utf8(input.glyph_text(gi))
            .ok()
            .and_then(|t| {
                let mut cs = t.chars();
                cs.next().filter(|_| cs.next().is_none())
            })
            .is_some_and(|c| c.is_ascii_digit() || FOOTNOTE_MARKS.contains(&c));
        let raise = i64::from(line.baseline) - i64::from(g.y);
        mark && math::detect::smaller(g.size, line.size)
            && thresholds::SUPERSCRIPT_RAISE.ge(raise, i64::from(line.size))
    };
    let n = line.glyphs.iter().take_while(|&&gi| raised(gi)).count();
    if n < line.glyphs.len() { n } else { 0 }
}

/// 記号の字形だけの行が、次の行の行頭の上付きの記号か（設計書 7 章「脚注の見分け方と分け方」）。
/// 記号と本文の間が行の断片に足す隙間より広いと、記号だけの行になるため。
fn is_mark_line(input: &Input, line: &Line, next: &Line) -> bool {
    let all_marks = line.glyphs.iter().all(|&gi| {
        core::str::from_utf8(input.glyph_text(gi))
            .ok()
            .and_then(|t| {
                let mut cs = t.chars();
                cs.next().filter(|_| cs.next().is_none())
            })
            .is_some_and(|c| c.is_ascii_digit() || FOOTNOTE_MARKS.contains(&c))
    });
    let raise = i64::from(next.baseline) - i64::from(line.baseline);
    all_marks
        && line.page == next.page
        && math::detect::smaller(line.size, next.size)
        && thresholds::SUPERSCRIPT_RAISE.ge(raise, i64::from(next.size))
        && raise < i64::from(next.size)
        && line.bbox.right() <= next.bbox.x
}

/// 脚注の欄の段落の候補の最後の行が記号の字形だけの行で、次の脚注の欄の段落の候補の最初の行の行頭の記号なら、
/// 次の候補の先頭に移す（[`is_mark_line`]）。記号だけの行が、別の段落の候補に分かれることがあるため。
fn carry_mark_lines(input: &Input, items: &mut [Item], areas: &[FootArea]) {
    for k in 0..items.len().saturating_sub(1) {
        let notes = |i: usize| areas.get(i) == Some(&FootArea::Notes);
        if !(notes(k) && notes(k + 1)) {
            continue;
        }
        let (head, tail) = items.split_at_mut(k + 1);
        let (Some(Item::Lines { group: a, .. }), Some(Item::Lines { group: b, .. })) =
            (head.last_mut(), tail.first_mut())
        else {
            continue;
        };
        let movable = match (a.lines.last(), b.lines.first()) {
            (Some(mark), Some(next)) => is_mark_line(input, mark, next),
            _ => false,
        };
        // 記号だけの候補は空になる。空の候補から split_notes は何も作らない。
        if movable && let Some(mark) = a.lines.pop() {
            b.lines.insert(0, mark);
        }
    }
}

/// 記号の字形だけの行を、次の行の行頭に入れる（[`is_mark_line`]）。
fn merge_mark_lines(input: &Input, lines: Vec<Line>) -> Vec<Line> {
    let mut out: Vec<Line> = Vec::with_capacity(lines.len());
    let mut pending: Option<Line> = None;
    for line in lines {
        if let Some(mark) = pending.take() {
            if is_mark_line(input, &mark, &line) {
                let mut merged = line;
                let mut glyphs = mark.glyphs;
                glyphs.extend(merged.glyphs);
                merged.glyphs = glyphs;
                merged.bbox = merged.bbox.union(&mark.bbox);
                out.push(merged);
                continue;
            }
            out.push(mark);
        }
        pending = Some(line);
    }
    out.extend(pending);
    out
}

/// 脚注の欄の段落の候補を、行頭が上付きの記号の行ごとに 1 つの脚注に分ける（設計書 7 章「脚注の見分け方と分け方」）。
/// 記号の行より前の行は、記号のない 1 つの脚注にする。記号の字形は脚注の本文から除き、記号の文字列にする。
/// 記号のない行でも、前の行の右端が段の右端 `right` からフォントサイズより左で終わっていれば、記号のない新しい脚注にする。
/// 前の行が行末まで埋まっていなければ、その行の脚注はそこで終わっているため。
fn split_notes(input: &Input, group: LineGroup, right: Coord) -> Vec<FootnoteDraft> {
    let mut out: Vec<FootnoteDraft> = Vec::new();
    let mut prev_short = false;
    for line in merge_mark_lines(input, group.lines) {
        let n = leading_mark(input, &line);
        let short = i64::from(line.bbox.right()) + i64::from(line.size) < i64::from(right);
        let starts = n > 0 || out.is_empty() || prev_short;
        prev_short = short;
        if starts {
            let label: Vec<u8> = line
                .glyphs
                .iter()
                .take(n)
                .flat_map(|&gi| input.glyph_text(gi).iter().copied())
                .collect();
            let mut body = line;
            body.glyphs.drain(..n);
            out.push(FootnoteDraft {
                label,
                group: LineGroup {
                    page: body.page,
                    lines: vec![body],
                },
            });
        } else if let Some(last) = out.last_mut() {
            last.group.lines.push(line);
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
/// あわせて、語の途中に大文字のある語（`McCandlish`）も、大文字小文字を区別して集める。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct HyphenWords {
    hyphenated: BTreeSet<Vec<u8>>,
    inner_capital: BTreeSet<Vec<u8>>,
}

impl HyphenWords {
    /// `word`（英小文字にしたもの）が、行の途中にハイフンを含んで現れたか。
    pub fn contains(&self, word: &[u8]) -> bool {
        self.hyphenated.contains(word)
    }

    /// `word`（大文字小文字は元のまま）が、語の途中に大文字のある語として行の途中に現れたか。
    fn contains_inner_capital(&self, word: &[u8]) -> bool {
        self.inner_capital.contains(word)
    }
}

/// 語の途中（2 文字目より後ろ）に、小文字の直後の大文字があるか（`McCandlish`、`DeepMind`）。
fn has_inner_capital(word: &str) -> bool {
    let chars: Vec<char> = word.chars().collect();
    chars
        .windows(2)
        .any(|w| matches!(w, [a, b] if a.is_lowercase() && b.is_uppercase()))
}

/// 読み順の行から、行の途中にハイフンを含んで現れた語を集める（手順 10）。
/// 語は、英字の続きを `-` でつないだもの（両側に英字のある `-` を 1 つ以上含む）とする。
pub fn hyphenated_words(input: &Input, order: &ReadingOrder) -> HyphenWords {
    let mut set = BTreeSet::new();
    let mut inner_capital = BTreeSet::new();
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
                } else if !token.contains('-') && has_inner_capital(token) {
                    inner_capital.insert(token.as_bytes().to_vec());
                }
            }
        }
    }
    HyphenWords {
        hyphenated: set,
        inner_capital,
    }
}

/// 行の最後の字形が、つなぎ直すハイフン（`-` か U+00AD）か。
fn trailing_hyphen(input: &Input, line: &Line) -> bool {
    let last = line.glyphs.last().map(|&gi| input.glyph_text(gi));
    matches!(last, Some(b"-" | [0xC2, 0xAD]))
}

/// 行 `line` の文字列（合字を分けたもの）が数字から始まるか。
fn next_starts_with_digit(input: &Input, line: &Line) -> bool {
    lines::line_text(input, line)
        .first()
        .is_some_and(u8::is_ascii_digit)
}

/// 行末のハイフンをつなぎ直すときの、ハイフンの前の語とつなぎ方（手順 10 の後半）。
struct HyphenSplit {
    /// ハイフンの前の語（英字の続き）を持つ字形の番号。
    before: Vec<usize>,
    /// 行末のハイフンの字形の番号。
    hyphen: usize,
    /// `true` はハイフンを除いてつなぐ、`false` はハイフンを残してつなぐ。
    remove: bool,
}

/// 手順 10 の後半：行 `line` の最後のハイフンを除いて次の行 `next` とつなぐか、ハイフンを残してつなぐか。
/// ハイフンの前が 2 文字以上の英字で、次の行が小文字か数字（ハイフンを残す）から始まるときか、次の行が大文字から始まり、
/// つないだ語が語の途中に大文字のある語として文書のほかの場所に現れるとき（ハイフンを除く）だけ `Some` を返す。
///
/// ハイフンの前の語は、行の文字列（空白は字形の隙間で入れたもの）でハイフンの直前から前へ英字をたどり、
/// 空白か英字でない文字で止める。その文字を持つ字形を `before` に返すのは、段落で数式の判定をこの語の字形だけに限るため。
/// 字形の列には空白がないので、字形だけで英字をたどると、同じ行の前のほうの数式の変数まで語に入る（設計書 7 章の 10）。
fn hyphen_split(
    input: &Input,
    line: &Line,
    next: &Line,
    words: &HyphenWords,
) -> Option<HyphenSplit> {
    let &hyphen = line.glyphs.last()?;
    if input.glyph_text(hyphen) == "–".as_bytes() && next_starts_with_digit(input, next) {
        // `pages 179–` と `190` のように、数の範囲の `–`（U+2013）で行が終わり、次の行が数字から始まるなら、
        // 範囲の続きなので、`–` を残して空白を入れずにつなぐ（設計書 7 章の 10）。
        return Some(HyphenSplit {
            before: Vec::new(),
            hyphen,
            remove: false,
        });
    }
    if !trailing_hyphen(input, line) {
        return None;
    }
    let (text, owners) = lines::line_text_with_glyphs(input, line);
    // ハイフンの字形のバイトを除いた、行の前の部分。
    let end = owners
        .iter()
        .rposition(|o| *o != Some(hyphen))
        .map_or(0, |p| p.saturating_add(1));
    let head = core::str::from_utf8(text.get(..end)?).ok()?;
    let start = head
        .char_indices()
        .rev()
        .take_while(|(_, c)| c.is_alphabetic())
        .last()
        .map_or(end, |(i, _)| i);
    let before = head.get(start..)?;
    if before.chars().count() < 2 {
        return None;
    }
    let mut before_glyphs: Vec<usize> = owners.get(start..end)?.iter().flatten().copied().collect();
    before_glyphs.dedup();
    let next_text = lines::decompose_ligatures(&lines::line_text(input, next));
    let next_text = core::str::from_utf8(&next_text).ok()?;
    if next_text.chars().next().is_some_and(char::is_uppercase) {
        // 次の行が大文字から始まっても、ハイフンを除いてつないだ語が、語の途中に大文字のある語として文書のほかの場所に
        // 現れるならつなぐ。LLaMA の参考文献の `Sam Mc-` と `Candlish` が `Mc- Candlish` と表示されていたため（2026-12-07）。
        let after: String = next_text
            .chars()
            .take_while(|c| c.is_alphabetic())
            .collect();
        let joined = format!("{before}{after}");
        if words.contains_inner_capital(joined.as_bytes()) {
            return Some(HyphenSplit {
                before: before_glyphs,
                hyphen,
                remove: true,
            });
        }
        return None;
    }
    if next_text.chars().next().is_some_and(|c| c.is_ascii_digit()) {
        // `LLaMA-` と `65B` のように、次の行が数字から始まるなら、型番や版の名前の一部なので、
        // ハイフンを残して空白を入れずにつなぐ（設計書 7 章の 10）。
        return Some(HyphenSplit {
            before: before_glyphs,
            hyphen,
            remove: false,
        });
    }
    if !next_text.chars().next().is_some_and(char::is_lowercase) {
        return None;
    }
    let after: String = next_text
        .chars()
        .take_while(|c| c.is_alphabetic())
        .collect();
    let word = format!("{before}-{after}").to_lowercase();
    Some(HyphenSplit {
        before: before_glyphs,
        hyphen,
        remove: !words.contains(word.as_bytes()),
    })
}

/// 行 `line` の文字列（合字を分けたもの）を `out` に足す。前の行 `prev` があれば、その間を手順 10 の規則でつなぐ。
///
/// 前の行の行末のハイフンを除いてつなぐならハイフンを `out` から除き、ハイフンを残してつなぐなら何も入れず、
/// どちらでもなければ `sep` を入れる。題名と著者（ブロックの間は `sep` を変える）と代替文字列に使う。
/// 数式は区別しない（これらにはインライン数式を探さないため）。
pub fn push_line_text(
    input: &Input,
    out: &mut Vec<u8>,
    prev: Option<&Line>,
    line: &Line,
    words: &HyphenWords,
    sep: &[u8],
) {
    if let Some(prev) = prev {
        match hyphen_split(input, prev, line, words).map(|s| s.remove) {
            Some(true) => {
                for h in [&b"-"[..], &[0xC2, 0xAD][..]] {
                    if out.ends_with(h) {
                        out.truncate(out.len().saturating_sub(h.len()));
                        break;
                    }
                }
            }
            Some(false) => {}
            None => out.extend_from_slice(sep),
        }
    }
    out.extend_from_slice(&lines::decompose_ligatures(&lines::line_text(input, line)));
}

/// 段落の候補の行から、[`Inline`] の列を作る。
///
/// - 入力：検査済みの `input`、段落の行 `group`、インライン数式 `math`（`Document::math` の中の位置と、数式の字形）、
///   行の途中にハイフンを含んで現れた語の集合 `words`（[`hyphenated_words`]）。
/// - 出力：読み順の [`Inline`] の列。数式の字形は、その数式の最初の字形の位置に [`Inline::Math`] を 1 つ置き、
///   文字列には入れない。行と行の間には空白を 1 つ入れる。
///   合字を構成する文字に分け、行末のハイフンをつなぐ（手順 10）。太字、斜体、等幅は字形のフォントから決め、
///   太字、斜体、等幅の組が変わるところで [`Inline::Text`] を分ける。
///   右肩の記号 `marks`（[`math::find_marks`] の字形の続き）は、続きの最初の字形の位置に
///   [`Inline::FootnoteRef`]（指す脚注はまだ決めない）を 1 つ置き、文字列には入れない。
pub fn inlines(
    input: &Input,
    group: &LineGroup,
    math: &[(usize, &MathSpan)],
    marks: &[Vec<usize>],
    words: &HyphenWords,
) -> Vec<Inline> {
    let mut out = Vec::new();
    let mut run = TextRun::default();
    let mut placed = vec![false; math.len()];
    let line_count = group.lines.len();
    for (li, line) in group.lines.iter().enumerate() {
        let next = group.lines.get(li + 1);
        // 行末のハイフンの字形、ハイフンの前の語の字形、次の行の先頭の字形のどれかが数式なら、ハイフンのつなぎ直しをしない。
        // `hyphen_split` は数式を区別しない行の文字列から前後の語を読むので、数式の `-` や変数を語の一部と取り違えるため。
        let in_math =
            |gi: Option<&usize>| gi.is_some_and(|g| math.iter().any(|(_, s)| s.glyphs.contains(g)));
        let hyphen = next
            .filter(|n| !in_math(n.glyphs.first()))
            .and_then(|n| hyphen_split(input, line, n, words))
            .filter(|s| !in_math(Some(&s.hyphen)) && !s.before.iter().any(|g| in_math(Some(g))))
            .map(|s| s.remove);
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
            if let Some(mark) = marks.iter().find(|r| r.contains(&gi)) {
                // 数式と同じく、続きの最初の字形の位置に 1 つだけ置く。
                if mark.first() == Some(&gi) {
                    if space {
                        run.text.push(b' ');
                    }
                    run.flush(&mut out);
                    let label: Vec<u8> = mark
                        .iter()
                        .flat_map(|&m| input.glyph_text(m).iter().copied())
                        .collect();
                    out.push(Inline::FootnoteRef {
                        label,
                        page: line.page,
                        target: None,
                    });
                }
                continue;
            }
            // 行末のハイフンを除いてつなぐときは、ハイフンの字形を出さない。
            if hyphen == Some(true) && k + 1 == glyph_count {
                continue;
            }
            let (bold, italic, mono) = input.glyph_font(gi).map_or((false, false, false), |f| {
                (f.bold(), f.italic(), crate::authors::mono_font(&f.name))
            });
            if space {
                run.text.push(b' ');
            }
            if !run.text.is_empty() && (run.bold, run.italic, run.mono) != (bold, italic, mono) {
                run.flush(&mut out);
            }
            run.bold = bold;
            run.italic = italic;
            run.mono = mono;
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
    mono: bool,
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
                mono: self.mono,
            });
        }
        self.bold = false;
        self.italic = false;
        self.mono = false;
    }
}

/// 段落の候補の文字列（見出しの判定などに使う）。行を空白でつなぎ、合字を構成する文字に分ける。
/// 行末のハイフンはそのまま残す。見出しの番号の照合のように、PDF の文字列のまま比べる判定に使うため。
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

/// 題名、著者、代替文字列にする行の列の文字列（設計書 7 章「題名、著者、概要」、「段組みと読み順の復元」の 10）。
/// 行を空白でつなぎ、合字を構成する文字に分け、行末のハイフンを手順 10 の規則でつなぐ。
pub fn group_text_joined(input: &Input, group: &LineGroup, words: &HyphenWords) -> Vec<u8> {
    let mut out = Vec::new();
    let mut prev: Option<&Line> = None;
    for line in &group.lines {
        push_line_text(input, &mut out, prev, line, words, b" ");
        prev = Some(line);
    }
    out
}

#[cfg(test)]
mod tests;
