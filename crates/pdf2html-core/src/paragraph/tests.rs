// 段落のまとめ方、段とページをまたぐつなぎ方、図と表の位置、合字と行末のハイフン
// （設計書 7 章「段組みと読み順の復元」の 8〜10、14 章「読み順と段落」）。

use super::*;
use crate::test_flow::{self, BOLD, Doc, ITALIC, REGULAR, block_texts};
use crate::test_support::arbitrary_input;
use crate::types::{PT, Rect};
use proptest::prelude::*;

/// 1 段のページに、左端 50 pt、行間 12 pt で行を置く。`(字下げ pt, 文字列)` の列。
fn one_column(rows: &[(i32, &str)]) -> Input {
    let mut d = Doc::new();
    d.page(400, 600);
    for (r, (indent, text)) in rows.iter().enumerate() {
        d.text(text, 50 + indent, 100 + r as i32 * 12);
    }
    d.build()
}

#[test]
fn 字下げした行から新しい段落を始める() {
    let input = one_column(&[
        (15, "First paragraph starts"),
        (0, "and ends here."),
        (15, "Second paragraph starts"),
        (0, "and ends."),
    ]);
    assert_eq!(
        block_texts(&input, &test_flow::blocks(&input)),
        vec![
            "First paragraph starts and ends here.",
            "Second paragraph starts and ends."
        ]
    );
}

#[test]
fn 行間が段の行間の中央値の_1_5_倍を超えたら段落を分ける() {
    let mut d = Doc::new();
    d.page(400, 600);
    for (k, y) in [100, 112, 124, 150, 162].iter().enumerate() {
        d.text(&format!("line {k}"), 50, *y);
    }
    let input = d.build();
    assert_eq!(
        block_texts(&input, &test_flow::blocks(&input)),
        vec!["line 0 line 1 line 2", "line 3 line 4"]
    );
}

#[test]
fn フォントサイズの最頻値が変わったら段落を分ける() {
    let mut d = Doc::new();
    d.page(400, 600);
    d.styled("Heading", 50 * PT, 100 * PT, 14 * PT, BOLD);
    d.text("body line one", 50, 114);
    d.text("body line two", 50, 126);
    let input = d.build();
    assert_eq!(
        block_texts(&input, &test_flow::blocks(&input)),
        vec!["Heading", "body line one body line two"]
    );
}

/// 2 段組みのページを `pages` ページ作る。各段の行は `rows(page, side)` が返す。
fn two_column_pages(pages: usize, rows: impl Fn(usize, usize) -> Vec<(i32, String)>) -> Input {
    let mut d = Doc::new();
    for p in 0..pages {
        d.page(595, 842);
        for side in 0..2 {
            let x = if side == 0 { 50 } else { 315 };
            for (r, (indent, text)) in rows(p, side).iter().enumerate() {
                // 字下げしても段の右端（幅 230 pt）を越えないように、字下げの分だけ短くする。
                let width = usize::try_from(46 - indent / 5).unwrap_or(0);
                d.text(&format!("{text:x<width$}"), x + indent, 100 + r as i32 * 12);
            }
        }
    }
    d.build()
}

#[test]
fn 文末記号で終わらない段の最後の段落と小文字で始まる次の段の段落をつなぐ() {
    let input = two_column_pages(1, |_, side| {
        if side == 0 {
            (0..6)
                .map(|r| (if r == 0 { 15 } else { 0 }, format!("left{r} ")))
                .collect()
        } else {
            (0..6).map(|r| (0, format!("right{r} "))).collect()
        }
    });
    let texts = block_texts(&input, &test_flow::blocks(&input));
    assert_eq!(texts.len(), 1);
    assert!(texts[0].starts_with("left0 "));
    assert!(texts[0].contains("right5 "));
}

#[test]
fn 段の最後の段落が文末記号で終われば次の段の段落とつながない() {
    let input = two_column_pages(1, |_, side| {
        if side == 0 {
            let mut rows: Vec<(i32, String)> = (0..5).map(|r| (0, format!("left{r} "))).collect();
            rows.push((0, format!("{:x<45}.", "end ")));
            rows
        } else {
            (0..6).map(|r| (0, format!("right{r} "))).collect()
        }
    });
    let texts = block_texts(&input, &test_flow::blocks(&input));
    assert_eq!(texts.len(), 2);
    assert!(texts[1].starts_with("right0"));
}

#[test]
fn 字下げで始まる次の段の段落とはつながない() {
    let input = two_column_pages(1, |_, side| {
        (0..6)
            .map(|r| {
                (
                    if r == 0 && side == 1 { 15 } else { 0 },
                    format!("w{side}{r} "),
                )
            })
            .collect()
    });
    let texts = block_texts(&input, &test_flow::blocks(&input));
    assert_eq!(texts.len(), 2);
}

#[test]
fn 大文字で始まる次の段の段落とはつながない() {
    let input = two_column_pages(1, |_, side| {
        (0..6)
            .map(|r| {
                (
                    0,
                    if side == 1 {
                        format!("Right{r} ")
                    } else {
                        format!("left{r} ")
                    },
                )
            })
            .collect()
    });
    let texts = block_texts(&input, &test_flow::blocks(&input));
    assert_eq!(texts.len(), 2);
}

#[test]
fn ページをまたぐ段落をつなぐ() {
    let input = two_column_pages(2, |p, side| {
        (0..6)
            .map(|r| {
                (
                    if p == 0 && side == 0 && r == 0 { 15 } else { 0 },
                    format!("p{p}s{side}r{r} "),
                )
            })
            .collect()
    });
    let blocks = test_flow::blocks(&input);
    assert_eq!(blocks.len(), 1);
    let DraftBlock::Lines(g) = &blocks[0] else {
        panic!("段落の候補になる");
    };
    assert_eq!(g.page, 0);
    assert_eq!(g.lines.last().map(|l| l.page), Some(1));
}

fn region(page: usize, x: i32, y: i32, w: i32, h: i32) -> Region {
    Region {
        page,
        rect: Rect {
            x: x * PT,
            y: y * PT,
            w: w * PT,
            h: h * PT,
        },
        ..Region::default()
    }
}

#[test]
fn 図は範囲と重なる段の範囲より下の最初の行の前に置く() {
    let input = one_column(&[(15, "Above the figure."), (15, "Below the figure.")]);
    let order = test_flow::reading_order(&input);
    let figure = region(0, 50, 104, 200, 4);
    let blocks = group_blocks(&input, &order, &[figure], &[], 10 * PT);
    assert_eq!(
        block_texts(&input, &blocks),
        vec!["Above the figure.", "[figure 0]", "Below the figure."]
    );
}

#[test]
fn つないだ段落の間にはさまる図はつないだ段落の後ろに置く() {
    let input = two_column_pages(1, |_, side| {
        (0..6)
            .map(|r| {
                (
                    if side == 0 && r == 0 { 15 } else { 0 },
                    format!("w{side}{r} "),
                )
            })
            .collect()
    });
    let order = test_flow::reading_order(&input);
    // 右の段の上にある図。
    let figure = region(0, 315, 60, 230, 30);
    let blocks = group_blocks(&input, &order, &[figure], &[], 10 * PT);
    let texts = block_texts(&input, &blocks);
    assert_eq!(texts.len(), 2);
    assert_eq!(texts[1], "[figure 0]");
}

#[test]
fn 段のないページの図と表も次のページの段の前に一度ずつ置く() {
    let mut d = Doc::new();
    d.page(400, 600).text("First page.", 50, 100);
    d.page(400, 600);
    d.page(400, 600).text("Third page.", 50, 100);
    let input = d.build();
    let order = test_flow::reading_order(&input);
    let blocks = group_blocks(
        &input,
        &order,
        &[region(1, 50, 50, 100, 100)],
        &[region(1, 50, 300, 100, 100), region(5, 0, 0, 1, 1)],
        10 * PT,
    );
    assert_eq!(
        block_texts(&input, &blocks),
        vec![
            "First page.",
            "[figure 0]",
            "[table 0]",
            "Third page.",
            "[table 1]"
        ]
    );
}

#[test]
fn 段のないページが続くときも図はページの順に置く() {
    let mut d = Doc::new();
    d.page(400, 600).text("First page.", 50, 100);
    d.page(400, 600);
    d.page(400, 600);
    let input = d.build();
    let order = test_flow::reading_order(&input);
    let blocks = group_blocks(
        &input,
        &order,
        &[region(2, 50, 50, 100, 100), region(1, 50, 400, 100, 100)],
        &[],
        10 * PT,
    );
    assert_eq!(
        block_texts(&input, &blocks),
        vec!["First page.", "[figure 1]", "[figure 0]"]
    );
}

fn inline_texts(out: &[Inline]) -> Vec<String> {
    out.iter()
        .map(|i| match i {
            Inline::Text { text, bold, italic } => format!(
                "{}{}{}",
                if *bold { "b:" } else { "" },
                if *italic { "i:" } else { "" },
                String::from_utf8_lossy(text)
            ),
            Inline::Math(k) => format!("[math {k}]"),
            Inline::Link { text, .. } => String::from_utf8_lossy(text).into_owned(),
        })
        .collect()
}

fn single_group(input: &Input) -> LineGroup {
    match test_flow::blocks(input).into_iter().next() {
        Some(DraftBlock::Lines(g)) => g,
        _ => LineGroup::default(),
    }
}

#[test]
fn 行末で分けた語のハイフンを除いてつなぐ() {
    let input = one_column(&[(15, "We use segmen-"), (0, "tation here.")]);
    let g = single_group(&input);
    let order = test_flow::reading_order(&input);
    let words = hyphenated_words(&input, &order);
    assert_eq!(
        inline_texts(&inlines(&input, &g, &[], &words)),
        vec!["We use segmentation here."]
    );
}

#[test]
fn 行の途中にハイフンを含んで現れる語は行末でもハイフンを残す() {
    let input = one_column(&[
        (15, "A self-supervised model and a self-"),
        (0, "supervised loss."),
    ]);
    let g = single_group(&input);
    let order = test_flow::reading_order(&input);
    let words = hyphenated_words(&input, &order);
    assert_eq!(
        inline_texts(&inlines(&input, &g, &[], &words)),
        vec!["A self-supervised model and a self-supervised loss."]
    );
}

#[test]
fn ハイフンの前が_1_文字か次の行が大文字ならハイフンを除かない() {
    let input = one_column(&[
        (15, "the x-"),
        (0, "axis and the Euler-"),
        (0, "Lagrange form."),
    ]);
    let g = single_group(&input);
    let order = test_flow::reading_order(&input);
    let words = hyphenated_words(&input, &order);
    assert_eq!(
        inline_texts(&inlines(&input, &g, &[], &words)),
        vec!["the x- axis and the Euler- Lagrange form."]
    );
}

#[test]
fn 合字を構成する文字に分ける() {
    let input = one_column(&[(0, "\u{FB01}nd e\u{FB00}ect \u{FB04}ow")]);
    let g = single_group(&input);
    assert_eq!(
        inline_texts(&inlines(&input, &g, &[], &HyphenWords::default())),
        vec!["find effect fflow"]
    );
}

#[test]
fn 太字と斜体の組が変わるところで文字列を分ける() {
    let mut d = Doc::new();
    d.page(400, 600);
    d.styled("Bold", 50 * PT, 100 * PT, 10 * PT, BOLD);
    d.styled("plain", 75 * PT, 100 * PT, 10 * PT, REGULAR);
    d.styled("it", 105 * PT, 100 * PT, 10 * PT, ITALIC);
    let input = d.build();
    let g = single_group(&input);
    assert_eq!(
        inline_texts(&inlines(&input, &g, &[], &HyphenWords::default())),
        vec!["b:Bold ", "plain ", "i:it"]
    );
}

#[test]
fn 数式の字形は最初の字形の位置に一度だけ置き前後の空白を残す() {
    let input = one_column(&[(0, "let xy be")]);
    let g = single_group(&input);
    // 「xy」の 2 字形を 1 つの数式にする。
    let span = MathSpan {
        glyphs: vec![3, 4],
        ..MathSpan::default()
    };
    assert_eq!(
        inline_texts(&inlines(&input, &g, &[(7, &span)], &HyphenWords::default())),
        vec!["let ", "[math 7]", " be"]
    );
}

#[test]
fn 太字の直後の数式のあとの空白は太字にしない() {
    let mut d = Doc::new();
    d.page(400, 600);
    d.styled("Bold", 50 * PT, 100 * PT, 10 * PT, BOLD);
    d.styled("x", 70 * PT, 100 * PT, 10 * PT, ITALIC);
    d.styled("plain", 80 * PT, 100 * PT, 10 * PT, REGULAR);
    let input = d.build();
    let g = single_group(&input);
    let span = MathSpan {
        glyphs: vec![4],
        ..MathSpan::default()
    };
    assert_eq!(
        inline_texts(&inlines(&input, &g, &[(0, &span)], &HyphenWords::default())),
        vec!["b:Bold", "[math 0]", " plain"]
    );
}

#[test]
fn 行末のハイフンが数式の字形ならつなぎ直さない() {
    let input = one_column(&[(15, "we have ab-"), (0, "cd here.")]);
    let g = single_group(&input);
    // 「ab-」の 3 字形を 1 つの数式にする。
    let span = MathSpan {
        glyphs: vec![6, 7, 8],
        ..MathSpan::default()
    };
    assert_eq!(
        inline_texts(&inlines(&input, &g, &[(0, &span)], &HyphenWords::default())),
        vec!["we have ", "[math 0]", " cd here."]
    );
}

#[test]
fn 行末のハイフンの前の語が数式の字形ならつなぎ直さない() {
    let input = one_column(&[(15, "we have xy-"), (0, "plane here.")]);
    let g = single_group(&input);
    // 「xy」の 2 字形だけを数式にし、ハイフンは数式の外に置く。
    let span = MathSpan {
        glyphs: vec![6, 7],
        ..MathSpan::default()
    };
    assert_eq!(
        inline_texts(&inlines(&input, &g, &[(0, &span)], &HyphenWords::default())),
        vec!["we have ", "[math 0]", "- plane here."]
    );
}

#[test]
fn 段落の文字列は行を空白でつなぎ合字を分ける() {
    let input = one_column(&[(0, "\u{FB02}at"), (0, "line")]);
    let g = single_group(&input);
    assert_eq!(group_text(&input, &g), b"flat line".to_vec());
}

proptest! {
    // 設計書 14 章「読み順と段落」：段落の候補にまとめても、読み順の字形を落とさず重ねない。
    #[test]
    fn 段落の候補は読み順の字形をちょうど_1_回ずつ含む(input in arbitrary_input()) {
        let body = crate::lines::body_font_size(&input);
        let order = test_flow::reading_order(&input);
        let (mut expected, _) = crate::order::glyph_partition(&order);
        expected.sort_unstable();
        let blocks = group_blocks(&input, &order, &[], &[], body);
        let mut got: Vec<usize> = blocks
            .iter()
            .flat_map(|b| match b {
                DraftBlock::Lines(g) => g.lines.iter().flat_map(|l| l.glyphs.clone()).collect::<Vec<_>>(),
                DraftBlock::DisplayMath(s) => s.glyphs.clone(),
                _ => Vec::new(),
            })
            .collect();
        got.sort_unstable();
        prop_assert_eq!(got, expected);
    }

    // 設計書 7 章「段組みと読み順の復元」の 9：図と表は、どこにあってもちょうど 1 回ずつ置く。
    #[test]
    fn 図と表をちょうど_1_回ずつ置く(
        input in arbitrary_input(),
        regions in prop::collection::vec((0usize..5, 0i32..595, 0i32..842), 0..5),
    ) {
        let body = crate::lines::body_font_size(&input);
        let order = test_flow::reading_order(&input);
        let rs: Vec<Region> = regions.iter().map(|&(p, x, y)| region(p, x, y, 50, 50)).collect();
        let blocks = group_blocks(&input, &order, &rs, &rs, body);
        let mut figs: Vec<usize> = blocks.iter().filter_map(|b| match b { DraftBlock::Figure(k) => Some(*k), _ => None }).collect();
        let mut tabs: Vec<usize> = blocks.iter().filter_map(|b| match b { DraftBlock::Table(k) => Some(*k), _ => None }).collect();
        figs.sort_unstable();
        tabs.sort_unstable();
        let expected: Vec<usize> = (0..rs.len()).collect();
        prop_assert_eq!(figs, expected.clone());
        prop_assert_eq!(tabs, expected);
    }
}
