// HTML のエスケープと許可リストの書き出し（設計書 5 章「HTML のエスケープと許可するタグ」、14 章「安全性」、
// ADR-0006 の証明の候補 1、2）。

use super::*;
use crate::types::{
    CellAlign, CellRules, ExcludedCounts, FigureItem, FigureKind, Footnote, Heading, IdKind,
    MathItem, MathSpan, Reference, Region, Section, TableCell, TableRow,
};
use proptest::prelude::*;

fn text(s: &str) -> Inline {
    Inline::Text {
        text: s.as_bytes().to_vec(),
        bold: false,
        italic: false,
        mono: false,
    }
}

fn empty_doc() -> Document {
    Document {
        title: Vec::new(),
        authors: Vec::new(),
        title_notes: Vec::new(),
        abstract_blocks: Vec::new(),
        sections: Vec::new(),
        math: Vec::new(),
        figures: Vec::new(),
        tables: Vec::new(),
        references: Vec::new(),
        footnotes: Vec::new(),
        glyph_count: 0,
        excluded: ExcludedCounts::default(),
    }
}

#[test]
fn テキストの特別な文字を実体参照にする() {
    let mut out = Vec::new();
    escape_into(&mut out, b"a<b>&\"c'");
    assert_eq!(out, b"a&lt;b&gt;&amp;&quot;c&#39;".to_vec());
}

#[test]
fn 文字の向きを変える制御文字と_c0_の制御文字を取り除く() {
    let mut out = Vec::new();
    escape_into(
        &mut out,
        "a\u{202E}b\u{0}c\u{1F}d\te\nf\u{2066}g\u{200F}h\u{061C}i\rj".as_bytes(),
    );
    assert_eq!(out, "abcd\te\nfghij".as_bytes().to_vec());
}

#[test]
fn 正しくない_utf8_を置換文字にする() {
    assert_eq!(
        sanitize(&[b'a', 0xff, b'b']),
        "a\u{FFFD}b".as_bytes().to_vec()
    );
    // サロゲートを UTF-8 にしたもの（ED A0 80）は正しくない。
    assert_eq!(
        sanitize(&[0xed, 0xa0, 0x80]),
        "\u{FFFD}\u{FFFD}\u{FFFD}".as_bytes().to_vec()
    );
}

#[test]
fn sanitize_はエスケープしない() {
    assert_eq!(sanitize("<a>\u{202E}".as_bytes()), b"<a>".to_vec());
}

#[test]
fn 段落と見出しを決めた形で書き出す() {
    let mut doc = empty_doc();
    doc.sections.push(Section {
        heading: Some(Heading {
            level: 1,
            number: Some(b"1".to_vec()),
            text: b"Intro <x>".to_vec(),
            id: Id::new(IdKind::Section, b"1").expect("ID"),
        }),
        blocks: vec![Block::Paragraph(vec![text("a & b"), Inline::Math(0)])],
    });
    assert_eq!(
        String::from_utf8(render_document(&doc)).expect("UTF-8"),
        "<section id=\"sec-1\"><h2 data-testid=\"viewer-heading\"><span class=\"heading-number\">1</span> Intro &lt;x&gt;</h2>\
<p data-testid=\"viewer-paragraph\">a &amp; b<span class=\"math-inline\" data-math=\"0\" data-testid=\"viewer-math\"></span></p></section>"
    );
}

#[test]
fn 別行数式と図と表と参考文献を決めた形で書き出す() {
    let mut doc = empty_doc();
    doc.math.push(MathItem {
        display: true,
        tex: Some(b"x".to_vec()),
        span: MathSpan {
            number: Some(b"3".to_vec()),
            ..MathSpan::default()
        },
        id: Id::new(IdKind::Equation, b"3"),
    });
    doc.figures.push(FigureItem {
        kind: FigureKind::Figure,
        region: Region {
            rect: crate::types::Rect {
                x: 0,
                y: 0,
                w: 640,
                h: 320,
            },
            ..Region::default()
        },
        id: Id::new(IdKind::Figure, b"1"),
        caption: vec![text("Figure 1: A")],
        alt: b"Figure 1: A".to_vec(),
    });
    doc.tables.push(TableItem {
        id: Id::new(IdKind::Table, b"1"),
        caption: vec![text("Table 1")],
        caption_below: false,
        compact: false,
        thin_frame: false,
        columns: 2,
        rows: vec![
            TableRow {
                header: true,
                rule_above: false,
                heavy_rule_above: false,
                cells: vec![TableCell {
                    colspan: 9,
                    rowspan: 1,
                    align: CellAlign::Left,
                    rules: CellRules::default(),
                    content: vec![text("h")],
                }],
            },
            TableRow {
                header: false,
                rule_above: false,
                heavy_rule_above: false,
                cells: vec![
                    TableCell {
                        colspan: 1,
                        rowspan: 1,
                        align: CellAlign::Left,
                        rules: CellRules::default(),
                        content: vec![text("a")],
                    },
                    TableCell {
                        colspan: 1,
                        rowspan: 1,
                        align: CellAlign::Left,
                        rules: CellRules::default(),
                        content: vec![text("b")],
                    },
                ],
            },
        ],
    });
    doc.references.push(Reference {
        id: Id::new(IdKind::Bib, b"1").expect("ID"),
        label: b"[1]".to_vec(),
        label_generated: false,
        body: vec![text("K.")],
    });
    doc.sections.push(Section {
        heading: None,
        blocks: vec![
            Block::DisplayMath(0),
            Block::Figure(0),
            Block::Table(0),
            Block::References(vec![0]),
        ],
    });
    let html = String::from_utf8(render_document(&doc)).expect("UTF-8");
    assert_eq!(
        html,
        "<section>\
<div class=\"equation\" id=\"eq-3\"><div class=\"math-display\" data-math=\"0\" data-testid=\"viewer-math\"></div><span class=\"equation-number\">(3)</span></div>\
<figure id=\"fig-1\"><div class=\"figure-frame\" data-figure=\"0\" data-ratio=\"640/320\" data-testid=\"viewer-figure\"></div><figcaption>Figure 1: A</figcaption></figure>\
<figure id=\"tab-1\"><figcaption>Table 1</figcaption><table data-testid=\"viewer-table\"><thead><tr><th colspan=\"2\">h</th></tr></thead><tbody><tr><td>a</td><td>b</td></tr></tbody></table></figure>\
<ol class=\"references\"><li id=\"bib-1\" data-testid=\"viewer-reference\"><span class=\"reference-label\">[1]</span> K.</li></ol>\
</section>"
    );
}

const TAGS: &[&str] = &[
    "section",
    "h1",
    "h2",
    "h3",
    "h4",
    "p",
    "span",
    "div",
    "a",
    "b",
    "i",
    "sup",
    "sub",
    "figure",
    "figcaption",
    "table",
    "thead",
    "tbody",
    "tr",
    "th",
    "td",
    "ol",
    "li",
];
const ATTRS: &[&str] = &[
    "id",
    "class",
    "colspan",
    "rowspan",
    "data-math",
    "data-figure",
    "data-ratio",
    "data-testid",
    "href",
];

/// コアとは別に書いた、出力の HTML の検査。タグと属性が許可リストの中にあり、属性の値が `"` で囲まれ、
/// タグが釣り合うことを確かめ、テキストの部分を返す。
fn check_html(html: &str) -> Result<String, String> {
    let bytes = html.as_bytes();
    let mut stack: Vec<String> = Vec::new();
    let mut texts = String::new();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'<' {
            let end = html[i..].find('>').ok_or("閉じない <")? + i;
            let inner = &html[i + 1..end];
            if let Some(name) = inner.strip_prefix('/') {
                let top = stack.pop().ok_or("開いていないタグを閉じた")?;
                if top != name {
                    return Err(format!("釣り合わない: {top} と {name}"));
                }
            } else {
                let mut parts = inner.splitn(2, ' ');
                let name = parts.next().unwrap_or("");
                if !TAGS.contains(&name) {
                    return Err(format!("許可しないタグ: {name}"));
                }
                let mut rest = parts.next().unwrap_or("");
                while !rest.is_empty() {
                    let eq = rest.find("=\"").ok_or("属性の値が \" で囲まれていない")?;
                    let attr = &rest[..eq];
                    if !ATTRS.contains(&attr) {
                        return Err(format!("許可しない属性: {attr}"));
                    }
                    let after = &rest[eq + 2..];
                    let close = after.find('"').ok_or("閉じない属性の値")?;
                    let value = &after[..close];
                    if value.contains('<') || value.contains('>') {
                        return Err("属性の値に < か > がある".into());
                    }
                    rest = after[close + 1..].trim_start();
                }
                stack.push(name.to_string());
            }
            i = end + 1;
        } else {
            let next = html[i..].find('<').map_or(bytes.len(), |n| n + i);
            let text = &html[i..next];
            if text.contains('>') {
                return Err("テキストに > がある".into());
            }
            texts.push_str(text);
            i = next;
        }
    }
    if stack.is_empty() {
        Ok(texts)
    } else {
        Err("閉じていないタグがある".into())
    }
}

fn arb_inline() -> impl Strategy<Value = Inline> {
    prop_oneof![
        (any::<String>(), any::<bool>(), any::<bool>()).prop_map(|(s, bold, italic)| {
            Inline::Text {
                text: s.into_bytes(),
                bold,
                italic,
                mono: false,
            }
        }),
        (0usize..3).prop_map(Inline::Math),
        (any::<String>(), "[a-z0-9-]{1,8}").prop_map(|(s, id)| Inline::Link {
            text: s.into_bytes(),
            target: Id::new(IdKind::Bib, id.as_bytes()).expect("ID"),
        }),
    ]
}

fn arb_doc() -> impl Strategy<Value = Document> {
    (
        prop::collection::vec(prop::collection::vec(arb_inline(), 0..4), 0..4),
        prop::collection::vec(any::<String>(), 0..3),
        any::<String>(),
        (any::<String>(), any::<bool>(), 0u32..5, any::<bool>()),
    )
        .prop_map(
            |(paragraphs, headings, label, (s, header_last, colspan, with_id))| {
                let mut doc = empty_doc();
                doc.abstract_blocks.push(Block::Paragraph(vec![text(&s)]));
                doc.math.push(MathItem {
                    display: true,
                    tex: None,
                    span: MathSpan {
                        number: Some(s.clone().into_bytes()),
                        ..MathSpan::default()
                    },
                    id: if with_id {
                        Id::new(IdKind::Equation, b"1")
                    } else {
                        None
                    },
                });
                doc.figures.push(FigureItem {
                    kind: FigureKind::Figure,
                    region: Region::default(),
                    id: None,
                    caption: vec![text(&s)],
                    alt: s.clone().into_bytes(),
                });
                let cell = |c: u32| TableCell {
                    colspan: c,
                    rowspan: c,
                    align: if c.is_multiple_of(2) {
                        CellAlign::Center
                    } else {
                        CellAlign::Right
                    },
                    rules: CellRules {
                        left: c.is_multiple_of(2),
                        right: true,
                        below: c.is_multiple_of(3),
                        below_joined: c.is_multiple_of(5),
                    },
                    content: vec![text(&s)],
                };
                let mut rows = vec![
                    TableRow {
                        header: true,
                        rule_above: false,
                        heavy_rule_above: false,
                        cells: vec![cell(colspan)],
                    },
                    TableRow {
                        header: false,
                        rule_above: false,
                        heavy_rule_above: false,
                        cells: vec![cell(1), cell(colspan)],
                    },
                ];
                if header_last {
                    rows.reverse();
                }
                doc.tables.push(TableItem {
                    id: None,
                    caption: vec![text(&s)],
                    caption_below: false,
                    compact: false,
                    thin_frame: false,
                    columns: 2,
                    rows,
                });
                for (i, h) in headings.iter().enumerate() {
                    let mut blocks: Vec<Block> =
                        paragraphs.iter().cloned().map(Block::Paragraph).collect();
                    blocks.push(Block::DisplayMath(0));
                    blocks.push(Block::Figure(0));
                    blocks.push(Block::Table(0));
                    // 範囲外の番号でも、壊れた HTML を書かない。
                    blocks.push(Block::DisplayMath(9));
                    blocks.push(Block::Figure(9));
                    doc.sections.push(Section {
                        heading: Some(Heading {
                            level: (i % 4) as u8,
                            number: Some(h.clone().into_bytes()),
                            text: h.clone().into_bytes(),
                            id: Id::numbered(IdKind::Section, b"u-", i),
                        }),
                        blocks,
                    });
                }
                doc.references.push(Reference {
                    id: Id::numbered(IdKind::Bib, b"", 1),
                    label: label.into_bytes(),
                    label_generated: false,
                    body: vec![text("x")],
                });
                doc.sections.push(Section {
                    heading: None,
                    blocks: vec![Block::References(vec![0])],
                });
                doc
            },
        )
}

#[test]
fn 本文の行のあとの見出しの行は_thead_を_2_つ作らず本文の行として書く() {
    let mut doc = empty_doc();
    let cell = |s: &str| TableCell {
        colspan: 1,
        rowspan: 1,
        align: CellAlign::Left,
        rules: CellRules::default(),
        content: vec![text(s)],
    };
    doc.tables.push(TableItem {
        id: None,
        caption: Vec::new(),
        caption_below: false,
        compact: false,
        thin_frame: false,
        columns: 1,
        rows: vec![
            TableRow {
                header: true,
                rule_above: false,
                heavy_rule_above: false,
                cells: vec![cell("h")],
            },
            TableRow {
                header: false,
                rule_above: false,
                heavy_rule_above: false,
                cells: vec![cell("a")],
            },
            TableRow {
                header: true,
                rule_above: false,
                heavy_rule_above: false,
                cells: vec![cell("h2")],
            },
        ],
    });
    doc.sections.push(Section {
        heading: None,
        blocks: vec![Block::Table(0)],
    });
    assert_eq!(
        String::from_utf8(render_document(&doc)).expect("UTF-8"),
        "<section><figure><table data-testid=\"viewer-table\"><thead><tr><th>h</th></tr></thead>\
<tbody><tr><td>a</td></tr><tr><td>h2</td></tr></tbody></table></figure></section>"
    );
}

#[test]
fn 検査はテキストの途中にある_gt_を見つける() {
    assert!(check_html("<p>a>b</p>").is_err());
}

proptest! {
    // ADR-0006 の証明の候補 1、2：PDF 由来の文字列はタグにも属性にもならず、タグは釣り合い、許可リストの中にある。
    #[test]
    fn どんな文字列を入れてもタグと属性は許可リストの中にあり釣り合う(doc in arb_doc()) {
        let html = String::from_utf8(render_document(&doc)).expect("UTF-8");
        let checked = check_html(&html);
        prop_assert!(checked.is_ok(), "{:?}: {}", checked, html);
    }

    #[test]
    fn エスケープした文字列には特別な文字も取り除く文字も残らない(s in any::<String>()) {
        let mut out = Vec::new();
        escape_into(&mut out, s.as_bytes());
        let out = String::from_utf8(out).expect("UTF-8");
        prop_assert!(!out.contains(['<', '>', '"', '\'']));
        prop_assert!(!out.chars().any(|c| is_stripped(c as u32)));
    }

    #[test]
    fn sanitize_の出力は正しい_utf8_になる(bytes in prop::collection::vec(any::<u8>(), 0..64)) {
        prop_assert!(String::from_utf8(sanitize(&bytes)).is_ok());
    }
}

#[test]
fn 題名の脚注を先頭に本文の脚注を囲みに書き右肩の記号を上付きのリンクにする() {
    let note = |n: usize, label: &str, body: &str| Footnote {
        id: Id::numbered(IdKind::Footnote, b"", n),
        label: label.as_bytes().to_vec(),
        page: 0,
        body: vec![text(body)],
    };
    let mut doc = empty_doc();
    doc.footnotes = vec![
        note(1, "∗", "Equal."),
        note(2, "", "A <venue>."),
        note(3, "1", "Body."),
    ];
    doc.title_notes = vec![0, 1];
    doc.abstract_blocks = vec![Block::Paragraph(vec![text("Abs")])];
    doc.sections = vec![Section {
        heading: None,
        blocks: vec![
            Block::Paragraph(vec![
                text("word"),
                Inline::FootnoteRef {
                    label: b"1".to_vec(),
                    page: 0,
                    target: Some(Id::numbered(IdKind::Footnote, b"", 3)),
                },
                text(" and"),
                Inline::FootnoteRef {
                    label: b"\xe2\x80\xa0".to_vec(),
                    page: 0,
                    target: None,
                },
            ]),
            Block::Footnotes(vec![2]),
        ],
    }];
    let html = String::from_utf8(render_document(&doc)).expect("UTF-8");
    assert_eq!(
        html,
        concat!(
            r#"<div class="title-notes">"#,
            r#"<p class="footnote" id="fn-1" data-testid="viewer-footnote"><sup class="footnote-mark">∗</sup>Equal.</p>"#,
            r#"<p class="footnote" id="fn-2" data-testid="viewer-footnote">A &lt;venue&gt;.</p>"#,
            r#"</div>"#,
            r#"<section class="abstract"><p data-testid="viewer-paragraph">Abs</p></section>"#,
            r##"<section><p data-testid="viewer-paragraph">word<sup class="footnote-ref"><a href="#fn-3">1</a></sup> and<sup class="footnote-ref">†</sup></p>"##,
            r#"<div class="footnotes"><p class="footnote" id="fn-3" data-testid="viewer-footnote"><sup class="footnote-mark">1</sup>Body.</p></div>"#,
            r#"</section>"#,
        )
    );
}

#[test]
fn 著者の欄の格子を段とセルと行の要素にし太字と等幅と上付きを付けて文字をエスケープする() {
    use crate::authors::{AuthorCell, AuthorRow, AuthorSpan};
    let span = |t: &str, bold: bool, mono: bool, sup: bool| AuthorSpan {
        text: t.as_bytes().to_vec(),
        bold,
        italic: false,
        mono,
        sup,
    };
    let rows = vec![AuthorRow {
        cells: vec![
            AuthorCell {
                lines: vec![
                    vec![
                        span("Ann <Lee>", true, false, false),
                        span("∗", false, false, true),
                    ],
                    vec![span("a@b.c", false, true, false)],
                ],
            },
            AuthorCell {
                lines: vec![vec![span("Bo", true, false, false)]],
            },
        ],
    }];
    assert_eq!(
        String::from_utf8(render_authors(&rows)).unwrap_or_default(),
        concat!(
            r#"<div class="authors"><div class="author-row">"#,
            r#"<div class="author"><span class="author-line"><b>Ann &lt;Lee&gt;</b><sup>∗</sup></span> "#,
            r#"<span class="author-line"><span class="mono">a@b.c</span></span></div> "#,
            r#"<div class="author"><span class="author-line"><b>Bo</b></span></div>"#,
            r#"</div></div>"#
        )
    );
    assert!(render_authors(&[]).is_empty());
}

#[test]
fn 等幅の文字列を_mono_の_span_にする() {
    let mut doc = empty_doc();
    doc.sections.push(Section {
        heading: None,
        blocks: vec![Block::Paragraph(vec![
            text("Mail: "),
            Inline::Text {
                text: b"a@b.org".to_vec(),
                bold: false,
                italic: false,
                mono: true,
            },
        ])],
    });
    assert_eq!(
        String::from_utf8(render_document(&doc)).unwrap_or_default(),
        r#"<section><p data-testid="viewer-paragraph">Mail: <span class="mono">a@b.org</span></p></section>"#
    );
}

#[test]
fn コアが作ったラベルの参考文献の項目にはぶら下げの_class_を付ける() {
    let mut doc = empty_doc();
    doc.references.push(Reference {
        id: Id::numbered(IdKind::Bib, b"", 1),
        label: b"[Kim, 2018]".to_vec(),
        label_generated: true,
        body: vec![text("Kim. 2018.")],
    });
    doc.sections.push(Section {
        heading: None,
        blocks: vec![Block::References(vec![0])],
    });
    assert_eq!(
        String::from_utf8(render_document(&doc)).unwrap_or_default(),
        concat!(
            r#"<section><ol class="references"><li id="bib-1" class="reference-hanging" data-testid="viewer-reference">"#,
            r#"<span class="reference-label">[Kim, 2018]</span> Kim. 2018.</li></ol></section>"#
        )
    );
}

#[test]
fn 表の行とセルの罫線とそろえ方と縦の結合をクラスと_rowspan_で書く() {
    let mut doc = empty_doc();
    let cell = |s: &str, rowspan: u32, align: CellAlign, rules: CellRules| TableCell {
        colspan: 1,
        rowspan,
        align,
        rules,
        content: vec![text(s)],
    };
    let plain = CellRules::default();
    doc.tables.push(TableItem {
        id: None,
        caption: vec![text("Table 1")],
        caption_below: true,
        columns: 2,
        compact: true,
        thin_frame: true,
        rows: vec![
            TableRow {
                header: false,
                rule_above: false,
                heavy_rule_above: false,
                cells: vec![
                    // 縦の結合は表の最後の行までに収める（3 行は 2 行にする）。
                    cell("L", 3, CellAlign::Left, plain),
                    cell(
                        "1",
                        1,
                        CellAlign::Right,
                        CellRules {
                            left: true,
                            right: true,
                            below: true,
                            below_joined: false,
                        },
                    ),
                ],
            },
            TableRow {
                header: false,
                rule_above: true,
                heavy_rule_above: true,
                cells: vec![cell("2", 1, CellAlign::Center, plain)],
            },
        ],
    });
    doc.sections.push(Section {
        heading: None,
        blocks: vec![Block::Table(0)],
    });
    let html = String::from_utf8(render_document(&doc)).expect("UTF-8");
    assert_eq!(
        html,
        "<section><figure><table class=\"table-compact frame-thin\" data-testid=\"viewer-table\"><tbody>\
<tr><td rowspan=\"2\">L</td><td class=\"align-right rule-left rule-right rule-below\">1</td></tr>\
<tr class=\"rule-above rule-above-heavy\"><td class=\"align-center\">2</td></tr>\
</tbody></table><figcaption>Table 1</figcaption></figure></section>"
    );
    assert!(check_html(&html).is_ok());
}

#[test]
fn 画像にする表のキャプションは_pdf_で表の上にあれば枠の前に書く() {
    let mut doc = empty_doc();
    let line = |y: i32| crate::types::Line {
        page: 0,
        glyphs: vec![0],
        bbox: crate::types::Rect {
            x: 0,
            y,
            w: 640,
            h: 10,
        },
        baseline: y + 8,
        size: 10,
    };
    for (kind, caption_y) in [(FigureKind::TableImage, 0), (FigureKind::Figure, 0)] {
        doc.figures.push(FigureItem {
            kind,
            region: Region {
                rect: crate::types::Rect {
                    x: 0,
                    y: 100,
                    w: 640,
                    h: 320,
                },
                caption: vec![line(caption_y)],
                ..Region::default()
            },
            id: None,
            caption: vec![text("C")],
            alt: b"C".to_vec(),
        });
    }
    doc.sections.push(Section {
        heading: None,
        blocks: vec![Block::Figure(0), Block::Figure(1)],
    });
    let html = String::from_utf8(render_document(&doc)).expect("UTF-8");
    assert_eq!(
        html,
        "<section><figure><figcaption>C</figcaption><div class=\"figure-frame\" data-figure=\"0\" data-ratio=\"640/320\" data-testid=\"viewer-figure\"></div></figure>\
<figure><div class=\"figure-frame\" data-figure=\"1\" data-ratio=\"640/320\" data-testid=\"viewer-figure\"></div><figcaption>C</figcaption></figure></section>"
    );
}
