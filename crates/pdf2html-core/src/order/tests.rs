// 読み順とヘッダー、フッター、ページ番号の除去（設計書 7 章「段組みと読み順の復元」の 5、6、14 章「読み順と段落」）。

use super::*;
use crate::test_flow::{self, Doc, column_texts};
use crate::{layout, lines};
use proptest::prelude::*;

/// 本文の行を 1 行持つ、高さ 400 pt のページを `n` ページ作る。`header(p)` がページ `p` のヘッダーの文字列。
fn pages_with_header(n: usize, header: impl Fn(usize) -> Option<String>) -> Input {
    let mut d = Doc::new();
    for p in 0..n {
        d.page(400, 400);
        if let Some(h) = header(p) {
            // 上端から 6%（24 pt）の範囲に入るベースライン。
            d.text(&h, 40, 16);
        }
        d.text(&format!("body text on page {}", p + 1), 40, 200);
        // ページ番号（下端から 6% の範囲）。
        d.text(&format!("{}", p + 1), 200, 390);
    }
    d.build()
}

fn all_texts(input: &Input) -> Vec<String> {
    let order = test_flow::reading_order(input);
    column_texts(input, &order).into_iter().flatten().collect()
}

#[test]
fn 数字だけのページ番号の行を除く() {
    let input = pages_with_header(1, |_| None);
    assert_eq!(all_texts(&input), vec!["body text on page 1"]);
}

#[test]
fn 半分以上のページに同じ文字列で現れるヘッダーを数字を記号にそろえて除く() {
    let input = pages_with_header(3, |p| Some(format!("Journal of Tests, vol. {}", p + 7)));
    assert_eq!(
        all_texts(&input),
        vec![
            "body text on page 1",
            "body text on page 2",
            "body text on page 3"
        ]
    );
}

#[test]
fn 偶数のページと奇数のページで違うヘッダーをそれぞれ除く() {
    // 刷られたページ番号で 1 ページ目にはヘッダーがなく、偶数のページと奇数のページでヘッダーが違う（twoside）。
    let input = pages_with_header(5, |p| match p {
        0 => None,
        p if p % 2 == 1 => Some("Even Page Header".to_string()),
        _ => Some("Odd Page Header".to_string()),
    });
    assert_eq!(
        all_texts(&input),
        (1..=5)
            .map(|p| format!("body text on page {p}"))
            .collect::<Vec<_>>()
    );
}

#[test]
fn 一部のページにしか現れない上端の行は除かない() {
    let input = pages_with_header(4, |p| (p == 0).then(|| "Preprint notice".to_string()));
    assert_eq!(all_texts(&input)[0], "Preprint notice");
}

#[test]
fn 一ページだけの文書では上端の文字の行を除かない() {
    let input = pages_with_header(1, |_| Some("A Title Near the Top".to_string()));
    assert_eq!(
        all_texts(&input),
        vec!["A Title Near the Top", "body text on page 1"]
    );
}

#[test]
fn ヘッダーを除いたあとの段の左端は残った行から求め直す() {
    let mut d = Doc::new();
    for p in 0..2 {
        d.page(400, 400);
        // 本文より左に突き出たヘッダー。
        d.text("Running Head", 10, 16);
        d.text(&format!("body text on page {}", p + 1), 40, 200);
    }
    let input = d.build();
    let order = test_flow::reading_order(&input);
    assert_eq!(order.columns[0].x_min, 40 * crate::types::PT);
}

#[test]
fn 除いたヘッダーとページ番号の字形を_furniture_に入れる() {
    let input = pages_with_header(2, |_| Some("Head".to_string()));
    let order = test_flow::reading_order(&input);
    // 「Head」4 字形 × 2 ページと、ページ番号 1 字形 × 2 ページ。
    assert_eq!(order.furniture.len(), 10);
}

proptest! {
    // ADR-0006 の証明の候補 3、設計書 14 章「読み順と段落」。
    #[test]
    fn 読み順と除いた字形を合わせると入力の字形の番号をちょうど_1_回ずつ含む(input in test_flow::arbitrary_input_with_rects()) {
        prop_assert_eq!(crate::validate::validate(&input).err().filter(|e| *e != crate::ConvertError::NoText), None);
        let body = lines::body_font_size(&input);
        let mut pages = Vec::new();
        for p in 0..input.pages.len() {
            let (ls, outside) = lines::build_page_lines(&input, p);
            pages.push(layout::layout_page(&input, p, ls, outside, body));
        }
        let order = reading_order(&input, pages);
        let (read, excluded) = glyph_partition(&order);
        let mut all: Vec<usize> = read.into_iter().chain(excluded).collect();
        all.sort_unstable();
        let expected: Vec<usize> = (0..input.glyphs.len()).collect();
        prop_assert_eq!(all, expected);
    }
}
