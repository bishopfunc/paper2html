// 刷られた目次を除く条件（設計書 7 章「刷られた目次」、14 章）。

use super::*;
use crate::test_flow::{self, BOLD, Doc, REGULAR, block_texts};
use crate::types::PT;

/// 右端が 350 pt にそろうページ番号 `n` を付けて、目次の項目の行を置く。
fn entry(d: &mut Doc, title: &str, n: &str, y: i32) {
    d.text(title, 50, y);
    d.text(n, 350 - 5 * n.len() as i32, y);
}

fn after(input: &Input) -> (Vec<String>, u64) {
    let body = crate::lines::body_font_size(input);
    let (blocks, removed) = remove(input, test_flow::blocks(input), body);
    (block_texts(input, &blocks), removed)
}

fn page(entries: &[(&str, &str)]) -> Input {
    let mut d = Doc::new();
    d.page(400, 600);
    d.styled("Contents", 50 * PT, 60 * PT, 14 * PT, BOLD);
    for (k, (title, n)) in entries.iter().enumerate() {
        entry(&mut d, title, n, 100 + 14 * k as i32);
    }
    d.styled("1 Introduction", 50 * PT, 300 * PT, 14 * PT, REGULAR);
    d.build()
}

#[test]
fn 目次の見出しと項目の行を除き除いた字形を数える() {
    let input = page(&[
        ("1 Introduction", "3"),
        ("2 Method", "5"),
        ("3 Results", "12"),
    ]);
    let (texts, removed) = after(&input);
    assert_eq!(texts, vec!["1 Introduction"]);
    // Contents が 8 字、項目が 13 + 1、7 + 1、8 + 2 字。
    assert_eq!(removed, 40);
}

#[test]
fn 折り返した項目の_1_行目も除く() {
    let input = page(&[
        ("1 Introduction", "3"),
        ("2 A long title of the section", ""),
        ("on two lines", "5"),
        ("3 Results", "12"),
    ]);
    assert_eq!(after(&input).0, vec!["1 Introduction"]);
}

#[test]
fn 項目の行が_3_本に足りなければ除かない() {
    let input = page(&[("1 Introduction", "3"), ("2 Method", "5")]);
    let (texts, removed) = after(&input);
    assert_eq!(texts[0], "Contents");
    assert_eq!(removed, 0);
}

#[test]
fn ページ番号が減る行は項目にしない() {
    let input = page(&[("1 Apples", "30"), ("2 Pears", "5"), ("3 Plums", "12")]);
    assert_eq!(after(&input).1, 0);
}

#[test]
fn 目次の見出しがなければ番号で終わる行を除かない() {
    let mut d = Doc::new();
    d.page(400, 600);
    d.styled("Scores", 50 * PT, 60 * PT, 14 * PT, BOLD);
    for (k, n) in ["3", "5", "12"].iter().enumerate() {
        entry(&mut d, "Model", n, 100 + 14 * k as i32);
    }
    let input = d.build();
    assert_eq!(after(&input).1, 0);
}

/// 目次の後ろに本文の見出しと、右端がページ番号とそろう年号で終わる行を置く。`next_page` なら次のページに置く。
fn contents_then_body(next_page: bool) -> Input {
    let mut d = Doc::new();
    d.page(400, 600);
    d.styled("Contents", 50 * PT, 60 * PT, 14 * PT, BOLD);
    entry(&mut d, "1 Introduction", "3", 100);
    entry(&mut d, "2 Method", "5", 114);
    entry(&mut d, "3 Results", "12", 128);
    if next_page {
        d.page(400, 600);
    }
    d.text("1 Introduction", 50, 142);
    let line = "Language models have improved very quickly since year 2023";
    d.text(line, 350 - 5 * line.len() as i32, 156);
    d.text("and more", 50, 170);
    d.build()
}

#[test]
fn 目次の後ろの本文の年号で終わる行とその前の見出しを除かない() {
    for next_page in [false, true] {
        let (texts, removed) = after(&contents_then_body(next_page));
        let text = texts.join(" ");
        assert!(text.contains("1 Introduction"), "{next_page}: {texts:?}");
        assert!(text.contains("since year 2023"), "{next_page}: {texts:?}");
        assert_eq!(removed, 40, "{next_page}");
    }
}

#[test]
fn 点線がページ番号のすぐ前まで続く項目も除く() {
    let mut d = Doc::new();
    d.page(400, 600);
    d.styled("Contents", 50 * PT, 60 * PT, 14 * PT, BOLD);
    for (k, n) in ["3", "5", "7"].iter().enumerate() {
        // 点線の最後の点とページ番号の間は、語の間と同じ 1 字分だけ空く。
        let title = format!("1 Method{}", " .".repeat(25));
        d.text(&format!("{title} {n}"), 50, 100 + 14 * k as i32);
    }
    let (texts, _) = after(&d.build());
    assert!(texts.is_empty(), "{texts:?}");
}

#[test]
fn ページの最後の番号のない行を次のページの項目の_1_行目とみなさない() {
    let mut d = Doc::new();
    d.page(400, 600);
    d.styled("Contents", 50 * PT, 60 * PT, 14 * PT, BOLD);
    entry(&mut d, "1 Introduction", "3", 100);
    entry(&mut d, "2 Method", "5", 114);
    entry(&mut d, "3 Data", "7", 128);
    d.text("Preface", 50, 142);
    d.page(400, 600);
    entry(&mut d, "4 Results", "12", 100);
    let (texts, _) = after(&d.build());
    assert!(texts.join(" ").contains("Preface"), "{texts:?}");
}
