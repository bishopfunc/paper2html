// 見出しの候補と深さ、題名、著者、概要、節の ID（設計書 7 章「目次と見出し」、14 章「見出しと目次」）。

use super::*;
use crate::test_flow::{self, BOLD, Doc, REGULAR};
use crate::types::PT;

/// 1 段のページに、上から順にブロックを置く。各ブロックは `(フォントサイズ pt, Font, 文字列)` の 1 行で、
/// [`BODY`] だけは行間 12 pt の 3 行にする。ブロックの間は 30 pt 空け（段の行間の中央値 12 pt の 1.5 倍を超える）、
/// 別の段落にする。
///
/// 先頭には 20 pt の題名を置く。1 ページ目の上半分で最も大きい行は題名になり、見出しの候補にならないため。
fn page_of(blocks: &[(i32, usize, &str)]) -> Input {
    let mut d = Doc::new();
    d.page(400, 900);
    d.styled("Test Paper Title", 50 * PT, 30 * PT, 20 * PT, REGULAR);
    let mut y = 60;
    for &(size, font, text) in blocks {
        let rows = if (size, font, text) == BODY { 3 } else { 1 };
        for _ in 0..rows {
            d.styled(text, 50 * PT, y * PT, size * PT, font);
            y += 12;
        }
        y += 18;
    }
    d.build()
}

/// 見出しの一覧（深さ、番号、文字列）。
fn headings_of(input: &Input) -> Vec<(u8, String, String)> {
    let body = crate::lines::body_font_size(input);
    let blocks = join_wrapped(input, test_flow::blocks(input), body);
    headings_from(input, &blocks, body)
}

fn headings_from(input: &Input, blocks: &[DraftBlock], body: i32) -> Vec<(u8, String, String)> {
    detect(input, blocks, body)
        .into_iter()
        .flatten()
        .map(|h| {
            (
                h.level,
                String::from_utf8(h.number.unwrap_or_default()).unwrap_or_default(),
                String::from_utf8(h.text).unwrap_or_default(),
            )
        })
        .collect()
}

const BODY: (i32, usize, &str) = (10, REGULAR, "Body text of the paper follows here");

fn h(level: u8, number: &str, text: &str) -> (u8, String, String) {
    (level, number.to_string(), text.to_string())
}

#[test]
fn 番号のある見出しは番号の深さを見出しの深さにする() {
    let input = page_of(&[
        (14, BOLD, "1 Introduction"),
        BODY,
        (12, BOLD, "1.1 Setting"),
        BODY,
        (10, BOLD, "1.1.1 Details"),
        BODY,
        (14, BOLD, "2. Method"),
        BODY,
        BODY,
        BODY,
    ]);
    assert_eq!(
        headings_of(&input),
        vec![
            h(1, "1", "Introduction"),
            h(2, "1.1", "Setting"),
            h(3, "1.1.1", "Details"),
            h(1, "2", "Method"),
        ]
    );
}

#[test]
fn ローマ数字の見出しを深さ_1_にする() {
    let input = page_of(&[(12, BOLD, "IV. EXPERIMENTS"), BODY, BODY]);
    assert_eq!(headings_of(&input), vec![h(1, "IV", "EXPERIMENTS")]);
}

#[test]
fn 参考文献の後ろの英字の番号を付録の見出しにする() {
    let input = page_of(&[
        (14, BOLD, "1 Before References"),
        BODY,
        // 参考文献より前の英字は付録の番号として読まない。
        (14, BOLD, "A Before References"),
        BODY,
        (14, BOLD, "References"),
        BODY,
        (14, BOLD, "A Proofs"),
        BODY,
        (12, BOLD, "A.1 Lemma"),
        BODY,
        BODY,
    ]);
    assert_eq!(
        headings_of(&input),
        vec![
            h(1, "1", "Before References"),
            h(1, "", "A Before References"),
            h(1, "", "References"),
            h(1, "A", "Proofs"),
            h(2, "A.1", "Lemma"),
        ]
    );
}

#[test]
fn 参考文献より前でも付録の表題の後ろの英字の番号を付録の見出しにする() {
    // Nemotron-Cascade（arXiv 2512.13607v2）は、付録の後ろに参考文献がある。
    let input = page_of(&[
        (14, BOLD, "1 Introduction"),
        BODY,
        (14, BOLD, "Appendix"),
        BODY,
        (14, BOLD, "A. Proofs"),
        BODY,
        (12, BOLD, "A.1. Lemma"),
        BODY,
        BODY,
    ]);
    assert_eq!(
        headings_of(&input)[1..],
        [
            h(1, "", "Appendix"),
            h(1, "A", "Proofs"),
            h(2, "A.1", "Lemma"),
        ]
    );
}

#[test]
fn 本文より_1_pt_以上小さい太字の行は番号のない見出しにしない() {
    let input = page_of(&[
        (14, BOLD, "1 Introduction"),
        BODY,
        (8, BOLD, "Contest Name"),
        BODY,
        (10, BOLD, "Setup"),
        BODY,
    ]);
    assert_eq!(
        headings_of(&input),
        vec![h(1, "1", "Introduction"), h(2, "", "Setup")]
    );
}

#[test]
fn 本文と同じフォントサイズで太字でない番号つきの箇条書きは見出しにしない() {
    let input = page_of(&[
        (14, BOLD, "1 Introduction"),
        BODY,
        (10, REGULAR, "1. First item of a list"),
        BODY,
        BODY,
    ]);
    assert_eq!(headings_of(&input), vec![h(1, "1", "Introduction")]);
}

#[test]
fn 本文より小さい番号つきの脚注は見出しにしない() {
    let input = page_of(&[
        BODY,
        (8, REGULAR, "1 This footnote must not be a heading"),
        BODY,
        BODY,
    ]);
    assert_eq!(headings_of(&input), vec![]);
}

#[test]
fn 番号が直前の見出しの番号から飛んで戻る見出しは除く() {
    let input = page_of(&[
        (14, BOLD, "3 Method"),
        BODY,
        (14, BOLD, "4 Results"),
        BODY,
        (14, BOLD, "2 Stray"),
        BODY,
        BODY,
    ]);
    assert_eq!(
        headings_of(&input),
        vec![h(1, "3", "Method"), h(1, "4", "Results")]
    );
}

#[test]
fn 文末記号で終わる行と次のブロックが段落でない行は見出しにしない() {
    let input = page_of(&[
        (14, BOLD, "A large sentence."),
        BODY,
        (14, BOLD, "Last line"),
    ]);
    assert_eq!(headings_of(&input), vec![]);
}

#[test]
fn 疑問符で終わる行は番号のある見出しだけを見出しにする() {
    let input = page_of(&[
        (12, BOLD, "6.1 How well can it work?"),
        BODY,
        (12, BOLD, "Why does it work?"),
        BODY,
        BODY,
    ]);
    assert_eq!(
        headings_of(&input),
        vec![h(2, "6.1", "How well can it work?")]
    );
}

#[test]
fn 番号のある見出しは次のブロックが表か図でも見出しにする() {
    let input = page_of(&[
        (14, BOLD, "1 Introduction"),
        BODY,
        (14, BOLD, "2 Tables Only"),
        (14, BOLD, "Not Numbered"),
        BODY,
        BODY,
    ]);
    let body = crate::lines::body_font_size(&input);
    let mut blocks = test_flow::blocks(&input);
    // `2 Tables Only` と `Not Numbered` の後ろに表と図を差し込む（どちらも次のブロックが段落でない）。
    let at = |blocks: &[DraftBlock], text: &str| {
        test_flow::block_texts(&input, blocks)
            .iter()
            .position(|t| t == text)
            .unwrap_or(usize::MAX)
    };
    let k = at(&blocks, "2 Tables Only");
    blocks.insert(k + 1, DraftBlock::Table(0));
    let k = at(&blocks, "Not Numbered");
    blocks.insert(k + 1, DraftBlock::Figure(0));
    assert_eq!(
        headings_from(&input, &blocks, body),
        vec![h(1, "1", "Introduction"), h(1, "2", "Tables Only")]
    );
}

/// 番号のある 12 pt の太字の見出しを 2 行に折り返したページ。2 行目の左端は `left` pt、行間は 14 pt。
fn wrapped_heading_page(left: i32, second: &str) -> Input {
    let mut d = Doc::new();
    d.page(400, 900);
    d.styled("Test Paper Title", 50 * PT, 30 * PT, 20 * PT, REGULAR);
    for k in 0..3 {
        d.styled(BODY.2, 50 * PT, (60 + 12 * k) * PT, 10 * PT, REGULAR);
    }
    // `3.6 ` の 4 文字ぶん（1 文字 6 pt）右から見出しの文字列が始まる。
    d.styled(
        "3.6 Massive Multitask Language",
        50 * PT,
        120 * PT,
        12 * PT,
        BOLD,
    );
    d.styled(second, left * PT, 134 * PT, 12 * PT, BOLD);
    for k in 0..3 {
        d.styled(BODY.2, 50 * PT, (160 + 12 * k) * PT, 10 * PT, REGULAR);
    }
    d.build()
}

#[test]
fn 番号の後ろの文字にそろえて折り返した見出しの_2_行目を_1_つの見出しにつなぐ() {
    let input = wrapped_heading_page(74, "Understanding");
    assert_eq!(
        headings_of(&input),
        vec![h(2, "3.6", "Massive Multitask Language Understanding")]
    );
}

#[test]
fn 番号の後ろの文字にそろわない次の行は見出しにつながない() {
    // 2 行目が番号の左端（50 pt）から始まるなら、手順 8 で 1 つの段落になるので、ここではもっと右に置いて確かめる。
    let input = wrapped_heading_page(110, "Understanding");
    let found = headings_of(&input);
    assert!(
        found
            .iter()
            .all(|(_, _, t)| t != "Massive Multitask Language Understanding"),
        "{found:?}"
    );
}

#[test]
fn 番号のない見出しは番号のある見出しと同じ書式ならその深さにする() {
    let input = page_of(&[
        (14, BOLD, "1 Introduction"),
        BODY,
        (12, BOLD, "1.1 Setting"),
        BODY,
        (12, BOLD, "Related Work"),
        BODY,
        (14, BOLD, "Conclusion"),
        BODY,
        BODY,
    ]);
    let got = headings_of(&input);
    assert_eq!(got[2], h(2, "", "Related Work"));
    assert_eq!(got[3], h(1, "", "Conclusion"));
}

#[test]
fn 番号のある見出しにない書式はフォントサイズの大きい順の順位で深さを決める() {
    let input = page_of(&[
        (16, REGULAR, "Big Heading"),
        BODY,
        (12, BOLD, "Medium Heading"),
        BODY,
        (12, REGULAR, "Medium Plain"),
        BODY,
        BODY,
    ]);
    let got: Vec<u8> = headings_of(&input).into_iter().map(|h| h.0).collect();
    assert_eq!(got, vec![1, 2, 3]);
}

#[test]
fn 名前の一覧の見出しは大文字小文字を区別せずに見つけて名前を付ける() {
    let input = page_of(&[(10, REGULAR, "REFERENCES"), BODY, BODY]);
    let blocks = test_flow::blocks(&input);
    let found = detect(&input, &blocks, 10 * PT);
    // found[0] は page_of が置いた題名。
    assert_eq!(
        found[1].as_ref().and_then(|h| h.name.clone()),
        Some(b"references".to_vec())
    );
}

#[test]
fn 行頭がメタ情報の札の太字のブロックは見出しにしない() {
    // Abstract の見出し（名前の一覧）の後ろでは、題名から最初の見出しまでの除き方が当たらない。
    let input = page_of(&[
        (10, BOLD, "Abstract"),
        BODY,
        (10, BOLD, "CCS Concepts Computing methodologies"),
        BODY,
        (10, BOLD, "Keywords line drawings"),
        BODY,
        (14, BOLD, "1 Introduction"),
        BODY,
    ]);
    assert_eq!(
        headings_of(&input),
        vec![h(2, "", "Abstract"), h(1, "1", "Introduction")]
    );
}

#[test]
fn 太字の句で始まり点で終わる段落の先頭は見出しにしない() {
    // 太字の字形が半分を超え、`\\paragraph` の確かめがなければ太字の見出しの候補になる行。
    let mut d = Doc::new();
    d.page(400, 900);
    d.styled("Experimental Setup.", 50 * PT, 60 * PT, 10 * PT, BOLD);
    d.styled("We", 150 * PT, 60 * PT, 10 * PT, REGULAR);
    d.text("Body text follows", 50, 90);
    let input = d.build();
    assert_eq!(headings_of(&input), vec![]);
}

#[test]
fn 番号だけが太字の見出しは見出しにする() {
    let mut d = Doc::new();
    d.page(400, 900);
    d.styled("Test Paper Title", 50 * PT, 30 * PT, 20 * PT, REGULAR);
    d.styled("3.", 50 * PT, 60 * PT, 14 * PT, BOLD);
    d.styled("Method", 75 * PT, 60 * PT, 14 * PT, REGULAR);
    d.text("Body text follows", 50, 90);
    let input = d.build();
    assert_eq!(headings_of(&input), vec![h(1, "3", "Method")]);
}

#[test]
fn 参考文献の後ろの_i_は付録の番号として読む() {
    let input = page_of(&[
        (12, BOLD, "I. INTRODUCTION"),
        BODY,
        (12, BOLD, "II. METHOD"),
        BODY,
        (12, BOLD, "References"),
        BODY,
        (12, BOLD, "I. Proofs"),
        BODY,
        BODY,
    ]);
    let got = headings_of(&input);
    assert_eq!(got.last(), Some(&h(1, "I", "Proofs")));
}

/// 1 ページ目の題名、著者、概要と本文の見出し（A4）。
fn title_page(with_abstract_heading: bool) -> Input {
    let mut d = Doc::new();
    d.page(595, 842);
    d.styled("A Title Long Enough", 150 * PT, 80 * PT, 17 * PT, REGULAR);
    d.styled("To Wrap Twice", 200 * PT, 100 * PT, 17 * PT, REGULAR);
    d.styled("Alice Example", 230 * PT, 140 * PT, 12 * PT, REGULAR);
    d.styled("Example University", 220 * PT, 156 * PT, 10 * PT, REGULAR);
    let mut y = 200;
    if with_abstract_heading {
        d.styled("Abstract", 270 * PT, y * PT, 10 * PT, BOLD);
        y += 20;
    }
    d.styled(
        "This abstract has two lines",
        100 * PT,
        y * PT,
        9 * PT,
        REGULAR,
    );
    d.styled("of smaller text", 100 * PT, (y + 11) * PT, 9 * PT, REGULAR);
    d.styled("1 Introduction", 50 * PT, (y + 50) * PT, 14 * PT, BOLD);
    for r in 0..3 {
        d.text("Body text of the paper follows", 50, y + 70 + r * 12);
    }
    d.build()
}

fn front_of(input: &Input) -> (FrontMatter, Vec<String>) {
    let blocks = test_flow::blocks(input);
    let body = crate::lines::body_font_size(input);
    let found = detect(input, &blocks, body);
    (
        front_matter(input, &blocks, &found, body),
        test_flow::block_texts(input, &blocks),
    )
}

fn texts_at(texts: &[String], at: &[usize]) -> Vec<String> {
    at.iter().map(|&i| texts[i].clone()).collect()
}

#[test]
fn 題名と著者と概要の見出しと概要を見つける() {
    let input = title_page(true);
    let (fm, texts) = front_of(&input);
    assert_eq!(
        texts_at(&texts, &fm.title),
        vec!["A Title Long Enough", "To Wrap Twice"]
    );
    assert_eq!(
        texts_at(&texts, &fm.authors),
        vec!["Alice Example", "Example University"]
    );
    assert_eq!(
        fm.abstract_heading.map(|i| texts[i].clone()),
        Some("Abstract".to_string())
    );
    assert_eq!(
        texts_at(&texts, &fm.abstract_blocks),
        vec!["This abstract has two lines of smaller text"]
    );
}

#[test]
fn 概要の見出しがなければ最初の番号つきの見出しの直前の段落を概要にする() {
    let input = title_page(false);
    let (fm, texts) = front_of(&input);
    assert_eq!(fm.abstract_heading, None);
    assert_eq!(
        texts_at(&texts, &fm.abstract_blocks),
        vec!["This abstract has two lines of smaller text"]
    );
    assert_eq!(
        texts_at(&texts, &fm.authors),
        vec!["Alice Example", "Example University"]
    );
}

#[test]
fn 概要のない論文では最初の見出しの直前の本文より大きい著者を概要にせず著者にする() {
    // 標準の article の 1 段組みで概要のない論文（tables.tex）：17 pt の題名、12 pt の著者、番号つきの見出し、10 pt の本文。
    let mut d = Doc::new();
    d.page(595, 842);
    d.styled(
        "Tables for the Fixture",
        180 * PT,
        80 * PT,
        17 * PT,
        REGULAR,
    );
    d.styled("Alice Example", 250 * PT, 110 * PT, 12 * PT, REGULAR);
    d.styled("1 Results", 50 * PT, 150 * PT, 14 * PT, BOLD);
    for r in 0..3 {
        d.text("Body text of the paper follows", 50, 170 + r * 12);
    }
    let input = d.build();
    let (fm, texts) = front_of(&input);
    assert_eq!(fm.abstract_blocks, Vec::<usize>::new());
    assert_eq!(texts_at(&texts, &fm.authors), vec!["Alice Example"]);
}

/// 1 ページ目に、上から順にブロックを置く（A4）。各ブロックは `(フォントサイズ pt, 左端 pt, 行の列)` で、
/// 行間はフォントサイズの 1.2 倍、ブロックの間は 30 pt 空ける。1 文字の幅はフォントサイズの半分なので、
/// 左端と文字数が同じ行は右端もそろう。
///
/// 先頭に 17 pt の題名を、末尾に `1 Introduction` と本文の 3 つの段落を置く。
/// 本文の字形を最も多くし、本文のフォントサイズを 10 pt にするため。
fn front_page(blocks: &[(i32, i32, &[&str])]) -> Input {
    let mut d = Doc::new();
    d.page(595, 842);
    d.styled("A Paper Title", 150 * PT, 60 * PT, 17 * PT, REGULAR);
    let mut y = 100 * PT;
    for &(size, x, rows) in blocks {
        for row in rows {
            d.styled(row, x * PT, y, size * PT, REGULAR);
            y += size * PT * 6 / 5;
        }
        y += 30 * PT;
    }
    d.styled("1 Introduction", 50 * PT, y, 14 * PT, BOLD);
    y += 20 * PT;
    for _ in 0..3 {
        for _ in 0..4 {
            d.styled(
                "Body text of the paper follows here and goes on",
                50 * PT,
                y,
                10 * PT,
                REGULAR,
            );
            y += 12 * PT;
        }
        y += 18 * PT;
    }
    d.build()
}

/// 本文より小さい 9 pt の、右端のそろう 4 行の概要（最後の行は短い）。
const ABSTRACT_ROWS: &[&str] = &[
    "Abstract text starts here and runs",
    "on in a justified block of lines in",
    "a smaller font than the body text.",
    "It ends here.",
];

#[test]
fn 概要の見出しがなく概要と最初の見出しの間にほかのブロックがあっても著者に入れない() {
    let input = front_page(&[
        (12, 230, &["Alice Example"]),
        (9, 50, ABSTRACT_ROWS),
        (9, 50, &["CCS Concepts: Computing methodologies."]),
        (
            8,
            50,
            &[
                "Permission to make copies of this",
                "work is granted for the fixture and",
                "for nothing else at all in the end.",
            ],
        ),
    ]);
    let (fm, texts) = front_of(&input);
    assert_eq!(fm.abstract_heading, None);
    assert_eq!(texts_at(&texts, &fm.authors), vec!["Alice Example"]);
    assert_eq!(
        texts_at(&texts, &fm.abstract_blocks),
        vec![ABSTRACT_ROWS.join(" ")]
    );
}

#[test]
fn 段落らしいブロックは右端がそろう_3_行以上の本文以下のフォントサイズのブロックに限る() {
    let input = front_page(&[
        // 本文より大きい、中央にそろえた 4 行の著者。
        (
            12,
            200,
            &[
                "Alice Example",
                "Example University",
                "Bob Example",
                "Sample Lab",
            ],
        ),
        // 3 行あるが、右端がそろわない。
        (
            9,
            50,
            &["A short line", "then a much longer line of text", "end"],
        ),
        // 右端はそろうが、2 行しかない。
        (
            9,
            50,
            &["Two lines of equal width", "Two lines of equal width"],
        ),
        // 右端はそろい 3 行あるが、本文より大きい。
        (
            12,
            50,
            &["Three wide lines here", "Three wide lines here", "end"],
        ),
        (9, 50, ABSTRACT_ROWS),
    ]);
    let blocks = test_flow::blocks(&input);
    let body = crate::lines::body_font_size(&input);
    let texts = test_flow::block_texts(&input, &blocks);
    let like: Vec<&str> = (0..blocks.len())
        .filter(|&i| body_like(&input, &blocks, i, body))
        .map(|i| texts[i].as_str())
        .collect();
    // 本文の段落（4 行で右端がそろう）も段落らしいブロックに当たる。
    let body_text = ["Body text of the paper follows here and goes on"; 4].join(" ");
    let abstract_text = ABSTRACT_ROWS.join(" ");
    assert_eq!(
        like,
        vec![
            abstract_text.as_str(),
            body_text.as_str(),
            body_text.as_str(),
            body_text.as_str()
        ]
    );
    let found = detect(&input, &blocks, body);
    let fm = front_matter(&input, &blocks, &found, body);
    assert_eq!(
        texts_at(&texts, &fm.abstract_blocks),
        vec![abstract_text.clone()]
    );
    // 題名から概要の手前までのブロックは、どれも段落らしくないので、すべて著者になる。
    let after_title = fm.title.last().map_or(0, |&t| t + 1);
    let start = fm.abstract_blocks.first().copied().unwrap_or(0);
    assert_eq!(fm.authors, (after_title..start).collect::<Vec<_>>());
}

#[test]
fn 概要は行頭がメタ情報の札のブロックの手前で止める() {
    for label in [
        "Index Terms: front matter, authors",
        "KEYWORDS: front matter, authors",
    ] {
        let input = front_page(&[
            (12, 230, &["Alice Example"]),
            (9, 50, ABSTRACT_ROWS),
            // 概要と同じフォントサイズで続く、札で始まらないブロックは概要に入れる。
            (9, 50, &["A second abstract paragraph."]),
            (9, 50, &[label]),
            (9, 50, &["A note after the label."]),
        ]);
        let (fm, texts) = front_of(&input);
        assert_eq!(texts_at(&texts, &fm.authors), vec!["Alice Example"]);
        assert_eq!(
            texts_at(&texts, &fm.abstract_blocks),
            vec![
                ABSTRACT_ROWS.join(" "),
                "A second abstract paragraph.".to_string()
            ],
            "{label}"
        );
    }
}

#[test]
fn 段落らしいブロックの後ろに見出しがなければ本文を概要に入れない() {
    // 題名と著者の後ろに、見出しのない両端揃えの本文の段落が 2 ページ続く文書（メモなど）。
    let mut d = Doc::new();
    d.page(595, 842);
    d.styled("A Memo Title", 150 * PT, 60 * PT, 17 * PT, REGULAR);
    d.styled("Alice Example", 230 * PT, 90 * PT, 10 * PT, REGULAR);
    let row = "Body text of the memo follows here and goes on";
    let mut y = 130;
    for _ in 0..3 {
        for r in 0..4 {
            // 最後の行だけ短くし、両端揃えの段落にする。
            d.text(if r == 3 { "and ends." } else { row }, 50, y);
            y += 12;
        }
        y += 18;
    }
    d.page(595, 842);
    let mut y = 60;
    for _ in 0..3 {
        for _ in 0..4 {
            d.text(row, 50, y);
            y += 12;
        }
        y += 18;
    }
    let input = d.build();
    let (fm, texts) = front_of(&input);
    assert_eq!(texts_at(&texts, &fm.title), vec!["A Memo Title"]);
    assert_eq!(fm.abstract_heading, None);
    assert_eq!(texts_at(&texts, &fm.abstract_blocks), Vec::<String>::new());
    // 著者は、段落らしい最初のブロックの手前で止める。
    assert_eq!(texts_at(&texts, &fm.authors), vec!["Alice Example"]);
}

#[test]
fn 番号の形で始まる題名は見出しの番号の並びに数えない() {
    let mut d = Doc::new();
    d.page(595, 842);
    d.styled("100 Years of Tests", 150 * PT, 80 * PT, 17 * PT, REGULAR);
    d.styled("Alice Example", 230 * PT, 120 * PT, 12 * PT, REGULAR);
    d.styled("1 Introduction", 50 * PT, 200 * PT, 14 * PT, BOLD);
    for r in 0..3 {
        d.text("Body text of the paper follows", 50, 220 + r * 12);
    }
    let input = d.build();
    assert_eq!(headings_of(&input), vec![h(1, "1", "Introduction")]);
}

#[test]
fn 題名と著者の書式は番号のない見出しの深さの順位に入れない() {
    let mut d = Doc::new();
    d.page(595, 842);
    d.styled("A Paper Title", 150 * PT, 80 * PT, 17 * PT, REGULAR);
    d.styled("Alice Example", 230 * PT, 120 * PT, 12 * PT, REGULAR);
    d.styled("Abstract", 270 * PT, 160 * PT, 10 * PT, BOLD);
    d.styled("A short abstract", 100 * PT, 180 * PT, 9 * PT, REGULAR);
    d.styled("Introduction", 50 * PT, 220 * PT, 14 * PT, BOLD);
    for r in 0..3 {
        d.text("Body text of the paper follows", 50, 240 + r * 12);
    }
    d.styled("Setting", 50 * PT, 300 * PT, 12 * PT, BOLD);
    for r in 0..3 {
        d.text("Body text of the paper follows", 50, 320 + r * 12);
    }
    let input = d.build();
    let got: Vec<(u8, String)> = headings_of(&input)
        .into_iter()
        .map(|(l, _, t)| (l, t))
        .collect();
    assert_eq!(
        got,
        vec![
            (3, "Abstract".to_string()),
            (1, "Introduction".to_string()),
            (2, "Setting".to_string())
        ]
    );
}

#[test]
fn 題名と著者の間に図があっても著者を見つける() {
    let input = title_page(true);
    let mut blocks = test_flow::blocks(&input);
    blocks.insert(2, DraftBlock::Figure(0));
    let body = crate::lines::body_font_size(&input);
    let found = detect(&input, &blocks, body);
    let fm = front_matter(&input, &blocks, &found, body);
    let texts = test_flow::block_texts(&input, &blocks);
    assert_eq!(
        texts_at(&texts, &fm.authors),
        vec!["Alice Example", "Example University"]
    );
}

/// 題名の上に、本文より大きい 12 pt の 3 行の注（Attention Is All You Need の許諾の文）を置いた 1 ページ目。
/// 最後の行は中央に寄せ、字下げの条件で 1、2 行目と別のブロックに分かれる。
fn notice_above_title_page() -> Input {
    let mut d = Doc::new();
    d.page(400, 900);
    for (r, (x, s)) in [
        (50, "Permission is hereby granted to reproduce the"),
        (50, "tables and figures in this paper for use in"),
        (150, "scholarly works."),
    ]
    .into_iter()
    .enumerate()
    {
        d.styled(s, x * PT, (60 + 14 * r as i32) * PT, 12 * PT, REGULAR);
    }
    d.styled("Test Paper Title", 50 * PT, 130 * PT, 20 * PT, REGULAR);
    d.styled("1 Introduction", 50 * PT, 200 * PT, 14 * PT, BOLD);
    for r in 0..3 {
        d.text("Body text of the paper follows here", 50, 230 + r * 12);
    }
    d.build()
}

#[test]
fn 題名より上の本文より大きい行は見出しにせず題名より上のブロックにする() {
    let input = notice_above_title_page();
    assert_eq!(headings_of(&input), vec![h(1, "1", "Introduction")]);
    let (fm, texts) = front_of(&input);
    assert_eq!(
        texts_at(&texts, &fm.above_title).join(" "),
        "Permission is hereby granted to reproduce the tables and figures in this paper for use in scholarly works."
    );
    assert_eq!(texts_at(&texts, &fm.title), vec!["Test Paper Title"]);
}

#[test]
fn 題名より前でも下端が題名の上端より下にあるブロックは題名より上のブロックにしない() {
    use crate::types::{Line, LineGroup, Rect};
    let block = |page: usize, y: i32, h: i32| {
        DraftBlock::Lines(LineGroup {
            page,
            lines: vec![Line {
                page,
                glyphs: vec![0],
                bbox: Rect {
                    x: 50 * PT,
                    y: y * PT,
                    w: 100 * PT,
                    h: h * PT,
                },
                baseline: (y + h) * PT,
                size: 10 * PT,
            }],
        })
    };
    // 0：題名より上。1：題名の左右に並ぶ（下端が題名の上端より下）。2：題名（上端 100 pt）。
    let blocks = vec![block(0, 60, 10), block(0, 95, 10), block(0, 100, 20)];
    assert_eq!(above_title_blocks(&blocks, &[2]), vec![0]);
    assert!(above_title_blocks(&blocks, &[]).is_empty());
}

#[test]
fn 本文より_1_pt_以上大きい行がなければ題名を決めない() {
    let mut d = Doc::new();
    d.page(400, 900);
    for r in 0..4 {
        d.text("Body text of the paper follows", 50, 60 + r * 12);
    }
    let input = d.build();
    let (fm, _) = front_of(&input);
    assert_eq!(fm, FrontMatter::default());
}

fn info(number: Option<&str>, name: Option<&str>) -> HeadingInfo {
    HeadingInfo {
        level: 1,
        number: number.map(|n| n.as_bytes().to_vec()),
        text: b"x".to_vec(),
        name: name.map(|n| n.as_bytes().to_vec()),
    }
}

fn ids(list: &[HeadingInfo]) -> Vec<String> {
    let refs: Vec<&HeadingInfo> = list.iter().collect();
    assign_ids(&refs)
        .iter()
        .map(|id| String::from_utf8(id.as_bytes().to_vec()).expect("UTF-8"))
        .collect()
}

#[test]
fn 番号のある見出しの_id_は番号を小文字にして点をハイフンにする() {
    assert_eq!(
        ids(&[info(Some("3.2"), None), info(Some("A.1"), None)]),
        vec!["sec-3-2", "sec-a-1"]
    );
}

#[test]
fn 名前の一覧の見出しの_id_は名前から作る() {
    assert_eq!(
        ids(&[info(None, Some("references"))]),
        vec!["sec-references"]
    );
}

#[test]
fn 番号も名前もない見出しの_id_はそういう見出しの出てきた順の番号にする() {
    assert_eq!(
        ids(&[info(None, None), info(Some("1"), None), info(None, None)]),
        vec!["sec-u-1", "sec-1", "sec-u-2"]
    );
}

#[test]
fn 作れない番号の見出しは番号のない見出しとして数える() {
    assert_eq!(ids(&[info(Some("1-2"), None)]), vec!["sec-u-1"]);
}

#[test]
fn 同じ_id_が先に出ていれば後のものに続く番号を付ける() {
    assert_eq!(
        ids(&[
            info(Some("1"), None),
            info(Some("1"), None),
            info(Some("1"), None)
        ]),
        vec!["sec-1", "sec-1--2", "sec-1--3"]
    );
}
