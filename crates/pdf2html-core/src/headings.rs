//! 見出しと節の番号、題名、著者、概要、節の ID（設計書 7 章「目次と見出し」）。
//!
//! 担当：コアの文字の流れ。

use crate::lines;
use crate::paragraph;
use crate::thresholds;
use crate::types::{Coord, DraftBlock, FrontMatter, HeadingInfo, Id, IdKind, Input, LineGroup};
use std::collections::{BTreeMap, BTreeSet};

/// 番号のない見出しの名前の一覧（大文字小文字を区別せずに比べる）と、ID に使う名前（設計書 7 章「見出しの候補」）。
const NAMES: &[(&str, &str)] = &[
    ("abstract", "abstract"),
    ("acknowledgments", "acknowledgments"),
    ("acknowledgements", "acknowledgments"),
    ("acknowledgment", "acknowledgments"),
    ("acknowledgement", "acknowledgments"),
    ("references", "references"),
    ("bibliography", "bibliography"),
    ("参考文献", "references"),
    ("appendix", "appendix"),
];

/// 番号の種類。番号が飛んで戻るかは、同じ種類の番号どうしで比べる。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum NumberKind {
    /// `3`、`3.2`、`3.2.1`。
    Arabic,
    /// `IV.`。
    Roman,
    /// 参考文献の後ろの `A`、`A.1`。
    Appendix,
}

/// 見出しの番号を読んだ結果。
#[derive(Clone, Debug, PartialEq, Eq)]
struct Number {
    kind: NumberKind,
    /// 比べるための値の列（`3.2` は `[3, 2]`、`IV` は `[4]`、`A.1` は `[1, 1]`）。
    key: Vec<u32>,
    /// 見出しの深さ（1〜3）。
    depth: u8,
    /// 番号の文字列（末尾の `.` を除いたもの）。
    text: Vec<u8>,
    /// 番号を除いた見出しの文字列。
    rest: Vec<u8>,
}

/// ブロックの書式（フォントサイズの最頻値と、太字の字形が半分を超えるか）。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
struct Style {
    size: Coord,
    bold: bool,
}

/// 見出しの候補（深さを決める前）。
struct Candidate {
    style: Style,
    number: Option<Number>,
    text: Vec<u8>,
    name: Option<&'static str>,
}

/// ブロックのうち、見出しになるものを決める。
///
/// - 入力：検査済みの `input`、[`crate::paragraph::group_blocks`] の出力 `blocks`、本文のフォントサイズ。
/// - 出力：`blocks` と同じ長さの列。見出しになる [`DraftBlock::Lines`] の位置に [`HeadingInfo`] を入れ、
///   ほかは `None` にする。見出しの深さは 1〜3。`HeadingInfo::text` には番号を除いた見出しの文字列を入れる。
///
/// 設計書 7 章「見出しの候補」「見出しの深さ」の規則で決める。
///
/// 題名のブロックと、題名から最初の番号か名前の見出しまでの 1 ページ目のブロック（著者）は、見出しの候補にしない。
/// 題名が `100 Years of …` のように番号の形で始まると、後ろの `1 Introduction` が番号の飛んで戻る見出しとして除かれ、
/// 題名と著者の書式が番号のない見出しの深さの順位を押し下げるため。
/// 題名より上のブロック（[`above_title_blocks`]）も見出しの候補にしない。
pub fn detect(input: &Input, blocks: &[DraftBlock], body_size: i32) -> Vec<Option<HeadingInfo>> {
    let title = title_blocks(input, blocks, body_size);
    let above = above_title_blocks(blocks, &title);
    let mut cands: Vec<Option<Candidate>> = Vec::with_capacity(blocks.len());
    let mut after_refs = false;
    let mut last: BTreeMap<NumberKind, Vec<u32>> = BTreeMap::new();
    for (i, block) in blocks.iter().enumerate() {
        // 段の下端の脚注は飛ばして次のブロックを見る。段の最後の行の見出しの後ろに、その段の脚注が来るため。
        let next = blocks
            .get(i + 1..)
            .and_then(|rest| rest.iter().find(|b| !matches!(b, DraftBlock::Footnote(_))));
        let next_is_lines = matches!(next, Some(DraftBlock::Lines(_)));
        let next_is_float = matches!(next, Some(DraftBlock::Figure(_) | DraftBlock::Table(_)));
        let cand = match block {
            DraftBlock::Lines(g) if !title.contains(&i) && !above.contains(&i) => {
                candidate(input, g, body_size, after_refs)
            }
            _ => None,
        };
        // 次のブロックは段落か見出しに限る。ただし番号のある見出しは、次が図か表でもよい。
        // LLaMA の付録の `B MMLU` の節は表だけで、見出しの次のブロックが表になり、見出しにならなかったため（2026-12-07）。
        let cand = cand.filter(|c| next_is_lines || (next_is_float && c.number.is_some()));
        let cand = cand.filter(|c| match &c.number {
            // 番号が直前の同じ種類の見出しの番号から飛んで戻るもの（`3`、`4` のあとの `2`）は除く。
            Some(n) => last.get(&n.kind).is_none_or(|prev| n.key > *prev),
            None => true,
        });
        if let Some(c) = &cand {
            if let Some(n) = &c.number {
                last.insert(n.kind, n.key.clone());
            }
            // 付録の表題（`Appendix`）の後ろも付録とみなす。付録が参考文献より前にある論文で、`A. …` が番号のない見出しに
            // なったため（Nemotron-Cascade、arXiv 2512.13607v2、2026-12-26）。
            if matches!(c.name, Some("references" | "bibliography" | "appendix")) {
                after_refs = true;
            }
        }
        cands.push(cand);
    }
    if let Some(&t) = title.last() {
        let stop = (t + 1..blocks.len()).find(|&i| {
            on_first_page(blocks, i)
                && cands
                    .get(i)
                    .and_then(Option::as_ref)
                    .is_some_and(|c| c.number.is_some() || c.name.is_some())
        });
        if let Some(stop) = stop {
            for c in cands.get_mut(t + 1..stop).into_iter().flatten() {
                *c = None;
            }
        }
    }
    assign_levels(cands)
}

/// 番号の後ろの文字の左端にそろえて折り返した見出しの 2 行目のブロックを、1 行目のブロックにつなぐ
/// （設計書 7 章「見出しの候補」）。
///
/// - 入力：検査済みの `input`、[`crate::paragraph::group_blocks`] の出力 `blocks`、本文のフォントサイズ。
/// - 出力：つないだブロックの列。つながなかったブロックは、元の順のまま残す。
///
/// 2 行目は 1 行目の左端（番号の左端）より右から始まるので、段落にまとめる手順 8 では字下げとみなされ、別のブロックになる。
/// LLaMA の `3.6 Massive Multitask Language` と `Understanding` が 2 つの `<h3>` になっていたため（2026-12-07）。
/// つなぐのは、1 行のブロックどうしで、次をすべて満たすときだけにする。
/// - 前のブロックの行が番号の形で始まり、太字か本文より大きい。
/// - 次のブロックの行が同じページ、同じフォントサイズ、同じ太字かどうかで、番号の形で始まらない。
/// - 次の行のベースラインが、前の行よりフォントサイズの 1.5 倍以内だけ下にある。
/// - 次の行の左端が、前の行の番号の後ろの最初の字形の左端から、フォントサイズの 0.5 倍より近い。
pub fn join_wrapped(input: &Input, blocks: Vec<DraftBlock>, body_size: i32) -> Vec<DraftBlock> {
    let mut out: Vec<DraftBlock> = Vec::with_capacity(blocks.len());
    for block in blocks {
        if let (Some(DraftBlock::Lines(prev)), DraftBlock::Lines(next)) = (out.last_mut(), &block)
            && let ([a], [b]) = (prev.lines.as_slice(), next.lines.as_slice())
            && wraps_heading(input, a, b, body_size)
        {
            prev.lines.push(b.clone());
            continue;
        }
        out.push(block);
    }
    out
}

/// 行 `b` が、番号のある見出しの行 `a` の折り返しの続きか（[`join_wrapped`] の条件）。
fn wraps_heading(
    input: &Input,
    a: &crate::types::Line,
    b: &crate::types::Line,
    body_size: i32,
) -> bool {
    let text_of =
        |l: &crate::types::Line| String::from_utf8(lines::line_text(input, l)).unwrap_or_default();
    let (ta, tb) = (text_of(a), text_of(b));
    let numbered = |t: &str| parse_number(t.trim(), false).or_else(|| parse_number(t.trim(), true));
    if numbered(&ta).is_none() || numbered(&tb).is_some() {
        return false;
    }
    let size = lines::size_mode(input, a);
    let bold = paragraph::mostly_bold(input, a);
    if !(bold || size > body_size)
        || a.page != b.page
        || lines::size_mode(input, b) != size
        || paragraph::mostly_bold(input, b) != bold
    {
        return false;
    }
    let delta = i64::from(b.baseline) - i64::from(a.baseline);
    if delta <= 0 || !thresholds::PARAGRAPH_LINE_SPACING.le(delta, i64::from(size)) {
        return false;
    }
    // 番号の後ろの最初の字形：番号の字形のあとで、最初に空白の空く字形。
    let mut prev_right: Option<Coord> = None;
    let mut text_left: Option<Coord> = None;
    for &gi in &a.glyphs {
        let Some(g) = input.glyphs.get(gi) else {
            continue;
        };
        if prev_right.is_some_and(|r| lines::needs_space(r, g)) {
            text_left = Some(g.x);
            break;
        }
        prev_right = Some(g.x.saturating_add(g.w));
    }
    let Some(left) = text_left else {
        return false;
    };
    let shift = (i64::from(b.bbox.x) - i64::from(left)).abs();
    !thresholds::PARAGRAPH_INDENT.ge(shift, i64::from(size))
}

/// ブロックの最初の行が 1 ページ目にあるか。段落の候補でなければ `false`。
fn on_first_page(blocks: &[DraftBlock], i: usize) -> bool {
    match blocks.get(i) {
        Some(DraftBlock::Lines(g)) => g.lines.first().is_some_and(|l| l.page == 0),
        _ => false,
    }
}

/// 題名のブロック（設計書 7 章「題名、著者、概要」）。
///
/// 1 ページ目の上半分で、フォントサイズ（行の最頻値）が最も大きく、本文より 1 pt 以上大きい行のブロックと、
/// それに続く同じフォントサイズのブロック。
fn title_blocks(input: &Input, blocks: &[DraftBlock], body_size: i32) -> Vec<usize> {
    let half = input.pages.first().map_or(0, |p| p.height / 2);
    let upper_size = |i: usize| -> Option<Coord> {
        let DraftBlock::Lines(g) = blocks.get(i)? else {
            return None;
        };
        let mut best: Option<Coord> = None;
        for l in &g.lines {
            if l.page == 0 && lines::center(&l.bbox).1 < half {
                let s = lines::size_mode(input, l);
                best = Some(best.map_or(s, |b: Coord| b.max(s)));
            }
        }
        best
    };
    let mut max: Option<(usize, Coord)> = None;
    for i in 0..blocks.len() {
        if let Some(s) = upper_size(i)
            && max.is_none_or(|(_, m)| s > m)
        {
            max = Some((i, s));
        }
    }
    let mut out = Vec::new();
    if let Some((first, size)) = max
        && i64::from(size) - i64::from(body_size) >= i64::from(thresholds::HEADING_SIZE_DIFF)
    {
        out.push(first);
        let mut i = first + 1;
        while upper_size(i) == Some(size) && block_size(input, blocks, i) == Some(size) {
            out.push(i);
            i += 1;
        }
    }
    out
}

/// 題名より上のブロック（設計書 7 章「題名、著者、概要」）。
///
/// 題名のブロック `title` より前の段落の候補で、行がすべて 1 ページ目にあり、どの行の下端も、題名の最初のブロックの
/// 1 ページ目の行の上端の最小値より上にあるもの。題名がなければ空。
/// 行の下端で限るのは、題名を取り違えたときに、題名の左右に並ぶ本文まで題名の脚注にしないため。
fn above_title_blocks(blocks: &[DraftBlock], title: &[usize]) -> Vec<usize> {
    let Some(&first) = title.first() else {
        return Vec::new();
    };
    let Some(DraftBlock::Lines(g)) = blocks.get(first) else {
        return Vec::new();
    };
    let Some(top) = g
        .lines
        .iter()
        .filter(|l| l.page == 0)
        .map(|l| l.bbox.y)
        .min()
    else {
        return Vec::new();
    };
    (0..first)
        .filter(|&i| match blocks.get(i) {
            Some(DraftBlock::Lines(g)) => {
                !g.lines.is_empty()
                    && g.lines
                        .iter()
                        .all(|l| l.page == 0 && l.bbox.bottom() <= top)
            }
            _ => false,
        })
        .collect()
}

/// 1 つのブロックが見出しの候補かを決める（設計書 7 章「見出しの候補」）。
fn candidate(
    input: &Input,
    group: &LineGroup,
    body_size: i32,
    after_refs: bool,
) -> Option<Candidate> {
    if group.lines.is_empty() || group.lines.len() > 2 {
        return None;
    }
    // 行頭がメタ情報の札（CCS Concepts など）のブロックは、太字でも見出しにせず段落に残す。
    // Kim18a では、Abstract の見出しの後ろの太字の CCS Concepts が見出しになり、目次の最初の項目になっていたため。
    if starts_with_front_label(input, group) {
        return None;
    }
    let raw = paragraph::group_text(input, group);
    let text = core::str::from_utf8(&raw).ok()?.trim();
    if text.is_empty() || text.ends_with(['.', '!', ':']) {
        return None;
    }
    // `?` で終わる行は、番号のある見出しだけを候補にする（下の parse_number の分岐）。
    // DPO の `6.1 How well can DPO optimize the RLHF objective?` のような問いの形の小節の見出しを段落にしないため（2026-12-07）。
    let question = text.ends_with('?');
    let style = block_style(input, group);
    let name = name_of(text);
    if name.is_some() && !question {
        return Some(Candidate {
            style,
            number: None,
            text: text.as_bytes().to_vec(),
            name,
        });
    }
    if let Some(number) = parse_number(text, after_refs) {
        // 本文と同じフォントサイズで太字でなく、行頭が番号の形に合うだけの行（番号つきの箇条書き、脚注）は除く。
        // 本文より小さい脚注も除くため、本文より大きいか太字のものだけを候補にする。
        if style.size > body_size || style.bold {
            let rest = number.rest.clone();
            return Some(Candidate {
                style,
                number: Some(number),
                text: rest,
                name: None,
            });
        }
        return None;
    }
    if question {
        return None;
    }
    // 番号のある見出しの番号だけが太字の形（`3.` に続く太字でない見出し）を除かないよう、番号を読んだあとで確かめる。
    if run_in_bold(input, group) {
        return None;
    }
    let larger =
        i64::from(style.size) - i64::from(body_size) >= i64::from(thresholds::HEADING_SIZE_DIFF);
    // 本文より 1 pt 以上小さい太字は見出しにしない（図や表の中の小さい太字の文字が見出しになるため）。
    let smaller =
        i64::from(body_size) - i64::from(style.size) >= i64::from(thresholds::HEADING_SIZE_DIFF);
    if larger || (style.bold && !smaller) {
        return Some(Candidate {
            style,
            number: None,
            text: text.as_bytes().to_vec(),
            name: None,
        });
    }
    None
}

/// ブロックの書式。
fn block_style(input: &Input, group: &LineGroup) -> Style {
    let mut sizes: BTreeMap<Coord, usize> = BTreeMap::new();
    let mut bold = 0usize;
    let mut total = 0usize;
    for line in &group.lines {
        for &gi in &line.glyphs {
            let Some(g) = input.glyphs.get(gi) else {
                continue;
            };
            *sizes.entry(g.size).or_insert(0) += 1;
            total += 1;
            if input.glyph_font(gi).is_some_and(|f| f.bold()) {
                bold += 1;
            }
        }
    }
    let mut size = 0;
    let mut best = 0;
    for (&s, &n) in &sizes {
        if n > best {
            size = s;
            best = n;
        }
    }
    Style {
        size,
        bold: bold * 2 > total,
    }
}

/// 段落の先頭が太字の句で始まり `.` で終わり、そのあとに太字でない字形が続くか（LaTeX の `\paragraph`）。
/// そういうブロックは見出しにせず、段落の中の太字にする（設計書 7 章「見出しの深さ」）。
fn run_in_bold(input: &Input, group: &LineGroup) -> bool {
    let mut prefix = Vec::new();
    let mut saw_plain = false;
    for line in &group.lines {
        for &gi in &line.glyphs {
            let bold = input.glyph_font(gi).is_some_and(|f| f.bold());
            if bold && !saw_plain {
                prefix.extend_from_slice(input.glyph_text(gi));
            } else if !bold {
                saw_plain = true;
            }
        }
    }
    saw_plain && !prefix.is_empty() && prefix.ends_with(b".")
}

/// 名前の一覧に当たれば、ID に使う名前を返す。
fn name_of(text: &str) -> Option<&'static str> {
    let lower = text.to_lowercase();
    NAMES.iter().find(|(n, _)| *n == lower).map(|(_, id)| *id)
}

/// 行頭の番号を読む（設計書 7 章「見出しの候補」の表）。
///
/// 参考文献の後ろでは、付録の `I.` をローマ数字の 1 と読まないよう、付録の形を先に試す
/// （`IV.` のような 2 文字以上のローマ数字は付録の形に合わないので、ローマ数字のまま読む）。
fn parse_number(text: &str, after_refs: bool) -> Option<Number> {
    parse_arabic(text).or_else(|| {
        if after_refs {
            parse_appendix(text).or_else(|| parse_roman(text))
        } else {
            parse_roman(text)
        }
    })
}

/// 番号の後ろの空白と見出しの文字列。空白がないか、文字列が空なら `None`。
fn after_number(rest: &str) -> Option<Vec<u8>> {
    let trimmed = rest.trim_start();
    if trimmed.len() == rest.len() || trimmed.is_empty() {
        return None;
    }
    Some(trimmed.as_bytes().to_vec())
}

/// 先頭の ASCII の数字の続き。
fn leading_digits(s: &str) -> &str {
    let n = s.bytes().take_while(u8::is_ascii_digit).count();
    s.get(..n).unwrap_or("")
}

/// `^\d+(\.\d+){0,2}\.?\s`。
fn parse_arabic(text: &str) -> Option<Number> {
    let mut key = Vec::new();
    let mut pos = 0usize;
    loop {
        let rest = text.get(pos..)?;
        let digits = leading_digits(rest);
        if digits.is_empty() {
            return None;
        }
        key.push(digits.parse::<u32>().ok()?);
        pos += digits.len();
        let after = text.get(pos..)?;
        let more = after.starts_with('.')
            && after
                .get(1..)
                .is_some_and(|s| s.bytes().next().is_some_and(|b| b.is_ascii_digit()));
        if !more {
            break;
        }
        pos += 1;
    }
    if key.len() > 3 {
        return None;
    }
    let number = text.get(..pos)?.as_bytes().to_vec();
    let mut rest = text.get(pos..)?;
    if let Some(r) = rest.strip_prefix('.') {
        rest = r;
    }
    let depth = u8::try_from(key.len()).ok()?;
    Some(Number {
        kind: NumberKind::Arabic,
        key,
        depth,
        text: number,
        rest: after_number(rest)?,
    })
}

/// `^[IVX]+\.\s`。
fn parse_roman(text: &str) -> Option<Number> {
    let n = text
        .bytes()
        .take_while(|b| matches!(b, b'I' | b'V' | b'X'))
        .count();
    if n == 0 {
        return None;
    }
    let numeral = text.get(..n)?;
    let rest = text.get(n..)?.strip_prefix('.')?;
    let value = roman_value(numeral)?;
    Some(Number {
        kind: NumberKind::Roman,
        key: vec![value],
        depth: 1,
        text: numeral.as_bytes().to_vec(),
        rest: after_number(rest)?,
    })
}

/// ローマ数字（I、V、X だけ）の値。0 になるものは `None`。
fn roman_value(s: &str) -> Option<u32> {
    let values: Vec<u32> = s
        .bytes()
        .map(|b| match b {
            b'I' => 1,
            b'V' => 5,
            _ => 10,
        })
        .collect();
    let mut total: i64 = 0;
    for (k, &v) in values.iter().enumerate() {
        let next = values.get(k + 1).copied().unwrap_or(0);
        if v < next {
            total -= i64::from(v);
        } else {
            total += i64::from(v);
        }
    }
    u32::try_from(total).ok().filter(|&v| v > 0)
}

/// 参考文献の後ろの `^[A-Z](\.\d+)?\.?\s`。
fn parse_appendix(text: &str) -> Option<Number> {
    let letter = text.bytes().next().filter(u8::is_ascii_uppercase)?;
    let mut pos = 1usize;
    let mut key = vec![u32::from(letter - b'A') + 1];
    let after = text.get(pos..)?;
    if let Some(r) = after.strip_prefix('.') {
        let digits = leading_digits(r);
        if !digits.is_empty() {
            key.push(digits.parse::<u32>().ok()?);
            pos += 1 + digits.len();
        }
    }
    let number = text.get(..pos)?.as_bytes().to_vec();
    let mut rest = text.get(pos..)?;
    if let Some(r) = rest.strip_prefix('.') {
        rest = r;
    }
    let depth = u8::try_from(key.len()).ok()?;
    Some(Number {
        kind: NumberKind::Appendix,
        key,
        depth,
        text: number,
        rest: after_number(rest)?,
    })
}

/// 候補に深さを付ける（設計書 7 章「見出しの深さ」）。
///
/// 番号のある見出しは番号の深さにする。番号のない見出しは、番号のある見出しと同じ書式ならその深さにし、
/// なければ候補の書式をフォントサイズの大きい順（同じなら太字を先）に並べた順位で深さを決める（3 で頭打ち）。
fn assign_levels(cands: Vec<Option<Candidate>>) -> Vec<Option<HeadingInfo>> {
    let mut by_style: BTreeMap<Style, u8> = BTreeMap::new();
    let mut styles: BTreeSet<(core::cmp::Reverse<Coord>, core::cmp::Reverse<bool>)> =
        BTreeSet::new();
    for c in cands.iter().flatten() {
        styles.insert((
            core::cmp::Reverse(c.style.size),
            core::cmp::Reverse(c.style.bold),
        ));
        if let Some(n) = &c.number {
            by_style.entry(c.style).or_insert(n.depth);
        }
    }
    let rank = |s: Style| -> u8 {
        let key = (core::cmp::Reverse(s.size), core::cmp::Reverse(s.bold));
        let r = styles.iter().take_while(|&&k| k != key).count();
        u8::try_from(r + 1).unwrap_or(3).min(3)
    };
    cands
        .into_iter()
        .map(|c| {
            c.map(|c| {
                let level = match &c.number {
                    Some(n) => n.depth.clamp(1, 3),
                    None => by_style
                        .get(&c.style)
                        .copied()
                        .unwrap_or_else(|| rank(c.style)),
                };
                HeadingInfo {
                    level,
                    number: c.number.map(|n| n.text),
                    text: c.text,
                    name: c.name.map(|n| n.as_bytes().to_vec()),
                }
            })
        })
        .collect()
}

/// 題名、著者、概要のブロックを決める。
///
/// - 入力：検査済みの `input`、`blocks`、[`detect`] の出力 `headings`、本文のフォントサイズ。
/// - 出力：`blocks` の中の位置。ここに入れたブロックは、本文の節にも見出しにも出さない（[`FrontMatter`]）。
///
/// 設計書 7 章「題名、著者、概要」の規則で決める。
/// 題名は、1 ページ目の上半分で、フォントサイズ（行の最頻値）が最も大きく、本文より 1 pt 以上大きい行のブロックと、
/// それに続く同じフォントサイズのブロックにする。題名より上のブロックは [`above_title_blocks`] で決める。
pub fn front_matter(
    input: &Input,
    blocks: &[DraftBlock],
    headings: &[Option<HeadingInfo>],
    body_size: i32,
) -> FrontMatter {
    let fm_title = title_blocks(input, blocks, body_size);
    let mut fm = FrontMatter {
        above_title: above_title_blocks(blocks, &fm_title),
        title: fm_title,
        ..FrontMatter::default()
    };
    let half = input.pages.first().map_or(0, |p| p.height / 2);
    let on_first_page = |i: usize| on_first_page(blocks, i);
    let after_title = fm.title.last().map_or(0, |&t| t + 1);
    let is_heading = |i: usize| headings.get(i).is_some_and(Option::is_some);
    let heading_name = |i: usize| {
        headings
            .get(i)
            .and_then(Option::as_ref)
            .and_then(|h| h.name.as_deref())
    };
    // 概要。
    let abstract_heading =
        (after_title..blocks.len()).find(|&i| heading_name(i) == Some(b"abstract"));
    // 著者を止める段落らしいブロック。題名から最初の見出しまでの間の、1 ページ目にあるもの。
    // 番号も名前もない見出しの後ろまで探すと、`Introduction` のような見出しの後ろの本文の段落を概要にしてしまうため、
    // どの見出しでも探すのをやめる。
    let first_heading = (after_title..blocks.len()).find(|&i| is_heading(i));
    let paragraph_stop = if fm.title.is_empty() {
        None
    } else {
        let limit = first_heading.unwrap_or(blocks.len());
        (after_title..limit).find(|&i| on_first_page(i) && body_like(input, blocks, i, body_size))
    };
    // 段落らしいブロックから概要を始めるのは、後ろに見出しがあるときだけにする。
    // 見出しの見つからない文書（メモなど）では、本文の段落が同じフォントサイズで続き、本文が丸ごと概要に入るため。
    let abstract_start = paragraph_stop.filter(|_| first_heading.is_some());
    if let Some(h) = abstract_heading {
        fm.abstract_heading = Some(h);
        let first_size = block_size(input, blocks, h + 1);
        let mut i = h + 1;
        while matches!(blocks.get(i), Some(DraftBlock::Lines(_)))
            && !is_heading(i)
            && block_size(input, blocks, i) == first_size
        {
            fm.abstract_blocks.push(i);
            i += 1;
        }
    } else if let Some(p) = abstract_start {
        // 見出しのない概要は、段落らしいブロックから、同じフォントサイズで続く 1 ページ目のブロックを、
        // 行頭がメタ情報の札に当たる手前までにする（acmart の CCS Concepts とキーワード、IEEE の Index Terms）。
        let first_size = block_size(input, blocks, p);
        fm.abstract_blocks.push(p);
        let mut i = p + 1;
        while let Some(DraftBlock::Lines(g)) = blocks.get(i) {
            if is_heading(i)
                || !on_first_page(i)
                || block_size(input, blocks, i) != first_size
                || starts_with_front_label(input, g)
            {
                break;
            }
            fm.abstract_blocks.push(i);
            i += 1;
        }
    } else {
        let first_numbered = (after_title..blocks.len()).find(|&i| {
            headings
                .get(i)
                .and_then(Option::as_ref)
                .is_some_and(|h| h.number.is_some())
        });
        // 見出しの直前のメタ情報の札のブロック（acmart の ACM Reference Format）は飛ばす。
        // 概要と札の間の空きで 2 つのブロックに分かれると、札のブロックが概要になり、概要が著者に入るため。
        let before = |f: usize| {
            let mut p = f.checked_sub(1)?;
            while p > after_title
                && matches!(blocks.get(p), Some(DraftBlock::Lines(g)) if starts_with_front_label(input, g))
            {
                p -= 1;
            }
            Some(p)
        };
        if let Some(f) = first_numbered
            && let Some(p) = before(f)
            && p >= after_title
            && !fm.title.is_empty()
            && !is_heading(p)
            && on_first_page(p)
            && matches!(blocks.get(p), Some(DraftBlock::Lines(_)))
            // 見出しの後ろの最初の段落より大きいフォントサイズのブロックは、題名の直後の著者なので概要にしない。
            // 概要のない 1 段組みの論文（標準の `article`）では、12 pt の著者が最初の見出しの直前に来るため。
            // 文書全体の本文のフォントサイズと比べないのは、参考文献の項目の多い文書では、本文のフォントサイズが
            // 参考文献の小さいフォントサイズになり、概要まで大きいとみなされるため（`acm-float-refs.tex`）。
            && block_size(input, blocks, p).is_some_and(|s| {
                let after = (f + 1..blocks.len())
                    .find(|&i| !is_heading(i) && matches!(blocks.get(i), Some(DraftBlock::Lines(_))))
                    .and_then(|i| block_size(input, blocks, i))
                    .unwrap_or(body_size);
                s <= after
            })
        {
            fm.abstract_blocks.push(p);
        }
    }
    // 著者：題名と、概要か最初の見出しとの間にあるブロック。その手前でも、段落らしいブロックで止める。
    if !fm.title.is_empty() {
        let numbered_or_named = |i: usize| {
            headings
                .get(i)
                .and_then(Option::as_ref)
                .is_some_and(|h| h.number.is_some() || h.name.is_some())
        };
        let stop = fm
            .abstract_heading
            .into_iter()
            .chain(fm.abstract_blocks.first().copied())
            .chain((after_title..blocks.len()).find(|&i| numbered_or_named(i)))
            .min()
            .filter(|&s| on_first_page(s))
            .or_else(|| (after_title..blocks.len()).find(|&i| is_heading(i) && on_first_page(i)));
        let stop = stop.into_iter().chain(paragraph_stop).min();
        for i in after_title..blocks.len() {
            if stop.is_some_and(|s| i >= s) {
                break;
            }
            // 題名と著者の間にはさまる図、表、別行数式は飛ばして続ける。
            let Some(DraftBlock::Lines(g)) = blocks.get(i) else {
                continue;
            };
            let Some(first) = g.lines.first() else {
                continue;
            };
            if first.page != 0 {
                break;
            }
            // 止める位置が 1 ページ目にないときは、ページの上半分のブロックだけを著者にする。
            if stop.is_none() && lines::center(&first.bbox).1 >= half {
                break;
            }
            fm.authors.push(i);
        }
    }
    fm
}

/// 見出しのない概要を止めるメタ情報の札（設計書 7 章「題名、著者、概要」）。小文字で書き、大文字小文字を区別せずに前方一致で比べる。
const FRONT_LABELS: &[&[u8]] = &[
    b"ccs concepts",
    b"additional key words",
    b"keywords",
    b"key words",
    b"index terms",
    b"acm reference format",
];

/// ブロックの文字列が、メタ情報の札で始まるか。
fn starts_with_front_label(input: &Input, group: &LineGroup) -> bool {
    let raw = paragraph::group_text(input, group);
    let start = raw
        .iter()
        .position(|b| !b.is_ascii_whitespace())
        .unwrap_or(raw.len());
    let text = raw.get(start..).unwrap_or(&[]);
    FRONT_LABELS.iter().any(|label| {
        text.get(..label.len())
            .is_some_and(|head| head.eq_ignore_ascii_case(label))
    })
}

/// 段落らしいブロックか（設計書 7 章「題名、著者、概要」）。
///
/// 本文と同じかより小さいフォントサイズで、3 行以上あり、最後の行を除く行の右端が、
/// ブロックの行の右端の最大値から本文のフォントサイズの半分以内にそろうブロック（両端揃えの段落）。
/// 著者の行は 1 行か、中央か左にそろえた短い行なので当たらない。
fn body_like(input: &Input, blocks: &[DraftBlock], i: usize, body_size: i32) -> bool {
    let Some(DraftBlock::Lines(g)) = blocks.get(i) else {
        return false;
    };
    if g.lines.len() < 3 || block_style(input, g).size > body_size {
        return false;
    }
    let right = |l: &crate::types::Line| i64::from(l.bbox.x) + i64::from(l.bbox.w);
    let Some(max) = g.lines.iter().map(right).max() else {
        return false;
    };
    let tolerance = i64::from(body_size) / 2;
    g.lines
        .iter()
        .take(g.lines.len() - 1)
        .all(|l| max - right(l) <= tolerance)
}

/// ブロックのフォントサイズの最頻値。段落の候補でなければ `None`。
fn block_size(input: &Input, blocks: &[DraftBlock], i: usize) -> Option<Coord> {
    match blocks.get(i)? {
        DraftBlock::Lines(g) => Some(block_style(input, g).size),
        _ => None,
    }
}

/// 見出しの列に、節の ID を出てきた順に付ける（設計書 7 章「節の ID と目次」）。
///
/// - 番号のある見出しは番号から（`3.2` は `sec-3-2`）、名前の一覧の見出しは名前から（`sec-references`）作る。
/// - 番号も名前もない見出しと、番号か名前から ID を作れない見出しは、そういう見出しの出てきた順の番号から
///   `sec-u-1`、`sec-u-2` と作る。
/// - 同じ ID が先に出ていれば、後のものに `--2`、`--3` と続く番号を付ける。
///
/// PDF の文字列から ID を作らないため、ID の文字は `[a-z0-9-]` に限られる。
pub fn assign_ids(headings: &[&HeadingInfo]) -> Vec<Id> {
    let mut used: BTreeSet<Id> = BTreeSet::new();
    let mut unnamed = 0usize;
    let mut out = Vec::with_capacity(headings.len());
    for h in headings {
        let from_number = h
            .number
            .as_deref()
            .and_then(|n| crate::number_id(IdKind::Section, n));
        let from_name = || h.name.as_deref().and_then(|n| Id::new(IdKind::Section, n));
        let base = match from_number.or_else(from_name) {
            Some(id) => id,
            None => {
                unnamed += 1;
                Id::numbered(IdKind::Section, b"u-", unnamed)
            }
        };
        let mut id = base.clone();
        let mut n = 1usize;
        while used.contains(&id) {
            n += 1;
            id = base.with_suffix(n);
        }
        used.insert(id.clone());
        out.push(id);
    }
    out
}

#[cfg(test)]
mod tests;
