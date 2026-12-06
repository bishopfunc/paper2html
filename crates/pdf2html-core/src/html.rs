//! HTML のエスケープと、許可リストのタグと属性だけを使う書き出し（設計書 5 章「HTML のエスケープと許可するタグ」）。
//!
//! ADR-0006 の証明の候補 1、2 の対象で、Aeneas が扱える書き方（設計書 4 章「コアの書き方」）で書く。
//! タグ（[`Tag`]）、クラス（[`Class`]）、テスト用の ID（[`TestId`]）、属性（[`Attr`]）を列挙型にし、
//! 許可リストの外のものを型の上で書けないようにする。
//! [`HtmlWriter`] は開いたタグを積み、閉じるときは積んだ順に閉じるので、タグは必ず釣り合う。
//!
//! 出力の HTML の形（viewer と E2E が頼る約束）：
//!
//! | 中身 | HTML |
//! |---|---|
//! | 概要 | `<section class="abstract">` ブロック `</section>` |
//! | 節 | `<section id="sec-…">` 見出し ブロック `</section>`（見出しのない最初の節は `id` なし） |
//! | 見出し | `<h2>`〜`<h4>`（`data-testid="viewer-heading"`）。番号は `<span class="heading-number">` |
//! | 段落 | `<p data-testid="viewer-paragraph">` |
//! | インライン数式 | `<span class="math-inline" data-math="番号" data-testid="viewer-math"></span>` |
//! | 別行数式 | `<div class="equation" id="eq-…">` `<div class="math-display" data-math="番号" data-testid="viewer-math"></div>` `<span class="equation-number">(3)</span>` `</div>` |
//! | 図と画像にする表 | `<figure id="fig-…">` `<div class="figure-frame" data-figure="番号" data-ratio="幅/高さ" data-testid="viewer-figure"></div>` `<figcaption>` `</figure>` |
//! | HTML の表 | `<figure id="tab-…">` `<figcaption>`（PDF でキャプションが表の下なら `</table>` の後ろ） `<table class="table-compact frame-thin" data-testid="viewer-table">` `<thead>` `<tbody>` `<tr class="rule-above rule-above-heavy">` `<td rowspan="…" class="align-center rule-left rule-right rule-below">` `</figure>`（クラスは当てはまるものだけ） |
//! | 参考文献 | `<ol class="references">` `<li id="bib-…" data-testid="viewer-reference">` `<span class="reference-label">`（ラベルをコアが作った項目は `<li id="bib-…" class="reference-hanging" …>`） |
//! | 題名の脚注 | 先頭（概要より前）の `<div class="title-notes">` 脚注 `</div>` |
//! | 本文の脚注 | `<div class="footnotes">` 脚注 `</div>` |
//! | 脚注 | `<p class="footnote" id="fn-…" data-testid="viewer-footnote">` `<sup class="footnote-mark">記号</sup>` 本文 `</p>` |
//! | 右肩の記号 | `<sup class="footnote-ref">`（指す脚注があれば中に `<a href="#fn-…">`） |
//! | 太字、斜体、等幅、リンク | `<b>`、`<i>`、`<span class="mono">`、`<a href="#…">` |
//! | 著者の欄 | 先頭（題名の脚注より前）の `<div class="authors">` `<div class="author-row">` `<div class="author">` `<span class="author-line">` 行 `</span>` `</div>` `</div>` `</div>`。行の中は `<b>`、`<i>`、`<span class="mono">`、`<sup>` |

use crate::authors::{AuthorRow, AuthorSpan};
use crate::types::{Block, CellAlign, Document, FigureKind, Footnote, Id, Inline, TableItem};

/// 使ってよいタグ（設計書 5 章の許可リスト）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tag {
    /// `section`
    Section,
    /// `h1`
    H1,
    /// `h2`
    H2,
    /// `h3`
    H3,
    /// `h4`
    H4,
    /// `p`
    P,
    /// `span`
    Span,
    /// `div`
    Div,
    /// `a`
    A,
    /// `b`
    B,
    /// `i`
    I,
    /// `sup`
    Sup,
    /// `sub`
    Sub,
    /// `figure`
    Figure,
    /// `figcaption`
    Figcaption,
    /// `table`
    Table,
    /// `thead`
    Thead,
    /// `tbody`
    Tbody,
    /// `tr`
    Tr,
    /// `th`
    Th,
    /// `td`
    Td,
    /// `ol`
    Ol,
    /// `li`
    Li,
}

impl Tag {
    /// タグの名前。
    pub fn name(self) -> &'static [u8] {
        match self {
            Tag::Section => b"section",
            Tag::H1 => b"h1",
            Tag::H2 => b"h2",
            Tag::H3 => b"h3",
            Tag::H4 => b"h4",
            Tag::P => b"p",
            Tag::Span => b"span",
            Tag::Div => b"div",
            Tag::A => b"a",
            Tag::B => b"b",
            Tag::I => b"i",
            Tag::Sup => b"sup",
            Tag::Sub => b"sub",
            Tag::Figure => b"figure",
            Tag::Figcaption => b"figcaption",
            Tag::Table => b"table",
            Tag::Thead => b"thead",
            Tag::Tbody => b"tbody",
            Tag::Tr => b"tr",
            Tag::Th => b"th",
            Tag::Td => b"td",
            Tag::Ol => b"ol",
            Tag::Li => b"li",
        }
    }
}

/// コアが決めた固定のクラス名（`[a-z-]` だけ）。viewer の許可リスト（`extension/src/shared/html-allowlist.ts`）と同じ一覧にする。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Class {
    /// 概要の節。
    Abstract,
    /// 見出しの番号。
    HeadingNumber,
    /// インライン数式。
    MathInline,
    /// 別行数式の要素。
    MathDisplay,
    /// 別行数式と式の番号を囲む要素。
    Equation,
    /// 式の番号。
    EquationNumber,
    /// 図の枠（描くまで縦横の比を決めておく要素）。
    FigureFrame,
    /// 参考文献の一覧。
    References,
    /// 参考文献のラベル。
    ReferenceLabel,
    /// 題名の脚注を囲む要素。
    TitleNotes,
    /// 本文の脚注の囲み。
    Footnotes,
    /// 脚注。
    Footnote,
    /// 脚注の先頭の記号。
    FootnoteMark,
    /// 本文の右肩の記号。
    FootnoteRef,
    /// 著者の欄の格子（題名の見出しの著者の欄に viewer と reader が移す）。
    Authors,
    /// 著者の欄の段。
    AuthorRow,
    /// 著者の欄のセル。
    Author,
    /// 著者の欄のセルの 1 行。
    AuthorLine,
    /// 等幅の字形の続き。
    Mono,
    /// ラベルが PDF に刷られていない参考文献の項目（ぶら下げインデントで組み、作ったラベルは左の余白に置く）。
    ReferenceHanging,
    /// 前の行との間に罫線を引く表の行。
    RuleAbove,
    /// 中央にそろえる表のセル。
    AlignCenter,
    /// 行の間隔を詰めて表示する表。
    TableCompact,
    /// 上下の罫線を細く引く表。
    FrameThin,
    /// 前の行との間に太い罫線を引く表の行。
    RuleAboveHeavy,
    /// 左に縦の罫線を引く表のセル。
    RuleLeft,
    /// 右に縦の罫線を引く表のセル。
    RuleRight,
    /// 下に罫線（`\cmidrule` のような一部の列だけの罫線）を、両端を少し短くして引く表のセル。
    RuleBelow,
    /// 下に、隣のセルの下にも続く罫線を引く表のセル。
    RuleBelowJoined,
    /// 右にそろえる表のセル。
    AlignRight,
}

impl Class {
    /// クラス名。
    pub fn name(self) -> &'static [u8] {
        match self {
            Class::Abstract => b"abstract",
            Class::HeadingNumber => b"heading-number",
            Class::MathInline => b"math-inline",
            Class::MathDisplay => b"math-display",
            Class::Equation => b"equation",
            Class::EquationNumber => b"equation-number",
            Class::FigureFrame => b"figure-frame",
            Class::References => b"references",
            Class::ReferenceLabel => b"reference-label",
            Class::TitleNotes => b"title-notes",
            Class::Footnotes => b"footnotes",
            Class::Footnote => b"footnote",
            Class::FootnoteMark => b"footnote-mark",
            Class::FootnoteRef => b"footnote-ref",
            Class::Authors => b"authors",
            Class::AuthorRow => b"author-row",
            Class::Author => b"author",
            Class::AuthorLine => b"author-line",
            Class::Mono => b"mono",
            Class::ReferenceHanging => b"reference-hanging",
            Class::RuleAbove => b"rule-above",
            Class::AlignCenter => b"align-center",
            Class::TableCompact => b"table-compact",
            Class::FrameThin => b"frame-thin",
            Class::RuleAboveHeavy => b"rule-above-heavy",
            Class::RuleLeft => b"rule-left",
            Class::RuleRight => b"rule-right",
            Class::RuleBelow => b"rule-below",
            Class::RuleBelowJoined => b"rule-below-joined",
            Class::AlignRight => b"align-right",
        }
    }
}

/// テスト用の ID（`viewer-` で始まり `[a-z-]` だけ。docs/dev/e2e.md「要素の探し方」）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TestId {
    /// 段落。
    Paragraph,
    /// 見出し。
    Heading,
    /// 数式。
    Math,
    /// 図と画像にする表。
    Figure,
    /// HTML の表。
    Table,
    /// 参考文献の項目。
    Reference,
    /// 脚注。
    Footnote,
}

impl TestId {
    /// 値。
    pub fn name(self) -> &'static [u8] {
        match self {
            TestId::Paragraph => b"viewer-paragraph",
            TestId::Heading => b"viewer-heading",
            TestId::Math => b"viewer-math",
            TestId::Figure => b"viewer-figure",
            TestId::Table => b"viewer-table",
            TestId::Reference => b"viewer-reference",
            TestId::Footnote => b"viewer-footnote",
        }
    }
}

/// 使ってよい属性と、その値（設計書 5 章の許可リスト）。値の形は型で決まる。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Attr<'a> {
    /// `id`（コアが作った ID だけ）。
    Id(&'a Id),
    /// `class`（固定のクラス名だけ）。
    Class(Class),
    /// `colspan`（呼び出し側が 1 以上、列の数以下にする）。
    Colspan(u32),
    /// `rowspan`（呼び出し側が 1 以上、そのセルの行から表の最後の行までの行の数以下にする）。
    Rowspan(u32),
    /// `data-math`（数式の番号）。
    DataMath(u32),
    /// `data-figure`（図の番号）。
    DataFigure(u32),
    /// `data-ratio`（範囲の幅と高さ、1/64 pt）。
    DataRatio(u32, u32),
    /// `data-testid`（固定の値だけ）。
    TestId(TestId),
    /// `href`（文書の中の `#ID` だけ）。
    Href(&'a Id),
}

/// `s[at]` が `lo..=hi` の続きのバイトなら、その下位 6 ビット。
fn cont_bits(s: &[u8], at: usize, lo: u32, hi: u32) -> Option<u32> {
    match s.get(at) {
        Some(b) if u32::from(*b) >= lo && u32::from(*b) <= hi => Some(u32::from(*b) & 0x3F),
        _ => None,
    }
}

/// UTF-8 の 1 文字を読む。正しくないバイト列なら U+FFFD と 1 バイトを返す。
/// 戻り値は（コードポイント、バイト数）。`i` が範囲外なら (0xFFFD, 1)。
fn decode_char(s: &[u8], i: usize) -> (u32, usize) {
    let b0 = match s.get(i) {
        Some(b) => u32::from(*b),
        None => return (0xFFFD, 1),
    };
    if b0 < 0x80 {
        (b0, 1)
    } else if (0xC2..=0xDF).contains(&b0) {
        match cont_bits(s, i + 1, 0x80, 0xBF) {
            Some(c1) => (((b0 & 0x1F) << 6) | c1, 2),
            None => (0xFFFD, 1),
        }
    } else if (0xE0..=0xEF).contains(&b0) {
        let (lo, hi) = match b0 {
            0xE0 => (0xA0, 0xBF),
            0xED => (0x80, 0x9F),
            _ => (0x80, 0xBF),
        };
        match (cont_bits(s, i + 1, lo, hi), cont_bits(s, i + 2, 0x80, 0xBF)) {
            (Some(c1), Some(c2)) => (((b0 & 0x0F) << 12) | (c1 << 6) | c2, 3),
            _ => (0xFFFD, 1),
        }
    } else if (0xF0..=0xF4).contains(&b0) {
        let (lo, hi) = match b0 {
            0xF0 => (0x90, 0xBF),
            0xF4 => (0x80, 0x8F),
            _ => (0x80, 0xBF),
        };
        match (
            cont_bits(s, i + 1, lo, hi),
            cont_bits(s, i + 2, 0x80, 0xBF),
            cont_bits(s, i + 3, 0x80, 0xBF),
        ) {
            (Some(c1), Some(c2), Some(c3)) => {
                (((b0 & 0x07) << 18) | (c1 << 12) | (c2 << 6) | c3, 4)
            }
            _ => (0xFFFD, 1),
        }
    } else {
        (0xFFFD, 1)
    }
}

/// PDF から来た文字列から取り除く文字か（設計書 5 章）。
/// NUL と C0 の制御文字（タブと改行を除く）と、文字の向きを変える制御文字。
pub fn is_stripped(cp: u32) -> bool {
    (cp < 0x20 && cp != 0x09 && cp != 0x0A)
        || (0x202A..=0x202E).contains(&cp)
        || (0x2066..=0x2069).contains(&cp)
        || cp == 0x200E
        || cp == 0x200F
        || cp == 0x061C
}

fn push_char(out: &mut Vec<u8>, cp: u32) {
    match char::from_u32(cp) {
        Some(c) => {
            let mut buf = [0u8; 4];
            out.extend_from_slice(c.encode_utf8(&mut buf).as_bytes());
        }
        None => out.extend_from_slice("\u{FFFD}".as_bytes()),
    }
}

/// 取り除く文字を除き、正しくないバイト列を U+FFFD にした文字列を `out` に足す。`escape` なら HTML の特別な文字もエスケープする。
fn clean_into(out: &mut Vec<u8>, s: &[u8], escape: bool) {
    let mut i = 0;
    while i < s.len() {
        let (cp, len) = decode_char(s, i);
        if !is_stripped(cp) {
            if escape && cp == u32::from(b'&') {
                out.extend_from_slice(b"&amp;");
            } else if escape && cp == u32::from(b'<') {
                out.extend_from_slice(b"&lt;");
            } else if escape && cp == u32::from(b'>') {
                out.extend_from_slice(b"&gt;");
            } else if escape && cp == u32::from(b'"') {
                out.extend_from_slice(b"&quot;");
            } else if escape && cp == u32::from(b'\'') {
                out.extend_from_slice(b"&#39;");
            } else {
                push_char(out, cp);
            }
        }
        i += len;
    }
}

/// PDF から来た文字列を、HTML のテキストか属性の値として書けるようにエスケープして `out` に足す（設計書 5 章）。
pub fn escape_into(out: &mut Vec<u8>, s: &[u8]) {
    clean_into(out, s, true);
}

/// PDF から来た生の文字列（`title`、`authors`、`toc`、`alt`）から、取り除く文字を除く（エスケープはしない。
/// viewer が `textContent` で入れる）。
pub fn sanitize(s: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(s.len());
    clean_into(&mut out, s, false);
    out
}

fn push_u32(out: &mut Vec<u8>, v: u32) {
    out.extend_from_slice(v.to_string().as_bytes());
}

/// 許可リストのタグと属性だけで HTML を書くもの。開いたタグを積み、[`HtmlWriter::close`] は最後に開いたタグを閉じる。
#[derive(Debug, Default)]
pub struct HtmlWriter {
    out: Vec<u8>,
    stack: Vec<Tag>,
}

impl HtmlWriter {
    /// 空の書き出しを作る。
    pub fn new() -> HtmlWriter {
        HtmlWriter::default()
    }

    /// タグを開く。属性の値は `"` で囲む。
    /// [`Attr::Class`] が 2 つ以上あれば、最初の位置に 1 つの `class` 属性として、空白 1 つで区切って書く。
    pub fn open(&mut self, tag: Tag, attrs: &[Attr<'_>]) {
        self.out.push(b'<');
        self.out.extend_from_slice(tag.name());
        let mut class_written = false;
        for a in attrs {
            if matches!(a, Attr::Class(_)) && class_written {
                continue;
            }
            self.out.push(b' ');
            match a {
                Attr::Id(id) => {
                    self.out.extend_from_slice(b"id=\"");
                    escape_into(&mut self.out, id.as_bytes());
                }
                Attr::Class(_) => {
                    class_written = true;
                    self.out.extend_from_slice(b"class=\"");
                    let mut first = true;
                    for b in attrs {
                        if let Attr::Class(c) = b {
                            if !first {
                                self.out.push(b' ');
                            }
                            self.out.extend_from_slice(c.name());
                            first = false;
                        }
                    }
                }
                Attr::Colspan(n) => {
                    self.out.extend_from_slice(b"colspan=\"");
                    push_u32(&mut self.out, *n);
                }
                Attr::Rowspan(n) => {
                    self.out.extend_from_slice(b"rowspan=\"");
                    push_u32(&mut self.out, *n);
                }
                Attr::DataMath(n) => {
                    self.out.extend_from_slice(b"data-math=\"");
                    push_u32(&mut self.out, *n);
                }
                Attr::DataFigure(n) => {
                    self.out.extend_from_slice(b"data-figure=\"");
                    push_u32(&mut self.out, *n);
                }
                Attr::DataRatio(w, h) => {
                    self.out.extend_from_slice(b"data-ratio=\"");
                    push_u32(&mut self.out, *w);
                    self.out.push(b'/');
                    push_u32(&mut self.out, *h);
                }
                Attr::TestId(t) => {
                    self.out.extend_from_slice(b"data-testid=\"");
                    self.out.extend_from_slice(t.name());
                }
                Attr::Href(id) => {
                    self.out.extend_from_slice(b"href=\"#");
                    escape_into(&mut self.out, id.as_bytes());
                }
            }
            self.out.push(b'"');
        }
        self.out.push(b'>');
        self.stack.push(tag);
    }

    /// 最後に開いたタグを閉じる。開いたタグがなければ何もしない。
    pub fn close(&mut self) {
        if let Some(tag) = self.stack.pop() {
            self.out.extend_from_slice(b"</");
            self.out.extend_from_slice(tag.name());
            self.out.push(b'>');
        }
    }

    /// PDF から来た文字列をエスケープして書く。
    pub fn text(&mut self, s: &[u8]) {
        escape_into(&mut self.out, s);
    }

    /// 開いたままのタグをすべて閉じ、HTML を返す。
    pub fn finish(mut self) -> Vec<u8> {
        while !self.stack.is_empty() {
            self.close();
        }
        self.out
    }
}

fn index_u32(i: usize) -> u32 {
    u32::try_from(i).unwrap_or(u32::MAX)
}

fn write_inlines(w: &mut HtmlWriter, inlines: &[Inline]) {
    for inline in inlines {
        match inline {
            Inline::Text {
                text,
                bold,
                italic,
                mono,
            } => {
                if *bold {
                    w.open(Tag::B, &[]);
                }
                if *italic {
                    w.open(Tag::I, &[]);
                }
                if *mono {
                    w.open(Tag::Span, &[Attr::Class(Class::Mono)]);
                }
                w.text(text);
                if *mono {
                    w.close();
                }
                if *italic {
                    w.close();
                }
                if *bold {
                    w.close();
                }
            }
            Inline::Math(i) => {
                w.open(
                    Tag::Span,
                    &[
                        Attr::Class(Class::MathInline),
                        Attr::DataMath(index_u32(*i)),
                        Attr::TestId(TestId::Math),
                    ],
                );
                w.close();
            }
            Inline::Link { text, target } => {
                w.open(Tag::A, &[Attr::Href(target)]);
                w.text(text);
                w.close();
            }
            Inline::FootnoteRef { label, target, .. } => {
                w.open(Tag::Sup, &[Attr::Class(Class::FootnoteRef)]);
                if let Some(id) = target {
                    w.open(Tag::A, &[Attr::Href(id)]);
                    w.text(label);
                    w.close();
                } else {
                    w.text(label);
                }
                w.close();
            }
        }
    }
}

fn write_footnote(w: &mut HtmlWriter, f: &Footnote) {
    w.open(
        Tag::P,
        &[
            Attr::Class(Class::Footnote),
            Attr::Id(&f.id),
            Attr::TestId(TestId::Footnote),
        ],
    );
    if !f.label.is_empty() {
        w.open(Tag::Sup, &[Attr::Class(Class::FootnoteMark)]);
        w.text(&f.label);
        w.close();
    }
    write_inlines(w, &f.body);
    w.close();
}

fn write_footnotes(w: &mut HtmlWriter, doc: &Document, class: Class, items: &[usize]) {
    w.open(Tag::Div, &[Attr::Class(class)]);
    for &k in items {
        if let Some(f) = doc.footnotes.get(k) {
            write_footnote(w, f);
        }
    }
    w.close();
}

fn write_table(w: &mut HtmlWriter, t: &TableItem) {
    let mut table_attrs: Vec<Attr<'_>> = Vec::with_capacity(3);
    if t.compact {
        table_attrs.push(Attr::Class(Class::TableCompact));
    }
    if t.thin_frame {
        table_attrs.push(Attr::Class(Class::FrameThin));
    }
    table_attrs.push(Attr::TestId(TestId::Table));
    w.open(Tag::Table, &table_attrs);
    // 見出しの行は先頭にまとめる約束（TableItem::rows）だが、本文の行のあとに見出しの行が来ても
    // `<thead>` を 2 つ作らないよう、`<tbody>` を開いたあとの行はすべて本文の行として書く。
    let mut in_head = false;
    let mut in_body = false;
    let total = t.rows.len();
    let head_rows = t.rows.iter().take_while(|r| r.header).count();
    for (r, row) in t.rows.iter().enumerate() {
        let header = row.header && !in_body;
        if header && !in_head {
            w.open(Tag::Thead, &[]);
            in_head = true;
        }
        if !header && !in_body {
            if in_head {
                w.close();
                in_head = false;
            }
            w.open(Tag::Tbody, &[]);
            in_body = true;
        }
        match (row.rule_above, row.heavy_rule_above) {
            (true, true) => w.open(
                Tag::Tr,
                &[
                    Attr::Class(Class::RuleAbove),
                    Attr::Class(Class::RuleAboveHeavy),
                ],
            ),
            (true, false) => w.open(Tag::Tr, &[Attr::Class(Class::RuleAbove)]),
            _ => w.open(Tag::Tr, &[]),
        }
        // 縦の結合は、見出しと本文の境（`<thead>` と `<tbody>`）と表の最後の行を越えない。
        let rows_left = if header { head_rows - r } else { total - r };
        for cell in &row.cells {
            let span = cell.colspan.clamp(1, t.columns.max(1));
            let rows = cell
                .rowspan
                .clamp(1, u32::try_from(rows_left).unwrap_or(1).max(1));
            let tag = if header { Tag::Th } else { Tag::Td };
            let mut attrs: Vec<Attr<'_>> = Vec::with_capacity(6);
            if span > 1 {
                attrs.push(Attr::Colspan(span));
            }
            if rows > 1 {
                attrs.push(Attr::Rowspan(rows));
            }
            match cell.align {
                CellAlign::Left => {}
                CellAlign::Center => attrs.push(Attr::Class(Class::AlignCenter)),
                CellAlign::Right => attrs.push(Attr::Class(Class::AlignRight)),
            }
            if cell.rules.left {
                attrs.push(Attr::Class(Class::RuleLeft));
            }
            if cell.rules.right {
                attrs.push(Attr::Class(Class::RuleRight));
            }
            if cell.rules.below_joined {
                attrs.push(Attr::Class(Class::RuleBelowJoined));
            } else if cell.rules.below {
                attrs.push(Attr::Class(Class::RuleBelow));
            }
            w.open(tag, &attrs);
            write_inlines(w, &cell.content);
            w.close();
        }
        w.close();
    }
    if in_head || in_body {
        w.close();
    }
    w.close();
}

fn write_block(w: &mut HtmlWriter, doc: &Document, block: &Block) {
    match block {
        Block::Paragraph(inlines) => {
            w.open(Tag::P, &[Attr::TestId(TestId::Paragraph)]);
            write_inlines(w, inlines);
            w.close();
        }
        Block::DisplayMath(i) => {
            let Some(item) = doc.math.get(*i) else {
                return;
            };
            match &item.id {
                Some(id) => w.open(Tag::Div, &[Attr::Class(Class::Equation), Attr::Id(id)]),
                None => w.open(Tag::Div, &[Attr::Class(Class::Equation)]),
            }
            w.open(
                Tag::Div,
                &[
                    Attr::Class(Class::MathDisplay),
                    Attr::DataMath(index_u32(*i)),
                    Attr::TestId(TestId::Math),
                ],
            );
            w.close();
            if let Some(number) = &item.span.number {
                w.open(Tag::Span, &[Attr::Class(Class::EquationNumber)]);
                w.text(b"(");
                w.text(number);
                w.text(b")");
                w.close();
            }
            w.close();
        }
        Block::Figure(i) => {
            let Some(f) = doc.figures.get(*i) else {
                return;
            };
            match &f.id {
                Some(id) => w.open(Tag::Figure, &[Attr::Id(id)]),
                None => w.open(Tag::Figure, &[]),
            }
            // 画像にする表のキャプションは、PDF と同じく表の上か下に置く（設計書 9 章「表示の状態」）。
            // 図のキャプションは下に置く。
            let caption_above = f.kind == FigureKind::TableImage
                && !crate::tables::caption_below(&f.region)
                && !f.caption.is_empty();
            if caption_above {
                w.open(Tag::Figcaption, &[]);
                write_inlines(w, &f.caption);
                w.close();
            }
            let (rw, rh) = crate::figures::ratio(&f.region.rect);
            w.open(
                Tag::Div,
                &[
                    Attr::Class(Class::FigureFrame),
                    Attr::DataFigure(index_u32(*i)),
                    Attr::DataRatio(rw, rh),
                    Attr::TestId(TestId::Figure),
                ],
            );
            w.close();
            if !caption_above && !f.caption.is_empty() {
                w.open(Tag::Figcaption, &[]);
                write_inlines(w, &f.caption);
                w.close();
            }
            w.close();
        }
        Block::Table(i) => {
            let Some(t) = doc.tables.get(*i) else {
                return;
            };
            match &t.id {
                Some(id) => w.open(Tag::Figure, &[Attr::Id(id)]),
                None => w.open(Tag::Figure, &[]),
            }
            // キャプションは PDF と同じく表の上か下に置く（設計書 9 章「表示の状態」）。
            if !t.caption_below && !t.caption.is_empty() {
                w.open(Tag::Figcaption, &[]);
                write_inlines(w, &t.caption);
                w.close();
            }
            write_table(w, t);
            if t.caption_below && !t.caption.is_empty() {
                w.open(Tag::Figcaption, &[]);
                write_inlines(w, &t.caption);
                w.close();
            }
            w.close();
        }
        Block::References(items) => {
            w.open(Tag::Ol, &[Attr::Class(Class::References)]);
            for &ri in items {
                let Some(r) = doc.references.get(ri) else {
                    continue;
                };
                if r.label_generated {
                    w.open(
                        Tag::Li,
                        &[
                            Attr::Id(&r.id),
                            Attr::Class(Class::ReferenceHanging),
                            Attr::TestId(TestId::Reference),
                        ],
                    );
                } else {
                    w.open(Tag::Li, &[Attr::Id(&r.id), Attr::TestId(TestId::Reference)]);
                }
                if !r.label.is_empty() {
                    w.open(Tag::Span, &[Attr::Class(Class::ReferenceLabel)]);
                    w.text(&r.label);
                    w.close();
                    w.text(b" ");
                }
                write_inlines(w, &r.body);
                w.close();
            }
            w.close();
        }
        Block::Footnotes(items) => write_footnotes(w, doc, Class::Footnotes, items),
    }
}

/// 著者の欄の格子（[`crate::authors::grid`]）を HTML に書き出す。段がなければ空。
///
/// 本文の HTML（[`render_document`]）の先頭に置き、viewer と reader が題名の見出しの著者の欄に移す（設計書 9 章「表示の状態」の題名の見出し）。
pub fn render_authors(rows: &[AuthorRow]) -> Vec<u8> {
    let mut w = HtmlWriter::new();
    if rows.iter().all(|r| r.cells.is_empty()) {
        return w.finish();
    }
    // 段、セル、行の間に空白を 1 つ置く。textContent（上部のバーと同じく文字だけを読む読み上げや検索）で、名前がつながらないようにするため。
    w.open(Tag::Div, &[Attr::Class(Class::Authors)]);
    for (ri, row) in rows.iter().filter(|r| !r.cells.is_empty()).enumerate() {
        if ri > 0 {
            w.text(b" ");
        }
        w.open(Tag::Div, &[Attr::Class(Class::AuthorRow)]);
        for (ci, cell) in row.cells.iter().enumerate() {
            if ci > 0 {
                w.text(b" ");
            }
            w.open(Tag::Div, &[Attr::Class(Class::Author)]);
            for (li, line) in cell.lines.iter().enumerate() {
                if li > 0 {
                    w.text(b" ");
                }
                w.open(Tag::Span, &[Attr::Class(Class::AuthorLine)]);
                for span in line {
                    write_author_span(&mut w, span);
                }
                w.close();
            }
            w.close();
        }
        w.close();
    }
    w.close();
    w.finish()
}

fn write_author_span(w: &mut HtmlWriter, span: &AuthorSpan) {
    let mut opened = 0;
    if span.sup {
        w.open(Tag::Sup, &[]);
        opened += 1;
    }
    if span.bold {
        w.open(Tag::B, &[]);
        opened += 1;
    }
    if span.italic {
        w.open(Tag::I, &[]);
        opened += 1;
    }
    if span.mono {
        w.open(Tag::Span, &[Attr::Class(Class::Mono)]);
        opened += 1;
    }
    w.text(&span.text);
    for _ in 0..opened {
        w.close();
    }
}

/// Document を HTML に書き出す（ADR-0006 の証明の候補 1、2 の `render_html(&Document) -> Vec<u8>`）。
///
/// 題名と著者は書かない（viewer が上部のバーに `textContent` で入れる。設計書 9 章）。
pub fn render_document(doc: &Document) -> Vec<u8> {
    let mut w = HtmlWriter::new();
    if !doc.title_notes.is_empty() {
        write_footnotes(&mut w, doc, Class::TitleNotes, &doc.title_notes);
    }
    if !doc.abstract_blocks.is_empty() {
        w.open(Tag::Section, &[Attr::Class(Class::Abstract)]);
        for b in &doc.abstract_blocks {
            write_block(&mut w, doc, b);
        }
        w.close();
    }
    for section in &doc.sections {
        match &section.heading {
            Some(h) => {
                w.open(Tag::Section, &[Attr::Id(&h.id)]);
                let tag = match h.level {
                    0 | 1 => Tag::H2,
                    2 => Tag::H3,
                    _ => Tag::H4,
                };
                w.open(tag, &[Attr::TestId(TestId::Heading)]);
                if let Some(number) = &h.number {
                    w.open(Tag::Span, &[Attr::Class(Class::HeadingNumber)]);
                    w.text(number);
                    w.close();
                    w.text(b" ");
                }
                w.text(&h.text);
                w.close();
            }
            None => w.open(Tag::Section, &[]),
        }
        for b in &section.blocks {
            write_block(&mut w, doc, b);
        }
        w.close();
    }
    w.finish()
}

#[cfg(test)]
mod tests;
