// 題名の脚注と本文の脚注の分け方、脚注の ID、右肩の記号から脚注へのリンク（設計書 7 章「脚注」）。

use super::*;
use crate::types::{ExcludedCounts, Footnote, Heading, Section};

fn text(s: &str) -> Inline {
    Inline::Text {
        text: s.as_bytes().to_vec(),
        bold: false,
        italic: false,
    }
}

fn mark(label: &str, page: usize) -> Inline {
    Inline::FootnoteRef {
        label: label.as_bytes().to_vec(),
        page,
        target: None,
    }
}

fn note(label: &str, page: usize, body: &str) -> Footnote {
    Footnote {
        id: Id::numbered(IdKind::Footnote, b"", 99),
        label: label.as_bytes().to_vec(),
        page,
        body: vec![text(body)],
    }
}

fn doc(sections: Vec<Section>, footnotes: Vec<Footnote>) -> Document {
    Document {
        title: b"Title".to_vec(),
        authors: Vec::new(),
        author_rows: Vec::new(),
        title_notes: Vec::new(),
        abstract_blocks: Vec::new(),
        sections,
        math: Vec::new(),
        figures: Vec::new(),
        tables: Vec::new(),
        references: Vec::new(),
        footnotes,
        glyph_count: 0,
        excluded: ExcludedCounts::default(),
    }
}

fn section(number: &str, blocks: Vec<Block>) -> Section {
    Section {
        heading: Some(Heading {
            level: 1,
            number: Some(number.as_bytes().to_vec()),
            text: b"Heading".to_vec(),
            id: Id::new(IdKind::Section, number.as_bytes()).expect("ID"),
        }),
        blocks,
    }
}

fn untitled(blocks: Vec<Block>) -> Section {
    Section {
        heading: None,
        blocks,
    }
}

fn targets(d: &Document) -> Vec<Option<String>> {
    d.sections
        .iter()
        .flat_map(|s| s.blocks.iter())
        .filter_map(|b| match b {
            Block::Paragraph(v) => Some(v),
            _ => None,
        })
        .flatten()
        .filter_map(|i| match i {
            Inline::FootnoteRef { target, .. } => Some(
                target
                    .as_ref()
                    .map(|t| String::from_utf8_lossy(t.as_bytes()).into_owned()),
            ),
            _ => None,
        })
        .collect()
}

fn ids(d: &Document) -> Vec<String> {
    d.footnotes
        .iter()
        .map(|f| String::from_utf8_lossy(f.id.as_bytes()).into_owned())
        .collect()
}

#[test]
fn 一ページ目の本文から指されない脚注を題名の脚注にし本文の節から外す() {
    let mut d = doc(
        vec![
            untitled(vec![Block::Footnotes(vec![0, 1])]),
            section(
                "1",
                vec![
                    Block::Paragraph(vec![text("A word"), mark("1", 0), text(".")]),
                    Block::Footnotes(vec![2, 3]),
                ],
            ),
        ],
        vec![
            note("∗", 0, "Equal contribution."),
            note("", 0, "A conference."),
            note("1", 0, "A body note on the first page."),
            note("†", 0, "Work done elsewhere."),
        ],
    );
    link(&mut d, true);
    assert_eq!(d.title_notes, vec![0, 1, 3]);
    // 題名の脚注だけの見出しのない節は除き、本文の脚注の囲みには本文から指される脚注だけを残す。
    assert_eq!(d.sections.len(), 1);
    assert_eq!(
        d.sections[0].blocks.get(1),
        Some(&Block::Footnotes(vec![2]))
    );
    // ID は題名の脚注、本文の脚注の順に 1 から付ける。
    assert_eq!(ids(&d), vec!["fn-1", "fn-2", "fn-4", "fn-3"]);
    assert_eq!(targets(&d), vec![Some("fn-4".to_string())]);
}

#[test]
fn 題名が決まらない文書では一ページ目の脚注も本文の脚注にする() {
    let mut d = doc(
        vec![untitled(vec![Block::Footnotes(vec![0])])],
        vec![note("∗", 0, "A note.")],
    );
    link(&mut d, false);
    assert!(d.title_notes.is_empty());
    assert_eq!(d.sections[0].blocks, vec![Block::Footnotes(vec![0])]);
}

#[test]
fn 右肩の記号は同じページか次のページの同じ記号の本文の脚注を指しなければリンクにしない() {
    let mut d = doc(
        vec![section(
            "1",
            vec![
                Block::Paragraph(vec![
                    text("a"),
                    mark("∗", 2),
                    text("b"),
                    mark("∗", 4),
                    text("c"),
                    mark("2", 3),
                    text("d"),
                    mark("2", 1),
                ]),
                Block::Footnotes(vec![0, 1, 2]),
            ],
        )],
        vec![
            note("∗", 2, "On page 3."),
            note("∗", 5, "On page 6."),
            note("2", 4, "On page 5."),
        ],
    );
    link(&mut d, true);
    assert_eq!(
        targets(&d),
        vec![
            Some("fn-1".to_string()),
            Some("fn-2".to_string()),
            Some("fn-3".to_string()),
            None,
        ]
    );
}
