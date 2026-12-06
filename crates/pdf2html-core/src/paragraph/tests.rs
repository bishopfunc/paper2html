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
            Inline::Text {
                text,
                bold,
                italic,
                mono,
            } => format!(
                "{}{}{}{}",
                if *bold { "b:" } else { "" },
                if *italic { "i:" } else { "" },
                if *mono { "m:" } else { "" },
                String::from_utf8_lossy(text)
            ),
            Inline::Math(k) => format!("[math {k}]"),
            Inline::Link { text, .. } => String::from_utf8_lossy(text).into_owned(),
            Inline::FootnoteRef { label, .. } => {
                format!("[mark {}]", String::from_utf8_lossy(label))
            }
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
        inline_texts(&inlines(&input, &g, &[], &[], &words)),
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
        inline_texts(&inlines(&input, &g, &[], &[], &words)),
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
        inline_texts(&inlines(&input, &g, &[], &[], &words)),
        vec!["the x- axis and the Euler- Lagrange form."]
    );
}

#[test]
fn 次の行が大文字でもつないだ語が語の途中に大文字のある語としてほかに現れるならハイフンを除く() {
    let input = one_column(&[
        (15, "Sam McCandlish and Sam Mc-"),
        (0, "Candlish and the Euler-"),
        (0, "Lagrange form."),
    ]);
    let g = single_group(&input);
    let order = test_flow::reading_order(&input);
    let words = hyphenated_words(&input, &order);
    assert_eq!(
        inline_texts(&inlines(&input, &g, &[], &[], &words)),
        vec!["Sam McCandlish and Sam McCandlish and the Euler- Lagrange form."]
    );
}

#[test]
fn 合字を構成する文字に分ける() {
    let input = one_column(&[(0, "\u{FB01}nd e\u{FB00}ect \u{FB04}ow")]);
    let g = single_group(&input);
    assert_eq!(
        inline_texts(&inlines(&input, &g, &[], &[], &HyphenWords::default())),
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
        inline_texts(&inlines(&input, &g, &[], &[], &HyphenWords::default())),
        vec!["b:Bold ", "plain ", "i:it"]
    );
}

#[test]
fn 等幅のフォントの字形の続きを等幅の文字列に分ける() {
    let mut d = Doc::new();
    d.page(400, 600);
    d.styled("Mail:", 50 * PT, 100 * PT, 10 * PT, REGULAR);
    // 4 番目の Font を等幅（CMTT10）にする。
    d.styled("a@b.org", 80 * PT, 100 * PT, 10 * PT, 3);
    d.styled("now", 120 * PT, 100 * PT, 10 * PT, REGULAR);
    let mut input = d.build();
    input.fonts.push(crate::types::Font {
        name: b"CMTT10".to_vec(),
        ..crate::types::Font::default()
    });
    let g = single_group(&input);
    assert_eq!(
        inline_texts(&inlines(&input, &g, &[], &[], &HyphenWords::default())),
        vec!["Mail: ", "m:a@b.org ", "now"]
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
        inline_texts(&inlines(
            &input,
            &g,
            &[(7, &span)],
            &[],
            &HyphenWords::default()
        )),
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
        inline_texts(&inlines(
            &input,
            &g,
            &[(0, &span)],
            &[],
            &HyphenWords::default()
        )),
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
        inline_texts(&inlines(
            &input,
            &g,
            &[(0, &span)],
            &[],
            &HyphenWords::default()
        )),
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
        inline_texts(&inlines(
            &input,
            &g,
            &[(0, &span)],
            &[],
            &HyphenWords::default()
        )),
        vec!["we have ", "[math 0]", "- plane here."]
    );
}

#[test]
fn 行の前のほうの数式はハイフンのつなぎ直しを止めない() {
    let input = one_column(&[(15, "let k be the win-"), (0, "dow length.")]);
    let g = single_group(&input);
    // 「k」の字形だけを数式にする。ハイフンの前の語「win」とは隙間で分かれている。
    let span = MathSpan {
        glyphs: vec![3],
        ..MathSpan::default()
    };
    assert_eq!(
        inline_texts(&inlines(
            &input,
            &g,
            &[(0, &span)],
            &[],
            &HyphenWords::default()
        )),
        vec!["let ", "[math 0]", " be the window length."]
    );
}

#[test]
fn 合字を含む語も行末のハイフンを除いてつなぐ() {
    let input = one_column(&[(15, "let k be e\u{FB03}-"), (0, "cient here.")]);
    let g = single_group(&input);
    let span = MathSpan {
        glyphs: vec![3],
        ..MathSpan::default()
    };
    assert_eq!(
        inline_texts(&inlines(
            &input,
            &g,
            &[(0, &span)],
            &[],
            &HyphenWords::default()
        )),
        vec!["let ", "[math 0]", " be efficient here."]
    );
}

#[test]
fn 題名と著者の行もハイフンを除いてつなぐ() {
    let input = one_column(&[(0, "Depart-"), (0, "ment of Art")]);
    let g = single_group(&input);
    assert_eq!(
        group_text_joined(&input, &g, &HyphenWords::default()),
        b"Department of Art".to_vec()
    );
}

#[test]
fn 題名と著者の行でも行の途中に現れる語のハイフンは残す() {
    let input = one_column(&[(0, "A self-supervised and self-"), (0, "supervised view")]);
    let g = single_group(&input);
    let order = test_flow::reading_order(&input);
    let words = hyphenated_words(&input, &order);
    assert_eq!(
        group_text_joined(&input, &g, &words),
        b"A self-supervised and self-supervised view".to_vec()
    );
}

#[test]
fn ブロックをまたいでも前のブロックの行末で分けた語のハイフンを除く() {
    let input = one_column(&[(0, "Depart-"), (40, "ment of Art"), (0, "Bob")]);
    let order = test_flow::reading_order(&input);
    let lines: Vec<&Line> = order.columns.iter().flat_map(|c| c.lines.iter()).collect();
    let words = HyphenWords::default();
    let mut out = Vec::new();
    let mut prev: Option<&Line> = None;
    for (line, sep) in lines.iter().zip([&b", "[..], b", ", b", "]) {
        push_line_text(&input, &mut out, prev, line, &words, sep);
        prev = Some(line);
    }
    assert_eq!(out, b"Department of Art, Bob".to_vec());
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

#[test]
fn 箇条書きの項目の_2_行目はぶら下げの字下げでも同じ項目にまとめ記号で始まる行から次の項目にする() {
    // 記号「•」は 60 pt、記号の後ろの文字と項目の 2 行目は 70 pt から始まる。
    let input = one_column(&[
        (0, "The list follows here:"),
        (10, "• First item runs"),
        (20, "on to a second line."),
        (10, "• Second item runs"),
        (20, "on as well."),
        (0, "After the list the text goes on."),
    ]);
    assert_eq!(
        block_texts(&input, &test_flow::blocks(&input)),
        vec![
            "The list follows here:",
            "• First item runs on to a second line.",
            "• Second item runs on as well.",
            "After the list the text goes on.",
        ]
    );
}

#[test]
fn 記号に続けて空きなく組んだ行は箇条書きの項目にしない() {
    // ACM の CCS Concepts の「•Computing methodologies」の形。
    let input = one_column(&[(0, "Concepts of the paper"), (0, "•Computing methods")]);
    assert_eq!(
        block_texts(&input, &test_flow::blocks(&input)),
        vec!["Concepts of the paper •Computing methods"]
    );
}

#[test]
fn 段の下端の脚注をはさんでも段をまたぐ段落をつなぎ脚注はつないだ段落の後ろに置く() {
    let mut d = Doc::new();
    d.page(595, 842);
    for r in 0..6 {
        let indent = if r == 0 { 15 } else { 0 };
        let width = usize::try_from(46 - indent / 5).unwrap_or(0);
        d.text(
            &format!("{:x<width$}", format!("left{r} ")),
            50 + indent,
            100 + r * 12,
        );
        d.text(&format!("{:x<46}", format!("right{r} ")), 315, 100 + r * 12);
    }
    // 左の段の下端の 8 pt の脚注。記号の「1」から始まる。
    d.styled("1A note at the foot.", 50 * PT, 300 * PT, 8 * PT, REGULAR);
    let input = d.build();
    let texts = block_texts(&input, &test_flow::blocks(&input));
    assert_eq!(texts.len(), 2, "{texts:?}");
    assert!(
        texts[0].starts_with("left0 ") && texts[0].contains("right5 "),
        "{texts:?}"
    );
    // 行頭の「1」が上付きでないので、脚注の欄にせず段落のまま残す（番号で始まる 2 段組みの参考文献と同じ形）。
    assert_eq!(texts[1], "1A note at the foot.");
}

#[test]
fn 記号で始まらない段の下端の小さい段落は脚注として扱わない() {
    let mut d = Doc::new();
    d.page(595, 842);
    for r in 0..6 {
        let indent = if r == 0 { 15 } else { 0 };
        let width = usize::try_from(46 - indent / 5).unwrap_or(0);
        d.text(
            &format!("{:x<width$}", format!("left{r} ")),
            50 + indent,
            100 + r * 12,
        );
        d.text(&format!("{:x<46}", format!("right{r} ")), 315, 100 + r * 12);
    }
    d.styled(
        "a small note at the foot",
        50 * PT,
        300 * PT,
        8 * PT,
        REGULAR,
    );
    let input = d.build();
    let texts = block_texts(&input, &test_flow::blocks(&input));
    assert_eq!(texts.len(), 2, "{texts:?}");
    assert!(
        texts[1].starts_with("a small note") && texts[1].contains("right5 "),
        "{texts:?}"
    );
}

/// 2 段組みのページの左右の段に本文を 6 行ずつ置き、左の段の下端に、`(記号, 記号と本文の間 pt, 本文)` の 8 pt の行を置く。
/// 記号は 6 pt で、本文のベースラインより 3 pt 高く置く（上付き）。記号が空なら、記号を置かずに本文を記号の位置から置く。
fn page_with_notes(notes: &[(&str, i32, &str)]) -> Input {
    let mut d = Doc::new();
    d.page(595, 842);
    for r in 0..6 {
        let indent = if r == 0 { 15 } else { 0 };
        let width = usize::try_from(46 - indent / 5).unwrap_or(0);
        d.text(
            &format!("{:x<width$}", format!("left{r} ")),
            50 + indent,
            100 + r * 12,
        );
        d.text(&format!("{:x<46}", format!("right{r} ")), 315, 100 + r * 12);
    }
    for (k, (mark, gap, text)) in notes.iter().enumerate() {
        let y = (300 + k as i32 * 10) * PT;
        if mark.is_empty() {
            d.styled(text, 50 * PT, y, 8 * PT, REGULAR);
        } else {
            d.styled(mark, 50 * PT, y - 3 * PT, 6 * PT, REGULAR);
            d.styled(text, (53 + gap) * PT, y, 8 * PT, REGULAR);
        }
    }
    d.build()
}

#[test]
fn 行頭が上付きの記号の脚注の欄は記号の行ごとに脚注に分け記号を本文から除く() {
    // 段の幅 230 pt を 8 pt の字（幅 4 pt）で埋める行。
    let full = format!("{:x<57}", "Long note ");
    let input = page_with_notes(&[
        ("∗", 1, "Equal work."),
        ("†", 1, "Done at the lab."),
        ("", 0, "Some Conference 2026."),
        ("1", 1, &full),
        ("", 0, "and it goes on."),
    ]);
    let texts = block_texts(&input, &test_flow::blocks(&input));
    assert!(
        texts[0].starts_with("left0 ") && texts[0].contains("right5 "),
        "{texts:?}"
    );
    assert_eq!(
        texts[1..],
        [
            "[note ∗] Equal work.".to_string(),
            "[note †] Done at the lab.".to_string(),
            "[note ] Some Conference 2026.".to_string(),
            format!("[note 1] {full} and it goes on."),
        ]
    );
}

#[test]
fn 本文との間が広く記号だけの行になった上付きの記号も次の行の行頭の記号にする() {
    // 記号（幅 3 pt）と本文の間 6 pt は、行の断片に足す隙間の上限（6 pt の 0.8 倍）を超える。
    let input = page_with_notes(&[("∗", 6, "Equal work."), ("1", 1, "A body note.")]);
    let texts = block_texts(&input, &test_flow::blocks(&input));
    assert_eq!(
        texts[1..],
        [
            "[note ∗] Equal work.".to_string(),
            "[note 1] A body note.".to_string()
        ]
    );
}

#[test]
fn 脚注が_1_つで記号だけの行が別の段落の候補になっても脚注の欄にする() {
    // 記号と本文の間 6 pt で、記号だけの行が本文の行と別の段落の候補になる（Codex のレビュー、PR #74）。
    let input = page_with_notes(&[("∗", 6, "Equal work.")]);
    let texts = block_texts(&input, &test_flow::blocks(&input));
    assert_eq!(texts[1..], ["[note ∗] Equal work.".to_string()]);
}
