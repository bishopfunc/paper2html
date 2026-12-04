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
    let blocks = test_flow::blocks(input);
    let body = crate::lines::body_font_size(input);
    detect(input, &blocks, body)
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
