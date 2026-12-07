//! 参考文献の一覧と、本文の引用と相互参照のリンク（設計書 7 章「参考文献と相互参照のリンク」）。
//!
//! 担当：図・表・参考文献。
//! 項目に分けるには行の位置が要るので、[`find_references`] は段落を文字列にする前に呼び、
//! リンクを作る [`link`] は Document を組み立てたあとに呼ぶ。

use crate::figures::{decompose_ligatures, is_roman, line_text_normalized, number_len};
use crate::lines;
use crate::thresholds;
use crate::types::{
    Block, Document, DraftBlock, HeadingInfo, Id, IdKind, Inline, Input, Line, LineGroup, Reference,
};
use std::collections::{BTreeMap, BTreeSet};

/// 参考文献の 1 項目（Document に入れる前の、行のままのもの）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RefDraft {
    /// ID（`bib-`）。重ならないように付けたもの。
    pub id: Id,
    /// ラベル（`[12]`、`12.` など。ラベルのない形式では空）。
    pub label: Vec<u8>,
    /// 本文の行（ラベルの字形を除いたもの）。
    pub group: LineGroup,
}

/// 参考文献の節の、項目に分けた結果。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RefSection {
    /// 参考文献の見出しの位置（`drafts` の中の位置）。
    pub heading: usize,
    /// 参考文献の見出しと最後の項目の間にある図と表（[`DraftBlock::Figure`]、[`DraftBlock::Table`]）の位置（昇順）。
    /// 呼び出し側は、これらを参考文献の見出しの直前の節の末尾に元の順で置き、元の位置では出さない
    /// （設計書 7 章「参考文献の一覧」）。最後の項目より後ろの図と表は含めない。
    pub floats: Vec<usize>,
    /// 参考文献にした [`DraftBlock::Lines`] の位置（昇順）。呼び出し側は、最初の位置に
    /// [`Block::References`] を 1 つ置き、残りの位置のブロックは出さない。
    pub blocks: Vec<usize>,
    /// 項目（出てきた順）。
    pub items: Vec<RefDraft>,
}

/// 参考文献の見出し（`References`、`Bibliography`、`参考文献`。大文字小文字を区別しない）から次の見出しまでの
/// 段落の候補を、項目に分ける（設計書 7 章「参考文献の一覧」）。
///
/// - 入力：検査済みの `input`、[`crate::paragraph::group_blocks`] の出力 `drafts`、
///   本文の見出しの位置と判定の結果 `headings`（`drafts` の中の位置の昇順）。
/// - 出力：参考文献の見出しがないか、その下に行がなければ `None`。
pub fn find_references(
    input: &Input,
    drafts: &[DraftBlock],
    headings: &[(usize, &HeadingInfo)],
) -> Option<RefSection> {
    let k = headings
        .iter()
        .position(|(_, h)| is_reference_heading(&h.text))?;
    let start = headings.get(k)?.0;
    let end = headings.get(k + 1).map_or(drafts.len(), |(i, _)| *i);
    let mut blocks = Vec::new();
    let mut groups: Vec<&LineGroup> = Vec::new();
    for i in start.saturating_add(1)..end {
        if let Some(DraftBlock::Lines(g)) = drafts.get(i)
            && !g.lines.is_empty()
        {
            blocks.push(i);
            groups.push(g);
        }
    }
    let lines: Vec<&Line> = groups.iter().flat_map(|g| g.lines.iter()).collect();
    if lines.is_empty() {
        return None;
    }
    let raw = split_by_labels(input, &lines)
        .or_else(|| split_by_hanging_indent(&lines))
        .unwrap_or_else(|| {
            groups
                .iter()
                .map(|g| RawItem {
                    label: None,
                    lines: g.lines.clone(),
                })
                .collect()
        });
    let mut used: BTreeSet<Id> = BTreeSet::new();
    let mut items = Vec::with_capacity(raw.len());
    for (k, item) in raw.into_iter().enumerate() {
        let base = item
            .label
            .as_ref()
            .and_then(|l| l.number)
            .and_then(|n| Id::new(IdKind::Bib, n.to_string().as_bytes()))
            .unwrap_or_else(|| Id::numbered(IdKind::Bib, b"", k + 1));
        let id = unique(&used, &base);
        used.insert(id.clone());
        let page = item.lines.first().map_or(0, |l| l.page);
        items.push(RefDraft {
            id,
            label: item.label.map(|l| l.text).unwrap_or_default(),
            group: LineGroup {
                page,
                lines: item.lines,
            },
        });
    }
    // 浮動の図と表は、参考文献が始まった後のページの上に刷られると、読み順では項目の間に来る。
    // 最後の項目より後ろの図と表は、付録の見出しの前に来た付録の図かもしれないので動かさない。
    let last = blocks.last().copied().unwrap_or(start);
    let floats = (start.saturating_add(1)..last)
        .filter(|&i| {
            matches!(
                drafts.get(i),
                Some(DraftBlock::Figure(_) | DraftBlock::Table(_))
            )
        })
        .collect();
    Some(RefSection {
        heading: start,
        floats,
        blocks,
        items,
    })
}

fn is_reference_heading(text: &[u8]) -> bool {
    let t = decompose_ligatures(text).trim_ascii().to_ascii_lowercase();
    t == b"references" || t == b"bibliography" || t == "参考文献".as_bytes()
}

/// 行頭のラベルの種類。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum LabelKind {
    /// `[12]`。
    BracketNumber,
    /// `[Kim18]`。
    BracketAlpha,
    /// `12.`。
    Dotted,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Label {
    kind: LabelKind,
    /// 行の文字列のうちラベルの部分（`[12]`、`12.`）。
    text: Vec<u8>,
    /// 数字のラベルの番号。
    number: Option<u64>,
}

struct RawItem {
    label: Option<Label>,
    lines: Vec<Line>,
}

/// 行頭のラベルを読む。
fn parse_label(text: &[u8]) -> Option<Label> {
    if text.first() == Some(&b'[') {
        let close = text.iter().take(34).position(|&b| b == b']')?;
        let inner = text.get(1..close)?;
        if inner.is_empty() || inner.contains(&b'[') {
            return None;
        }
        let numeric = inner.iter().all(u8::is_ascii_digit);
        return Some(Label {
            kind: if numeric {
                LabelKind::BracketNumber
            } else {
                LabelKind::BracketAlpha
            },
            text: text.get(..=close)?.to_vec(),
            number: if numeric { parse_u64(inner) } else { None },
        });
    }
    let digits = text.iter().take_while(|b| b.is_ascii_digit()).count();
    if (1..=4).contains(&digits)
        && text.get(digits) == Some(&b'.')
        && text.get(digits + 1).is_none_or(|&b| b == b' ')
    {
        return Some(Label {
            kind: LabelKind::Dotted,
            text: text.get(..=digits)?.to_vec(),
            number: parse_u64(text.get(..digits)?),
        });
    }
    None
}

fn parse_u64(digits: &[u8]) -> Option<u64> {
    if digits.is_empty() || digits.len() > 9 {
        return None;
    }
    let mut v: u64 = 0;
    for &b in digits {
        if !b.is_ascii_digit() {
            return None;
        }
        v = v * 10 + u64::from(b - b'0');
    }
    Some(v)
}

/// 行頭のラベルで区切る（「参考文献の一覧」の 1）。最初の行がラベルで始まらなければ `None`。
fn split_by_labels(input: &Input, lines: &[&Line]) -> Option<Vec<RawItem>> {
    let first = lines.first()?;
    let kind = parse_label(&line_text_normalized(input, first))?.kind;
    let mut items: Vec<RawItem> = Vec::new();
    let mut prev_number: Option<u64> = None;
    for line in lines {
        let label = parse_label(&line_text_normalized(input, line)).filter(|l| {
            l.kind == kind
                && (kind != LabelKind::Dotted
                    || prev_number.is_none()
                    || l.number == prev_number.and_then(|n| n.checked_add(1)))
        });
        match label {
            Some(label) => {
                prev_number = label.number;
                let rest = strip_label_glyphs(input, line, &label.text);
                items.push(RawItem {
                    label: Some(label),
                    lines: rest.into_iter().collect(),
                });
            }
            None => match items.last_mut() {
                Some(item) => item.lines.push((*line).clone()),
                None => return None,
            },
        }
    }
    Some(items)
}

/// 行の先頭から、ラベル（空白を除いたバイト数）にあたる字形を除いた行。字形が残らなければ `None`。
fn strip_label_glyphs(input: &Input, line: &Line, label: &[u8]) -> Option<Line> {
    let want = label.iter().filter(|&&b| b != b' ').count();
    let mut count = 0usize;
    let mut k = 0usize;
    while count < want {
        let Some(&gi) = line.glyphs.get(k) else {
            break;
        };
        let t = decompose_ligatures(input.glyph_text(gi));
        count = count.saturating_add(t.iter().filter(|&&b| b != b' ').count());
        k += 1;
    }
    let rest: Vec<usize> = line.glyphs.iter().skip(k).copied().collect();
    lines::make_line(input, line.page, rest)
}

/// ぶら下げインデントで区切る（「参考文献の一覧」の 2）。
/// ページが変わるか前の行より上に戻ったところで区切った行の続きごとに、左端の最小から
/// フォントサイズの 0.5 倍以上右にある行を 2 行目以降とする。
fn split_by_hanging_indent(lines: &[&Line]) -> Option<Vec<RawItem>> {
    let mut continuation = vec![false; lines.len()];
    let mut start = 0usize;
    while start < lines.len() {
        let mut end = start + 1;
        while let (Some(prev), Some(next)) = (lines.get(end - 1), lines.get(end)) {
            if next.page != prev.page || next.bbox.y < prev.bbox.y {
                break;
            }
            end += 1;
        }
        let run = lines.get(start..end).unwrap_or(&[]);
        let left = run.iter().map(|l| l.bbox.x).min().unwrap_or(0);
        for (k, l) in run.iter().enumerate() {
            let dx = i64::from(l.bbox.x) - i64::from(left);
            if let Some(c) = continuation.get_mut(start + k) {
                *c = thresholds::PARAGRAPH_INDENT.ge(dx, i64::from(l.size));
            }
        }
        start = end;
    }
    if continuation.first().copied().unwrap_or(true) || !continuation.iter().any(|&c| c) {
        return None;
    }
    let mut items: Vec<RawItem> = Vec::new();
    for (line, &cont) in lines.iter().zip(&continuation) {
        match items.last_mut() {
            Some(item) if cont => item.lines.push((*line).clone()),
            _ => items.push(RawItem {
                label: None,
                lines: vec![(*line).clone()],
            }),
        }
    }
    Some(items)
}

/// ラベルのない形式の参考文献の一覧に、同じ形のラベルを付ける（設計書 7 章「参考文献の一覧」、issue #85）。
///
/// - 入力：1 つの一覧の項目（書き換える）。
/// - 出力：なし。どの項目にも刷られたラベルがなければ、すべての項目から著者と年のラベル（`[Kim et al., 2018]`）が
///   作れるときはそれを、1 つでも作れないときは一覧の中の順番のラベル（`[3]`）を、すべての項目に付ける。
///   刷られたラベルのある項目が 1 つでもあれば何もしない。
pub fn label_unlabeled(references: &mut [Reference]) {
    if references.is_empty() || references.iter().any(|r| !r.label.is_empty()) {
        return;
    }
    let author_years: Option<Vec<Vec<u8>>> = references
        .iter()
        .map(|r| author_year_label(&inline_text(&r.body)))
        .collect();
    match author_years {
        Some(labels) => {
            for (r, inner) in references.iter_mut().zip(labels) {
                r.label = bracketed(&inner);
                r.label_generated = true;
            }
        }
        None => {
            for (k, r) in references.iter_mut().enumerate() {
                r.label = bracketed((k + 1).to_string().as_bytes());
                r.label_generated = true;
            }
        }
    }
}

fn bracketed(inner: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(inner.len() + 2);
    out.push(b'[');
    out.extend_from_slice(inner);
    out.push(b']');
    out
}

/// 項目の文から作る著者と年のラベルの中身（`Kim et al., 2018`、`Lee and Park, 2019`、`Park, 2020a`）。
/// 最初の著者の姓か年が取れなければ `None`。
fn author_year_label(body: &[u8]) -> Option<Vec<u8>> {
    let body = body.trim_ascii_start();
    let first = first_surname(body)?;
    let (year_at, year) = find_year(body)?;
    let end = sentence_end(body).map_or(year_at, |e| e.min(year_at));
    let mut authors = body.get(..end)?;
    while let Some((&last, rest)) = authors.split_last()
        && matches!(last, b' ' | b'(' | b',')
    {
        authors = rest;
    }
    let mut out = first;
    if authors.windows(5).any(|w| w == b"et al") {
        out.extend_from_slice(b" et al.");
    } else if let Some((sep_at, sep_len)) = last_and(authors) {
        let before = authors.get(..sep_at)?.trim_ascii_end();
        let before = before.strip_suffix(b",").unwrap_or(before);
        let commas = before.iter().filter(|&&b| b == b',').count();
        let surname_first = {
            let w = name_len(authors);
            w >= 2 && authors.get(w) == Some(&b',')
        };
        let two = commas == 0 || (surname_first && commas == 1);
        match (two, first_surname(authors.get(sep_at + sep_len..)?)) {
            (true, Some(second)) => {
                out.extend_from_slice(b" and ");
                out.extend_from_slice(&second);
            }
            _ => out.extend_from_slice(b" et al."),
        }
    }
    out.extend_from_slice(b", ");
    out.extend_from_slice(&year);
    Some(out)
}

/// 最後の ` and ` か ` & ` の位置と長さ。
fn last_and(s: &[u8]) -> Option<(usize, usize)> {
    let and = s.windows(5).rposition(|w| w == b" and ").map(|p| (p, 5));
    let amp = s.windows(3).rposition(|w| w == b" & ").map(|p| (p, 3));
    match (and, amp) {
        (Some(a), Some(b)) => Some(if a.0 > b.0 { a } else { b }),
        (a, b) => a.or(b),
    }
}

/// 文の終わりの `. `（`.` を含まない 2 字以上の語の後ろの `. `）の `.` の位置。
/// `A. M. Turing` や `J.-Y. Zhu` のイニシャルの後ろでは切らない。
fn sentence_end(s: &[u8]) -> Option<usize> {
    let mut start = 0usize;
    for (i, w) in s.windows(2).enumerate() {
        if w.first() == Some(&b' ') {
            start = i + 1;
        }
        if w == b". " {
            let word = s.get(start..i).unwrap_or(&[]);
            let chars = core::str::from_utf8(word).map_or(word.len(), |t| t.chars().count());
            if chars >= 2 && !word.contains(&b'.') {
                return Some(i);
            }
        }
    }
    None
}

/// `base` が使われていなければそのまま、使われていれば `--2`、`--3` と続く番号を付けた ID。
fn unique(used: &BTreeSet<Id>, base: &Id) -> Id {
    if !used.contains(base) {
        return base.clone();
    }
    let mut n = 2usize;
    loop {
        let id = base.with_suffix(n);
        if !used.contains(&id) {
            return id;
        }
        n += 1;
    }
}

/// 図、表、数式、参考文献の ID の重なりをなくし、本文の引用と、図、表、数式、節への参照をリンクにする。
///
/// - 入力：見出しと段落まで組み立て、参考文献を [`Block::References`] にした `doc`（書き換える）。
/// - 出力：なし。次のように `doc` を書き換える。
///   - 同じ ID が先に出ていれば、後のものに `--2`、`--3` を付ける。先か後かは、概要、節の順のブロックの順で決める
///     （設計書 7 章「図、表、数式、節への参照」）。
///   - 本文と概要の段落、図と表のキャプション、表のセルの [`Inline::Text`] のうち、引用と参照に当たる部分を
///     [`Inline::Link`] に分ける。リンク先は、`doc` の中にある ID だけにする。
pub fn link(doc: &mut Document) {
    dedupe_ids(doc);
    let ctx = LinkCtx::new(doc);
    let apply = |v: &mut Vec<Inline>| {
        let old = core::mem::take(v);
        for inline in old {
            match inline {
                Inline::Text {
                    text,
                    bold,
                    italic,
                    mono,
                } => {
                    v.extend(ctx.split(&text, bold, italic, mono));
                }
                other => v.push(other),
            }
        }
    };
    let blocks = doc
        .abstract_blocks
        .iter_mut()
        .chain(doc.sections.iter_mut().flat_map(|s| s.blocks.iter_mut()));
    for block in blocks {
        if let Block::Paragraph(v) = block {
            apply(v);
        }
    }
    for f in &mut doc.figures {
        apply(&mut f.caption);
    }
    for t in &mut doc.tables {
        apply(&mut t.caption);
        for row in &mut t.rows {
            for cell in &mut row.cells {
                apply(&mut cell.content);
            }
        }
    }
}

/// ID を持つ要素。
enum Holder {
    Math(usize),
    Figure(usize),
    Table(usize),
    Reference(usize),
}

fn dedupe_ids(doc: &mut Document) {
    let mut used: BTreeSet<Id> = doc
        .sections
        .iter()
        .filter_map(|s| s.heading.as_ref().map(|h| h.id.clone()))
        .collect();
    let mut holders = Vec::new();
    let blocks = doc
        .abstract_blocks
        .iter()
        .chain(doc.sections.iter().flat_map(|s| s.blocks.iter()));
    for block in blocks {
        match block {
            Block::DisplayMath(i) => holders.push(Holder::Math(*i)),
            Block::Figure(i) => holders.push(Holder::Figure(*i)),
            Block::Table(i) => holders.push(Holder::Table(*i)),
            Block::References(items) => holders.extend(items.iter().map(|&i| Holder::Reference(i))),
            // 脚注の ID は notes::link が重ならないように付ける。
            Block::Paragraph(_) | Block::Footnotes(_) => {}
        }
    }
    for h in holders {
        let slot: Option<&mut Id> = match h {
            Holder::Math(i) => doc.math.get_mut(i).and_then(|m| m.id.as_mut()),
            Holder::Figure(i) => doc.figures.get_mut(i).and_then(|f| f.id.as_mut()),
            Holder::Table(i) => doc.tables.get_mut(i).and_then(|t| t.id.as_mut()),
            Holder::Reference(i) => doc.references.get_mut(i).map(|r| &mut r.id),
        };
        if let Some(id) = slot {
            let fresh = unique(&used, id);
            used.insert(fresh.clone());
            *id = fresh;
        }
    }
}

/// 文字列の中のリンクにする区間（始まり、終わり、リンク先）。
type LinkSpan = (usize, usize, Id);

/// リンクを作るのに使う、文書の中の ID と参考文献の情報。
struct LinkCtx {
    /// 文書の中の ID（重なりをなくしたあと）。
    targets: BTreeSet<Vec<u8>>,
    /// 参考文献の項目の数。
    references: usize,
    /// 英字のラベル（括弧の中）から ID。
    labels: BTreeMap<Vec<u8>, Id>,
    /// 項目の最初の著者の姓と年と ID。
    author_years: Vec<(Vec<u8>, Vec<u8>, Id)>,
}

impl LinkCtx {
    fn new(doc: &Document) -> LinkCtx {
        let mut targets = BTreeSet::new();
        for s in &doc.sections {
            if let Some(h) = &s.heading {
                targets.insert(h.id.as_bytes().to_vec());
            }
        }
        let ids = doc
            .math
            .iter()
            .filter_map(|m| m.id.as_ref())
            .chain(doc.figures.iter().filter_map(|f| f.id.as_ref()))
            .chain(doc.tables.iter().filter_map(|t| t.id.as_ref()))
            .chain(doc.references.iter().map(|r| &r.id));
        for id in ids {
            targets.insert(id.as_bytes().to_vec());
        }
        let mut labels = BTreeMap::new();
        let mut author_years = Vec::new();
        for r in &doc.references {
            if let Some(inner) = r
                .label
                .strip_prefix(b"[")
                .and_then(|l| l.strip_suffix(b"]"))
                && !inner.iter().all(u8::is_ascii_digit)
            {
                labels.entry(inner.to_vec()).or_insert_with(|| r.id.clone());
            }
            let body = inline_text(&r.body);
            if let (Some(name), Some(year)) = (first_surname(&body), first_year(&body)) {
                author_years.push((name, year, r.id.clone()));
            }
        }
        LinkCtx {
            targets,
            references: doc.references.len(),
            labels,
            author_years,
        }
    }

    fn has(&self, id: &Id) -> bool {
        self.targets.contains(id.as_bytes())
    }

    /// 文字列を、文字列とリンクの列に分ける。
    fn split(&self, s: &[u8], bold: bool, italic: bool, mono: bool) -> Vec<Inline> {
        let mut links: Vec<LinkSpan> = Vec::new();
        let mut i = 0usize;
        while i < s.len() {
            // 語の境界は、直前が ASCII の英数字でないことで決める。`“Figure 3”` や `（Figure 3）`、
            // 日本語の文に続く参照もリンクにするため、ASCII の外の文字は語の続きとみなさない。
            let boundary = i == 0 || s.get(i - 1).is_some_and(|b| !b.is_ascii_alphanumeric());
            if boundary && let Some((end, id)) = self.cross_ref(s, i) {
                links.push((i, end, id));
                i = end;
                continue;
            }
            if s.get(i) == Some(&b'[')
                && let Some((end, found)) = self.bracket_cite(s, i)
            {
                links.extend(found);
                i = end;
                continue;
            }
            if boundary
                && !self.author_years.is_empty()
                && s.get(i)
                    .is_some_and(|&b| b.is_ascii_uppercase() || b >= 0x80)
                && let Some((end, id)) = self.author_year(s, i)
            {
                links.push((i, end, id));
                let surname = s
                    .get(i..i + name_len(s.get(i..).unwrap_or(&[])))
                    .unwrap_or(&[]);
                i = end;
                // `(Shannon, 1948, 1951)` のように `, ` で続く年も、同じ姓の項目へのリンクにする。
                while let Some((a, b, id)) = self.following_year(s, i, surname) {
                    links.push((a, b, id));
                    i = b;
                }
                continue;
            }
            i += 1;
        }
        let mut out = Vec::with_capacity(links.len() * 2 + 1);
        let mut last = 0usize;
        for (a, b, target) in links {
            if a > last {
                out.push(Inline::Text {
                    text: s.get(last..a).unwrap_or(&[]).to_vec(),
                    bold,
                    italic,
                    mono,
                });
            }
            out.push(Inline::Link {
                text: s.get(a..b).unwrap_or(&[]).to_vec(),
                target,
            });
            last = b;
        }
        if last < s.len() || out.is_empty() {
            out.push(Inline::Text {
                text: s.get(last..).unwrap_or(&[]).to_vec(),
                bold,
                italic,
                mono,
            });
        }
        out
    }

    /// `Figure 3`、`Fig. 3`、`Table 2`、`Eq. (3)`、`Equation 3`、`Section 4.2`、`Sec. 4.2`（設計書 7 章「図、表、数式、節への参照」）。
    fn cross_ref(&self, s: &[u8], i: usize) -> Option<(usize, Id)> {
        const WORDS: [(&[u8], IdKind); 7] = [
            (b"Figure", IdKind::Figure),
            (b"Fig.", IdKind::Figure),
            (b"Table", IdKind::Table),
            (b"Equation", IdKind::Equation),
            (b"Eq.", IdKind::Equation),
            (b"Section", IdKind::Section),
            (b"Sec.", IdKind::Section),
        ];
        let rest = s.get(i..)?;
        let (word, kind) = WORDS.iter().find(|(w, _)| rest.starts_with(w)).copied()?;
        let mut k = i + word.len();
        let spaces = s.get(k..)?.iter().take_while(|&&b| b == b' ').count();
        // `Figures` を除き、`Fig.3` は許す。
        if spaces == 0 && !word.ends_with(b".") {
            return None;
        }
        k += spaces;
        let paren = kind == IdKind::Equation && s.get(k) == Some(&b'(');
        if paren {
            k += 1;
        }
        let n = number_len(s.get(k..)?);
        let number = s.get(k..k + n)?;
        if n == 0 || !reference_number_ok(number) {
            return None;
        }
        // 番号のあとの ASCII の英数字は number_len が読み切っているので、番号の後ろは調べない。
        let mut end = k + n;
        if paren {
            if s.get(end) != Some(&b')') {
                return None;
            }
            end += 1;
        }
        let id = crate::number_id(kind, number)?;
        self.has(&id).then_some((end, id))
    }

    /// `[3]`、`[3, 7]`、`[3–5]`、`[Kim18]`（設計書 7 章「本文の引用」）。
    fn bracket_cite(&self, s: &[u8], i: usize) -> Option<(usize, Vec<LinkSpan>)> {
        let close = i + s.get(i..)?.iter().take(66).position(|&b| b == b']')?;
        let inner = s.get(i + 1..close)?;
        if inner.is_empty() || inner.contains(&b'[') {
            return None;
        }
        // 区切り（`,`、`;`）で分けた、前後の空白を除いた区間。
        let mut tokens: Vec<(usize, usize)> = Vec::new();
        let mut a = i + 1;
        for p in i + 1..=close {
            if p == close || matches!(s.get(p), Some(b',' | b';')) {
                let mut lo = a;
                let mut hi = p;
                while lo < hi && s.get(lo) == Some(&b' ') {
                    lo += 1;
                }
                while hi > lo && s.get(hi - 1) == Some(&b' ') {
                    hi -= 1;
                }
                if lo == hi {
                    return None;
                }
                tokens.push((lo, hi));
                a = p + 1;
            }
        }
        // 数字の引用として読めなければ、`[3DGS]` のような数字で始まる英字のラベルとして読む。
        self.numeric_cite(s, &tokens)
            .or_else(|| self.label_cite(s, &tokens))
            .map(|links| (close + 1, links))
    }

    /// 括弧の中の区間がすべて数字か数字の範囲で、どの数字も文書の `bib-` の ID を指すときのリンク。
    fn numeric_cite(&self, s: &[u8], tokens: &[(usize, usize)]) -> Option<Vec<LinkSpan>> {
        let mut links = Vec::new();
        for &(lo, hi) in tokens {
            let t = s.get(lo..hi)?;
            let d1 = t.iter().take_while(|b| b.is_ascii_digit()).count();
            let n = parse_u64(t.get(..d1)?)?;
            let rest = t.get(d1..)?;
            let first = self.bib_number(n)?;
            if rest.is_empty() {
                links.push((lo, hi, first));
                continue;
            }
            let dash = [b"-".as_slice(), "–".as_bytes(), "—".as_bytes()]
                .into_iter()
                .find(|d| rest.starts_with(d))?;
            let m_text = rest.get(dash.len()..)?;
            if m_text.is_empty() || !m_text.iter().all(u8::is_ascii_digit) {
                return None;
            }
            let m = parse_u64(m_text)?;
            // 先に右端を確かめ、項目の数を超える範囲を展開しない。
            let last = self.bib_number(m)?;
            if m < n {
                return None;
            }
            // 範囲は展開してすべての数字を確かめ、見えている両端だけをリンクにする。
            for v in n..=m {
                self.bib_number(v)?;
            }
            links.push((lo, lo + d1, first));
            links.push((hi - m_text.len(), hi, last));
        }
        Some(links)
    }

    /// 括弧の中の区間がすべて参考文献の英字のラベルのときのリンク。
    fn label_cite(&self, s: &[u8], tokens: &[(usize, usize)]) -> Option<Vec<LinkSpan>> {
        let mut links = Vec::new();
        for &(lo, hi) in tokens {
            let t = s.get(lo..hi)?;
            links.push((lo, hi, self.labels.get(t)?.clone()));
        }
        Some(links)
    }

    /// 数字の引用の番号 `n` の ID。項目の数を超えるか、文書にない ID なら `None`。
    fn bib_number(&self, n: u64) -> Option<Id> {
        if n == 0 || n > self.references as u64 {
            return None;
        }
        let id = Id::new(IdKind::Bib, n.to_string().as_bytes())?;
        self.has(&id).then_some(id)
    }

    /// `Kim et al. 2018`、`Kim and Thuerey, 2018`、`Kim et al. (2018)`（設計書 7 章「本文の引用」）。
    fn author_year(&self, s: &[u8], i: usize) -> Option<(usize, Id)> {
        let w = name_len(s.get(i..)?);
        if w < 2 {
            return None;
        }
        let surname = s.get(i..i + w)?;
        let mut k = i + w;
        let rest = s.get(k..)?;
        if rest.starts_with(b" et al.") {
            k += 7;
        } else if rest.starts_with(b" et al") {
            k += 6;
        } else if rest.starts_with(b" and ") || rest.starts_with(b" & ") {
            let skip = if rest.starts_with(b" and ") { 5 } else { 3 };
            let w2 = name_len(s.get(k + skip..)?);
            if w2 < 2 {
                return None;
            }
            k += skip + w2;
        }
        // 姓と年の間には `,`、空白、`(` のどれかを置く。`Kim2018` のような識別子や URL の一部をリンクにしないため。
        let mut separated = false;
        if s.get(k) == Some(&b',') {
            k += 1;
            separated = true;
        }
        let spaces = s.get(k..)?.iter().take_while(|&&b| b == b' ').count();
        k += spaces;
        let paren = s.get(k) == Some(&b'(');
        if paren {
            k += 1;
        }
        if !(separated || spaces > 0 || paren) {
            return None;
        }
        let y = year_len(s.get(k..)?);
        if y == 0 {
            return None;
        }
        let year = s.get(k..k + y)?;
        k += y;
        if paren {
            if s.get(k) != Some(&b')') {
                return None;
            }
            k += 1;
        }
        let mut hits = self
            .author_years
            .iter()
            .filter(|(n, yr, _)| n.as_slice() == surname && yr.as_slice() == year);
        let (_, _, id) = hits.next()?;
        if hits.next().is_some() {
            return None;
        }
        Some((k, id.clone()))
    }

    /// 著者と年の引用の直後（`end`）に `,` と空白で続く年が、姓 `surname` とその年でちょうど 1 つの項目に当たれば、
    /// 年の範囲とその項目の ID を返す（設計書 7 章「本文の引用」）。
    fn following_year(&self, s: &[u8], end: usize, surname: &[u8]) -> Option<(usize, usize, Id)> {
        if s.get(end) != Some(&b',') {
            return None;
        }
        let spaces = s.get(end + 1..)?.iter().take_while(|&&b| b == b' ').count();
        if spaces == 0 {
            return None;
        }
        let start = end + 1 + spaces;
        let y = year_len(s.get(start..)?);
        if y == 0 {
            return None;
        }
        let year = s.get(start..start + y)?;
        let mut hits = self
            .author_years
            .iter()
            .filter(|(n, yr, _)| n.as_slice() == surname && yr.as_slice() == year);
        let (_, _, id) = hits.next()?;
        if hits.next().is_some() {
            return None;
        }
        Some((start, start + y, id.clone()))
    }
}

/// 参照の番号として許す形：数字を含むか、ローマ数字か、英大文字 1 字（`Section A`）。
fn reference_number_ok(number: &[u8]) -> bool {
    number.iter().any(u8::is_ascii_digit)
        || is_roman(number)
        || (number.len() == 1 && number.first().is_some_and(u8::is_ascii_uppercase))
}

/// 先頭の姓のバイト数（大文字で始まり、文字、`-`、`'` が続く）。`“` のような記号では止まる。
/// 1 文字ずつ読むのは、`from_utf8` で残り全体を検査すると、語の始まりごとに呼ぶ
/// [`LinkCtx::split`] で行の長さの 2 乗の時間がかかるため。
fn name_len(s: &[u8]) -> usize {
    match next_char(s) {
        Some((c, _)) if c.is_uppercase() => {}
        _ => return 0,
    }
    let mut i = 0;
    while let Some((c, n)) = s.get(i..).and_then(next_char) {
        if i > 0 && !(c.is_alphabetic() || c == '-' || c == '\'') {
            break;
        }
        i += n;
    }
    i
}

/// 先頭の 1 文字とそのバイト数。UTF-8 として読めなければ `None`。
fn next_char(s: &[u8]) -> Option<(char, usize)> {
    let n = match *s.first()? {
        b if b < 0x80 => 1,
        b if b >= 0xF0 => 4,
        b if b >= 0xE0 => 3,
        b if b >= 0xC0 => 2,
        _ => return None,
    };
    let c = core::str::from_utf8(s.get(..n)?).ok()?.chars().next()?;
    Some((c, n))
}

/// 先頭の年の形（`19` か `20` で始まる 4 桁の数字と、続く英小文字 1 字）の長さ。合わなければ 0。
fn year_len(s: &[u8]) -> usize {
    let four = s.get(..4).unwrap_or(&[]);
    if four.len() != 4
        || !four.iter().all(u8::is_ascii_digit)
        || !(four.starts_with(b"19") || four.starts_with(b"20"))
        || s.get(4).is_some_and(u8::is_ascii_digit)
    {
        return 0;
    }
    match (s.get(4), s.get(5)) {
        (Some(b), next)
            if b.is_ascii_lowercase() && !next.is_some_and(|c| c.is_ascii_alphanumeric()) =>
        {
            5
        }
        (Some(b), _) if b.is_ascii_alphabetic() => 0,
        _ => 4,
    }
}

/// 項目の本文で最初に現れる年の形の文字列。
fn first_year(body: &[u8]) -> Option<Vec<u8>> {
    find_year(body).map(|(_, y)| y)
}

/// 項目の本文で最初に現れる年の形の文字列と、その位置。
fn find_year(body: &[u8]) -> Option<(usize, Vec<u8>)> {
    let mut i = 0;
    while i < body.len() {
        let prev_ok = i == 0 || body.get(i - 1).is_some_and(|b| !b.is_ascii_alphanumeric());
        if prev_ok {
            let n = year_len(body.get(i..)?);
            if n > 0 {
                return body.get(i..i + n).map(|y| (i, y.to_vec()));
            }
        }
        i += 1;
    }
    None
}

/// 項目の最初の著者の姓（設計書 7 章「本文の引用」）。
/// `Kim, B.` のように語と `,` で始まればその語、そうでなければ最初の `,` か ` and ` か文の終わりの `. ` までの
/// 語の並びの最後の語。文の終わりでも切るのは、`Claude E Shannon. 1948. …` のような著者が 1 人の ACL の書式で、
/// 最初の `,` が誌名の後ろにあるため。
fn first_surname(body: &[u8]) -> Option<Vec<u8>> {
    let body = body.trim_ascii_start();
    let w = name_len(body);
    if w >= 2 && body.get(w) == Some(&b',') {
        return body.get(..w).map(<[u8]>::to_vec);
    }
    let comma = body.iter().position(|&b| b == b',').unwrap_or(body.len());
    let and = body
        .windows(5)
        .position(|x| x == b" and ")
        .unwrap_or(body.len());
    // 著者の区切りには `&` も使う（author_year_label と同じ）。
    let amp = body
        .windows(3)
        .position(|x| x == b" & ")
        .unwrap_or(body.len());
    let end = sentence_end(body).unwrap_or(body.len());
    let chunk = body.get(..comma.min(and).min(amp).min(end))?.trim_ascii();
    let last = chunk.rsplit(|&b| b == b' ').next()?;
    let w = name_len(last);
    (w >= 2 && w == last.len()).then(|| last.to_vec())
}

/// Inline の列の文字列をつなぐ（数式は除く）。
fn inline_text(v: &[Inline]) -> Vec<u8> {
    let mut out = Vec::new();
    for i in v {
        match i {
            Inline::Text { text, .. } | Inline::Link { text, .. } => out.extend_from_slice(text),
            Inline::Math(_) | Inline::FootnoteRef { .. } => {}
        }
    }
    out
}

#[cfg(test)]
mod tests;
