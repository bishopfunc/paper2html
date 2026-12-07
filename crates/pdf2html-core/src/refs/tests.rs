// 参考文献の項目の区切りと、引用と相互参照のリンク（設計書 7 章「参考文献と相互参照のリンク」、14 章「図と画像」）。
// 行の位置は fixtures/tex/refs.tex（数字のラベル）と fixtures/tex/refs-authoryear.tex（著者と年、ぶら下げインデント）を
// pdf.js で測った値（2026-12-04）を pt の整数に丸めて写す。項目の間は約 20 pt、続きの行の字下げは 10 pt と 15 pt だった。

use super::*;
use crate::figures::test_page::PageBuilder;
use crate::types::{
    CellAlign, CellRules, ExcludedCounts, FigureItem, FigureKind, Heading, MathItem, MathSpan,
    Reference, Region, Section, TableCell, TableItem, TableRow,
};

fn id(kind: IdKind, rest: &str) -> Id {
    Id::new(kind, rest.as_bytes()).expect("ID")
}

fn heading(text: &str) -> HeadingInfo {
    HeadingInfo {
        level: 1,
        number: None,
        text: text.as_bytes().to_vec(),
        name: None,
    }
}

fn texts(input: &Input, item: &RefDraft) -> Vec<String> {
    item.group
        .lines
        .iter()
        .map(|l| String::from_utf8(lines::line_text(input, l)).expect("UTF-8"))
        .collect()
}

/// 見出しの行と、段落の候補の列から、参考文献を探す。
fn find(
    b: PageBuilder,
    title: &str,
    groups: Vec<Vec<Line>>,
    heading_line: Line,
) -> (Input, Option<RefSection>) {
    let (input, _) = b.finish();
    let mut drafts = vec![DraftBlock::Lines(LineGroup {
        page: 0,
        lines: vec![heading_line],
    })];
    drafts.extend(
        groups
            .into_iter()
            .map(|lines| DraftBlock::Lines(LineGroup { page: 0, lines })),
    );
    let h = heading(title);
    let found = find_references(&input, &drafts, &[(0, &h)]);
    (input, found)
}

#[test]
fn 数字のラベルで項目に分けラベルの字形を本文から除く() {
    let mut b = PageBuilder::new(1);
    let head = b.line(0, 134, 596, 14, "References");
    let lines = vec![
        b.line(0, 134, 618, 10, "[1] A. Author. A title. 2018."),
        b.line(0, 134, 638, 10, "[2] B. Writer and C. Other. Another"),
        b.line(0, 149, 650, 10, "[Online]. Available: example.com"),
        b.line(0, 134, 670, 10, "[3] C. Third. Last. 2020."),
    ];
    let (input, found) = find(b, "References", vec![lines], head);
    let rs = found.expect("参考文献");
    assert_eq!(rs.blocks, vec![1]);
    let ids: Vec<&[u8]> = rs.items.iter().map(|i| i.id.as_bytes()).collect();
    assert_eq!(ids, vec![b"bib-1".as_slice(), b"bib-2", b"bib-3"]);
    assert_eq!(rs.items[1].label, b"[2]".to_vec());
    assert_eq!(
        texts(&input, &rs.items[0]),
        vec!["A. Author. A title. 2018."]
    );
    assert_eq!(rs.items[1].group.lines.len(), 2);
}

#[test]
fn 番号に点を付けたラベルは前の番号に_1_を足した番号のときだけ区切る() {
    let mut b = PageBuilder::new(1);
    let head = b.line(0, 72, 80, 12, "Bibliography");
    let lines = vec![
        b.line(0, 72, 100, 10, "1. A. Author. A title in a journal,"),
        b.line(0, 72, 112, 10, "2018. URL x"),
        b.line(0, 72, 124, 10, "2. B. Writer. Another."),
    ];
    let (_, found) = find(b, "BIBLIOGRAPHY", vec![lines], head);
    let rs = found.expect("参考文献");
    assert_eq!(rs.items.len(), 2);
    assert_eq!(rs.items[0].group.lines.len(), 2);
    assert_eq!(rs.items[1].id, id(IdKind::Bib, "2"));
}

#[test]
fn ラベルがなければぶら下げインデントで区切り出てきた順の番号を_id_にする() {
    let mut b = PageBuilder::new(1);
    let head = b.line(0, 134, 339, 14, "References");
    let lines = vec![
        b.line(
            0,
            134,
            361,
            10,
            "Kim, B., Azevedo, V. C., and Thuerey, N. 2018. Deep fluids:",
        ),
        b.line(
            0,
            144,
            373,
            10,
            "network for parameterized fluid simulations.",
        ),
        b.line(
            0,
            134,
            393,
            10,
            "Lee, J. and Park, A. 2019. Another title that is long enough",
        ),
        b.line(0, 144, 405, 10, "second line in the list."),
        b.line(
            0,
            134,
            425,
            10,
            "Park, A. 2020a. The first paper of the year.",
        ),
    ];
    let (_, found) = find(b, "References", vec![lines], head);
    let rs = found.expect("参考文献");
    let sizes: Vec<usize> = rs.items.iter().map(|i| i.group.lines.len()).collect();
    assert_eq!(sizes, vec![2, 2, 1]);
    assert!(rs.items[0].label.is_empty());
    assert_eq!(rs.items[2].id, id(IdKind::Bib, "3"));
}

#[test]
fn ラベルもぶら下げインデントもなければ段落ごとに_1_つの項目にする() {
    let mut b = PageBuilder::new(1);
    let head = b.line(0, 72, 80, 12, "参考文献");
    let first = vec![b.line(0, 72, 100, 10, "Kim, B. 2018. Deep fluids.")];
    let second = vec![b.line(0, 72, 116, 10, "Lee, J. 2019. Other.")];
    let (_, found) = find(b, "参考文献", vec![first, second], head);
    let rs = found.expect("参考文献");
    assert_eq!(rs.blocks, vec![1, 2]);
    assert_eq!(rs.items.len(), 2);
}

#[test]
fn 英字のラベルで項目に分け_id_は出てきた順の番号にする() {
    let mut b = PageBuilder::new(1);
    let head = b.line(0, 72, 80, 12, "References");
    let lines = vec![
        b.line(0, 72, 100, 10, "[Kim18] B. Kim. Deep fluids. 2018."),
        b.line(0, 72, 116, 10, "[Lee19] J. Lee. Another. 2019."),
    ];
    let (input, found) = find(b, "References", vec![lines], head);
    let rs = found.expect("参考文献");
    let labels: Vec<&[u8]> = rs.items.iter().map(|i| i.label.as_slice()).collect();
    assert_eq!(labels, vec![b"[Kim18]".as_slice(), b"[Lee19]"]);
    let ids: Vec<&[u8]> = rs.items.iter().map(|i| i.id.as_bytes()).collect();
    assert_eq!(ids, vec![b"bib-1".as_slice(), b"bib-2"]);
    assert_eq!(texts(&input, &rs.items[1]), vec!["J. Lee. Another. 2019."]);
}

#[test]
fn 参考文献は次の見出しの手前までにする() {
    let mut b = PageBuilder::new(1);
    let refs_head = b.line(0, 72, 80, 12, "References");
    let refs = vec![b.line(0, 72, 100, 10, "[1] A. Author. 2018.")];
    let next_head = b.line(0, 72, 130, 12, "A Appendix");
    let after = vec![b.line(0, 72, 150, 10, "[2] Not a reference.")];
    let (input, _) = b.finish();
    let drafts: Vec<DraftBlock> = [vec![refs_head], refs, vec![next_head], after]
        .into_iter()
        .map(|lines| DraftBlock::Lines(LineGroup { page: 0, lines }))
        .collect();
    let h1 = heading("References");
    let h2 = heading("A Appendix");
    let rs = find_references(&input, &drafts, &[(0, &h1), (2, &h2)]).expect("参考文献");
    assert_eq!(rs.blocks, vec![1]);
    assert_eq!(rs.items.len(), 1);
}

#[test]
fn 見出しと最後の項目の間の図と表を浮動の図として返し最後の項目より後ろの図は含めない() {
    let mut b = PageBuilder::new(2);
    let head = b.line(0, 72, 600, 12, "References");
    let first = vec![b.line(0, 72, 620, 10, "[1] A. Author. 2018.")];
    let second = vec![b.line(1, 72, 300, 10, "[2] B. Writer. 2019.")];
    let (input, _) = b.finish();
    let drafts = vec![
        DraftBlock::Lines(LineGroup {
            page: 0,
            lines: vec![head],
        }),
        DraftBlock::Lines(LineGroup {
            page: 0,
            lines: first,
        }),
        DraftBlock::Figure(0),
        DraftBlock::Lines(LineGroup {
            page: 1,
            lines: second,
        }),
        DraftBlock::Figure(1),
    ];
    let h = heading("References");
    let rs = find_references(&input, &drafts, &[(0, &h)]).expect("参考文献");
    assert_eq!(rs.heading, 0);
    assert_eq!(rs.blocks, vec![1, 3]);
    assert_eq!(rs.floats, vec![2]);
    assert_eq!(rs.items.len(), 2);
}

#[test]
fn 参考文献の見出しがなければ項目を作らない() {
    let mut b = PageBuilder::new(1);
    let head = b.line(0, 72, 80, 12, "Conclusion");
    let lines = vec![b.line(0, 72, 100, 10, "[1] A. Author.")];
    let (_, found) = find(b, "Conclusion", vec![lines], head);
    assert_eq!(found, None);
}

// --- link ---

fn text(s: &str) -> Inline {
    Inline::Text {
        text: s.as_bytes().to_vec(),
        bold: false,
        italic: false,
        mono: false,
    }
}

fn link_to(s: &str, target: Id) -> Inline {
    Inline::Link {
        text: s.as_bytes().to_vec(),
        target,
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

fn reference(n: usize, label: &str, body: &str) -> Reference {
    Reference {
        id: Id::numbered(IdKind::Bib, b"", n),
        label: label.as_bytes().to_vec(),
        label_generated: false,
        body: vec![text(body)],
    }
}

/// 段落 1 つと参考文献の一覧を持つ文書。
fn doc_with(paragraph: &str, references: Vec<Reference>) -> Document {
    let mut doc = empty_doc();
    let items = (0..references.len()).collect();
    doc.references = references;
    doc.sections = vec![Section {
        heading: None,
        blocks: vec![
            Block::Paragraph(vec![text(paragraph)]),
            Block::References(items),
        ],
    }];
    doc
}

fn paragraph(doc: &Document) -> &Vec<Inline> {
    match &doc.sections[0].blocks[0] {
        Block::Paragraph(v) => v,
        other => panic!("段落でない：{other:?}"),
    }
}

#[test]
fn 数字の引用は数字ごとにリンクにし範囲は見えている両端だけをリンクにする() {
    let refs = (1..=10)
        .map(|n| reference(n, &format!("[{n}]"), "A. Author."))
        .collect();
    let mut doc = doc_with("in [3, 7] and [3–5], not [0, 1] or [12].", refs);
    link(&mut doc);
    let b = |n: &str| id(IdKind::Bib, n);
    assert_eq!(
        paragraph(&doc),
        &vec![
            text("in ["),
            link_to("3", b("3")),
            text(", "),
            link_to("7", b("7")),
            text("] and ["),
            link_to("3", b("3")),
            text("–"),
            link_to("5", b("5")),
            text("], not [0, 1] or [12]."),
        ]
    );
}

#[test]
fn 英字のラベルの引用はすべてのラベルが参考文献にあるときだけリンクにする() {
    let refs = vec![
        reference(1, "[Kim18]", "B. Kim."),
        reference(2, "[Lee19]", "J. Lee."),
    ];
    let mut doc = doc_with("see [Kim18, Lee19] and [Kim18, Foo20].", refs);
    link(&mut doc);
    assert_eq!(
        paragraph(&doc),
        &vec![
            text("see ["),
            link_to("Kim18", id(IdKind::Bib, "1")),
            text(", "),
            link_to("Lee19", id(IdKind::Bib, "2")),
            text("] and [Kim18, Foo20]."),
        ]
    );
}

#[test]
fn 著者と年の引用はちょうど_1_つの項目に当たったときだけリンクにする() {
    let refs = vec![
        reference(
            1,
            "",
            "Kim, B., Azevedo, V. C., and Thuerey, N. 2018. Deep fluids.",
        ),
        reference(2, "", "Byungsoo Lee and others. Title. 2019."),
        reference(3, "", "Park, A. 2020a. X."),
        reference(4, "", "Park, A. 2020b. Y."),
        reference(5, "", "Chen, X. 2021. A."),
        reference(6, "", "Chen, Y. 2021. B."),
    ];
    let mut doc = doc_with(
        "(Kim and Thuerey, 2018) and Lee et al. (2019) and Park 2020a but Chen 2021.",
        refs,
    );
    link(&mut doc);
    let b = |n: &str| id(IdKind::Bib, n);
    assert_eq!(
        paragraph(&doc),
        &vec![
            text("("),
            link_to("Kim and Thuerey, 2018", b("1")),
            text(") and "),
            link_to("Lee et al. (2019)", b("2")),
            text(" and "),
            link_to("Park 2020a", b("3")),
            text(" but Chen 2021."),
        ]
    );
}

// LLaMA の `(Shannon, 1948, 1951)` の 2 つ目の年がリンクにならなかった（2026-12-07）。
#[test]
fn 著者と年の引用に続く年も同じ姓の項目へのリンクにする() {
    let refs = vec![
        reference(1, "", "Claude E Shannon. 1948. A mathematical theory."),
        reference(2, "", "Claude E Shannon. 1951. Prediction and entropy."),
    ];
    let mut doc = doc_with("models (Shannon, 1948, 1951, 1999). Then", refs);
    link(&mut doc);
    let b = |n: &str| id(IdKind::Bib, n);
    assert_eq!(
        paragraph(&doc),
        &vec![
            text("models ("),
            link_to("Shannon, 1948", b("1")),
            text(", "),
            link_to("1951", b("2")),
            text(", 1999). Then"),
        ]
    );
}

/// 節 4.2、図 3、表 2、式 3 を持つ文書。
fn cross_doc(paragraph: &str) -> Document {
    let mut doc = empty_doc();
    doc.math.push(MathItem {
        display: true,
        tex: Some(b"x".to_vec()),
        span: MathSpan::default(),
        id: Some(id(IdKind::Equation, "3")),
    });
    doc.figures.push(FigureItem {
        kind: FigureKind::Figure,
        region: Region::default(),
        id: Some(id(IdKind::Figure, "3")),
        caption: vec![text("As in Table 2.")],
        alt: Vec::new(),
    });
    doc.tables.push(TableItem {
        id: Some(id(IdKind::Table, "2")),
        caption: Vec::new(),
        caption_below: false,
        compact: false,
        thin_frame: false,
        columns: 1,
        rows: vec![TableRow {
            header: false,
            rule_above: false,
            heavy_rule_above: false,
            cells: vec![TableCell {
                colspan: 1,
                rowspan: 1,
                align: CellAlign::Left,
                rules: CellRules::default(),
                content: vec![text("see Eq. (3)")],
            }],
        }],
    });
    doc.sections.push(Section {
        heading: Some(Heading {
            level: 2,
            number: Some(b"4.2".to_vec()),
            text: b"Setting".to_vec(),
            id: id(IdKind::Section, "4-2"),
        }),
        blocks: vec![
            Block::Paragraph(vec![text(paragraph)]),
            Block::DisplayMath(0),
            Block::Figure(0),
            Block::Table(0),
        ],
    });
    doc
}

#[test]
fn 図表数式節への参照を文書にある_id_へのリンクにする() {
    let mut doc = cross_doc(
        "Figure 3, Fig. 3, Table 2, Eq. (3), Equation 3, Section 4.2 and Sec. 4.2. \
         Not Figure 9, Figures 3, or (3). End Figure 3.",
    );
    link(&mut doc);
    let fig = || id(IdKind::Figure, "3");
    let sec = || id(IdKind::Section, "4-2");
    let eq = || id(IdKind::Equation, "3");
    assert_eq!(
        paragraph(&doc),
        &vec![
            link_to("Figure 3", fig()),
            text(", "),
            link_to("Fig. 3", fig()),
            text(", "),
            link_to("Table 2", id(IdKind::Table, "2")),
            text(", "),
            link_to("Eq. (3)", eq()),
            text(", "),
            link_to("Equation 3", eq()),
            text(", "),
            link_to("Section 4.2", sec()),
            text(" and "),
            link_to("Sec. 4.2", sec()),
            text(". Not Figure 9, Figures 3, or (3). End "),
            link_to("Figure 3", fig()),
            text("."),
        ]
    );
}

#[test]
fn キャプションと表のセルの参照もリンクにする() {
    let mut doc = cross_doc("x");
    link(&mut doc);
    assert_eq!(
        doc.figures[0].caption,
        vec![
            text("As in "),
            link_to("Table 2", id(IdKind::Table, "2")),
            text(".")
        ]
    );
    assert_eq!(
        doc.tables[0].rows[0].cells[0].content,
        vec![text("see "), link_to("Eq. (3)", id(IdKind::Equation, "3"))]
    );
}

#[test]
fn 参考文献の項目の中にはリンクを作らない() {
    let refs = vec![reference(1, "[1]", "See Figure 3 and [1].")];
    let mut doc = doc_with("x", refs);
    doc.figures.push(FigureItem {
        kind: FigureKind::Figure,
        region: Region::default(),
        id: Some(id(IdKind::Figure, "3")),
        caption: Vec::new(),
        alt: Vec::new(),
    });
    link(&mut doc);
    assert_eq!(doc.references[0].body, vec![text("See Figure 3 and [1].")]);
}

fn figure(n: &str) -> FigureItem {
    FigureItem {
        kind: FigureKind::Figure,
        region: Region::default(),
        id: Some(id(IdKind::Figure, n)),
        caption: Vec::new(),
        alt: Vec::new(),
    }
}

#[test]
fn 同じ_id_はブロックの順で後に出たものに続く番号を付け参照は最初の_id_を指す() {
    let mut doc = empty_doc();
    doc.figures = vec![figure("1"), figure("1"), figure("1")];
    // 文書の中では 2 つめ、1 つめ、3 つめの順に出る。
    doc.sections.push(Section {
        heading: None,
        blocks: vec![
            Block::Paragraph(vec![text("Figure 1")]),
            Block::Figure(1),
            Block::Figure(0),
            Block::Figure(2),
        ],
    });
    link(&mut doc);
    let ids: Vec<&[u8]> = doc
        .figures
        .iter()
        .map(|f| f.id.as_ref().expect("ID").as_bytes())
        .collect();
    assert_eq!(ids, vec![b"fig-1--2".as_slice(), b"fig-1", b"fig-1--3"]);
    assert_eq!(
        paragraph(&doc),
        &vec![link_to("Figure 1", id(IdKind::Figure, "1"))]
    );
}

#[test]
fn 引用符や全角の括弧や日本語に接する参照もリンクにする() {
    let mut doc = cross_doc("“Figure 3” と（Table 2）、Figure 3に示す。");
    link(&mut doc);
    assert_eq!(
        paragraph(&doc),
        &vec![
            text("“"),
            link_to("Figure 3", id(IdKind::Figure, "3")),
            text("” と（"),
            link_to("Table 2", id(IdKind::Table, "2")),
            text("）、"),
            link_to("Figure 3", id(IdKind::Figure, "3")),
            text("に示す。"),
        ]
    );
}

#[test]
fn 姓と年の間に区切りのない文字列と年の続きに数字がある文字列はリンクにしない() {
    let refs = vec![
        reference(1, "", "Kim, B. 2018. Deep fluids."),
        reference(2, "", "Park, A. 2020a. X."),
    ];
    let mut doc = doc_with(
        "Kim2018 and Park 2020a1 but “Kim, 2018” and Ödegaard.",
        refs,
    );
    link(&mut doc);
    assert_eq!(
        paragraph(&doc),
        &vec![
            text("Kim2018 and Park 2020a1 but “"),
            link_to("Kim, 2018", id(IdKind::Bib, "1")),
            text("” and Ödegaard."),
        ]
    );
}

#[test]
fn 数字で始まる英字のラベルの引用もラベルの集合で引く() {
    let refs = vec![
        reference(1, "[3DGS]", "B. Kerbl."),
        reference(2, "[2]", "C. Other."),
    ];
    let mut doc = doc_with("see [3DGS] and [2-99999].", refs);
    link(&mut doc);
    assert_eq!(
        paragraph(&doc),
        &vec![
            text("see ["),
            link_to("3DGS", id(IdKind::Bib, "1")),
            text("] and [2-99999]."),
        ]
    );
}

mod safety {
    // 設計書 14 章「安全性」：どんな文字列でも panic せず、リンクは文書にある ID だけを指し、文字列を落とさない。
    use super::*;
    use proptest::prelude::*;

    proptest! {
        #[test]
        fn どんな行の並びでも_panic_せず項目の_id_は重ならない(
            lines in prop::collection::vec(
                (
                    60i32..200,
                    prop::collection::vec(
                        prop::sample::select(vec![
                            "[", "]", "1", "2", "12.", "[3]", "[Kim18]", " ", "Kim,", "2018.", "é", "参考",
                            "References", "(", ")",
                        ]),
                        1..8,
                    ),
                    0usize..3,
                ),
                0..20,
            ),
        ) {
            let mut b = PageBuilder::new(1);
            let head = b.line(0, 72, 40, 12, "References");
            let mut drafts = vec![DraftBlock::Lines(LineGroup { page: 0, lines: vec![head] })];
            let mut group: Vec<Line> = Vec::new();
            for (k, (x, words, cut)) in lines.iter().enumerate() {
                let text = words.concat();
                if text.trim().is_empty() {
                    continue;
                }
                group.push(b.line(0, *x, 60 + 12 * k as i32, 10, &text));
                if *cut == 0 {
                    drafts.push(DraftBlock::Lines(LineGroup { page: 0, lines: std::mem::take(&mut group) }));
                }
            }
            if !group.is_empty() {
                drafts.push(DraftBlock::Lines(LineGroup { page: 0, lines: group }));
            }
            let (input, _) = b.finish();
            let h = heading("References");
            if let Some(rs) = find_references(&input, &drafts, &[(0, &h)]) {
                let mut ids: Vec<&[u8]> = rs.items.iter().map(|i| i.id.as_bytes()).collect();
                ids.sort_unstable();
                let n = ids.len();
                ids.dedup();
                prop_assert_eq!(ids.len(), n);
            }
        }


        #[test]
        fn どんな文字列でも_panic_せずリンク先は文書の中の_id_だけにする(
            words in prop::collection::vec(
                prop::sample::select(vec![
                    "[", "]", "1", "3", "12", "–", "-", ",", ";", " ", "(", ")", ".", "Figure", "Fig.",
                    "Eq.", "Section", "Kim", "et al.", "and", "2018", "2018a", "[Kim18]", "é", "\u{202E}",
                ]),
                0..40,
            ),
        ) {
            let s: String = words.concat();
            let refs = vec![
                reference(1, "[1]", "Kim, B. 2018. A."),
                reference(2, "[Kim18]", "Kim, B. 2018a. B."),
                reference(3, "[3]", "Lee, C. 2019. C."),
            ];
            let mut doc = doc_with(&s, refs);
            doc.figures.push(figure("1"));
            link(&mut doc);
            let allowed: Vec<Vec<u8>> = ["bib-1", "bib-2", "bib-3", "fig-1"]
                .iter()
                .map(|t| t.as_bytes().to_vec())
                .collect();
            let mut joined = Vec::new();
            for i in paragraph(&doc) {
                match i {
                    Inline::Text { text, .. } => joined.extend_from_slice(text),
                    Inline::Link { text, target } => {
                        prop_assert!(allowed.contains(&target.as_bytes().to_vec()));
                        joined.extend_from_slice(text);
                    }
                    Inline::Math(_) | Inline::FootnoteRef { .. } => {}
                }
            }
            prop_assert_eq!(joined, s.into_bytes());
        }
    }
}

#[test]
fn 空の数字の列は数にしない() {
    assert_eq!(parse_u64(b""), None);
    assert_eq!(parse_u64(b"12"), Some(12));
    assert_eq!(parse_u64(b"1234567890"), None);
}

#[test]
fn 姓は大文字で始まる文字と_ハイフンと_アポストロフィの続きにする() {
    assert_eq!(name_len(b"Kim et al."), 3);
    assert_eq!(name_len("Müller, 2018".as_bytes()), "Müller".len());
    assert_eq!(name_len(b"O'Neil-Smith (2019)"), 12);
    assert_eq!(name_len(b"kim"), 0);
    assert_eq!(name_len("“Kim".as_bytes()), 0);
    // UTF-8 として読めないバイトの手前で止める。
    assert_eq!(name_len(b"Kim\xff"), 3);
    assert_eq!(name_len(b""), 0);
}

/// ラベルのない参考文献の項目の列（ラベルを作る前）。
fn unlabeled(bodies: &[&str]) -> Vec<Reference> {
    bodies
        .iter()
        .enumerate()
        .map(|(k, b)| reference(k + 1, "", b))
        .collect()
}

fn labels(refs: &[Reference]) -> Vec<String> {
    refs.iter()
        .map(|r| String::from_utf8(r.label.clone()).expect("UTF-8"))
        .collect()
}

// LLaMA（arXiv 2302.13971v1）の参考文献の書式（ACL、著者は名を先に書き、年は著者の後ろ）を写す。
// 本文に引用のある項目とない項目が混ざっても、どの項目も著者と年の同じ形のラベルにする（issue #85）。
#[test]
fn ラベルのない一覧ではすべての項目を著者と年の同じ形のラベルにする() {
    let mut refs = unlabeled(&[
        "Claude E Shannon. 1948. A mathematical theory of communication. The Bell system technical journal, 27(3):379–423.",
        "Claude E Shannon. 1951. Prediction and entropy of printed english. Bell system technical journal, 30(1):50–64.",
        "Noam Shazeer. 2020. Glu variants improve transformer. arXiv preprint arXiv:2002.05202.",
        "Emily Sheng, Kai-Wei Chang, Premkumar Natarajan, and Nanyun Peng. 2019. The woman worked as a babysitter.",
        "Biao Zhang and Rico Sennrich. 2019. Root mean square layer normalization.",
        "A. M. Turing. 1950. Computing Machinery and Intelligence. [Oxford University Press, Mind Association].",
        "Tom B. Brown, Benjamin Mann, Nick Ryder, et al. 2020. Language models are few-shot learners.",
    ]);
    label_unlabeled(&mut refs);
    assert_eq!(
        labels(&refs),
        vec![
            "[Shannon, 1948]",
            "[Shannon, 1951]",
            "[Shazeer, 2020]",
            "[Sheng et al., 2019]",
            "[Zhang and Sennrich, 2019]",
            "[Turing, 1950]",
            "[Brown et al., 2020]",
        ]
    );
    // 作ったラベルは、刷られたラベルと分けて示す（HTML の `reference-hanging`）。
    assert!(refs.iter().all(|r| r.label_generated));
}

// fixtures/tex/refs-authoryear.tex の書式（姓を先に書く）。同じ姓と年の項目は同じラベルになる。
#[test]
fn 姓を先に書く書式でも著者の数を数えてラベルにする() {
    let mut refs = unlabeled(&[
        "Kim, B., Azevedo, V. C., and Thuerey, N. 2018. Deep fluids.",
        "Lee, J. and Park, A. 2019. Another title.",
        "Park, A. 2020a. The first paper of the year.",
        "Chen, X. 2021. A paper by one Chen.",
        "Chen, Y. 2021. A paper by another Chen.",
        "Smith, J. & Jones, K. (2017). Ampersand.",
    ]);
    label_unlabeled(&mut refs);
    assert_eq!(
        labels(&refs),
        vec![
            "[Kim et al., 2018]",
            "[Lee and Park, 2019]",
            "[Park, 2020a]",
            "[Chen, 2021]",
            "[Chen, 2021]",
            "[Smith and Jones, 2017]",
        ]
    );
}

#[test]
fn 姓か年の取れない項目が_1_つでもあれば一覧のすべてを順番のラベルにする() {
    let mut refs = unlabeled(&[
        "Claude E Shannon. 1948. A mathematical theory of communication.",
        "Anonymous web page without a year.",
        "Noam Shazeer. 2020. Glu variants improve transformer.",
    ]);
    label_unlabeled(&mut refs);
    assert_eq!(labels(&refs), vec!["[1]", "[2]", "[3]"]);
    assert!(refs.iter().all(|r| r.label_generated));
}

#[test]
fn 刷られたラベルのある一覧のラベルは変えない() {
    let mut refs = vec![
        reference(1, "[1]", "Claude E Shannon. 1948. A mathematical theory."),
        reference(2, "[2]", "Noam Shazeer. 2020. Glu variants."),
    ];
    label_unlabeled(&mut refs);
    assert_eq!(labels(&refs), vec!["[1]", "[2]"]);
    assert!(refs.iter().all(|r| !r.label_generated));
}

// ACL の書式の著者が 1 人の項目は、最初の `,` が誌名の後ろにある。文の終わりで切らないと姓が取れず、
// 本文の `(Shannon, 1948)` や `Shazeer (2020)` がリンクにならなかった（issue #85）。
#[test]
fn 著者が_1_人の_acl_の書式の項目も本文の著者と年の引用からリンクにする() {
    let refs = unlabeled(&[
        "Claude E Shannon. 1948. A mathematical theory of communication. The Bell system technical journal, 27(3):379–423.",
        "Noam Shazeer. 2020. Glu variants improve transformer. arXiv preprint arXiv:2002.05202.",
        "A. M. Turing. 1950. Computing Machinery and Intelligence. [Oxford University Press, Mind Association].",
    ]);
    let mut doc = doc_with("(Shannon, 1948), Shazeer (2020) and Turing (1950).", refs);
    link(&mut doc);
    let b = |n: &str| id(IdKind::Bib, n);
    assert_eq!(
        paragraph(&doc),
        &vec![
            text("("),
            link_to("Shannon, 1948", b("1")),
            text("), "),
            link_to("Shazeer (2020)", b("2")),
            text(" and "),
            link_to("Turing (1950)", b("3")),
            text("."),
        ]
    );
}

// `J.-Y. Zhu` のようなハイフンでつないだイニシャルの後ろの `. ` は文の終わりとみなさない。
// 文の終わりとみなすと最初の著者の姓が取れず、本文の `Zhu et al. (2017)` がリンクにならず、一覧のすべてが順番のラベルになる。
#[test]
fn ハイフンでつないだイニシャルの後ろでは文の終わりとみなさない() {
    let body = b"J.-Y. Zhu, T. Park, P. Isola, and A. A. Efros. Unpaired image translation. In ICCV, 2017.";
    assert_eq!(first_surname(body), Some(b"Zhu".to_vec()));
    let mut refs = unlabeled(&[
        "J.-Y. Zhu, T. Park, P. Isola, and A. A. Efros. Unpaired image translation. In ICCV, 2017.",
        "M.-H. Yang and N. Ahuja. Face detection. In CVPR, 2000.",
    ]);
    label_unlabeled(&mut refs);
    assert_eq!(
        labels(&refs),
        vec!["[Zhu et al., 2017]", "[Yang and Ahuja, 2000]"]
    );
}

// 名を先に書き、著者を `&` で区切る項目でも、最初の著者の姓を `&` の前で取る。
// `&` で切らないと 2 人目の姓を最初の姓と読み、`[Jones and Jones, 2020]` になっていた（PR #89 のレビュー）。
#[test]
fn 名を先に書き_and_記号で区切る項目でも最初の著者の姓を取る() {
    assert_eq!(
        first_surname(b"John Smith & Jane Jones. 2020. A title."),
        Some(b"Smith".to_vec())
    );
    let mut refs = unlabeled(&["John Smith & Jane Jones. 2020. A title."]);
    label_unlabeled(&mut refs);
    assert_eq!(labels(&refs), vec!["[Smith and Jones, 2020]"]);
}
