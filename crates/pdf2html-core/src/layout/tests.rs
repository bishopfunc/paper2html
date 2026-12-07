// 段の境の候補、帯、段、断片のつなぎ直し（設計書 7 章「段組みと読み順の復元」の 3〜5、14 章「読み順と段落」）。

use super::*;
use crate::test_flow::{self, Doc, column_texts};
use crate::test_support::arbitrary_input;
use crate::types::PT;
use proptest::prelude::*;

/// 左の段（x 50〜280 pt）と右の段（315〜545 pt）に、行間 12 pt で `rows` 行ずつ置く。行の文字列は `L1`、`R1` などで始める。
fn two_columns(d: &mut Doc, top: i32, rows: i32, tag: &str) {
    for r in 0..rows {
        let y = top + r * 12;
        d.text(&pad(&format!("{tag}L{}", r + 1)), 50, y);
        d.text(&pad(&format!("{tag}R{}", r + 1)), 315, y);
    }
}

/// 46 文字（幅 230 pt）にそろえた行の文字列。
fn pad(s: &str) -> String {
    format!("{s:x<46}")
}

fn first_words(texts: Vec<Vec<String>>) -> Vec<Vec<String>> {
    texts
        .into_iter()
        .map(|c| {
            c.into_iter()
                .map(|t| t.trim_end_matches('x').to_string())
                .collect()
        })
        .collect()
}

#[test]
fn 全幅の題名のある_2_段組みのページは題名の帯と左の段と右の段の順に読む() {
    let mut d = Doc::new();
    d.page(595, 842);
    d.text("A Title That Spans the Whole Page Width", 200, 60);
    two_columns(&mut d, 100, 6, "");
    let input = d.build();
    let order = test_flow::reading_order(&input);
    assert_eq!(
        first_words(column_texts(&input, &order)),
        vec![
            vec!["A Title That Spans the Whole Page Width".to_string()],
            (1..=6).map(|r| format!("L{r}")).collect(),
            (1..=6).map(|r| format!("R{r}")).collect(),
        ]
    );
    assert!(order.columns[0].full_width);
    assert!(!order.columns[1].full_width);
}

#[test]
fn 題名のすぐ下で段の境をまたいで中央に寄せた著者の行は全幅の帯に入れる() {
    let mut d = Doc::new();
    d.page(595, 842);
    d.text("A Title That Spans the Whole Page Width", 200, 60);
    // `\and` で並べた 2 人の著者。どちらも段の境（280〜315 pt）を横切らない。
    d.text("Alice Example", 190, 80);
    d.text("Bob Example", 340, 80);
    two_columns(&mut d, 100, 6, "");
    let input = d.build();
    let order = test_flow::reading_order(&input);
    assert_eq!(
        first_words(column_texts(&input, &order)),
        vec![
            vec![
                "A Title That Spans the Whole Page Width".to_string(),
                "Alice Example Bob Example".to_string(),
            ],
            (1..=6).map(|r| format!("L{r}")).collect(),
            (1..=6).map(|r| format!("R{r}")).collect(),
        ]
    );
}

#[test]
fn 段の外側の端にかかる行は全幅の帯のすぐ下でも左右の段に分ける() {
    let mut d = Doc::new();
    d.page(595, 842);
    d.text("A Title That Spans the Whole Page Width", 200, 60);
    // 左の段の段落の最後の短い行と、右の段の字下げした行。どちらも段の境から離れているが、左の行は段の左端にかかる。
    d.text("Short last line", 50, 100);
    d.text(&format!("{:x<44}", "Indented"), 325, 100);
    two_columns(&mut d, 112, 6, "");
    let input = d.build();
    let order = test_flow::reading_order(&input);
    let texts = first_words(column_texts(&input, &order));
    assert_eq!(texts.len(), 3);
    assert_eq!(texts[1][0], "Short last line");
    assert_eq!(texts[2][0], "Indented");
}

#[test]
fn 全幅のキャプションをはさむページは上の_2_段と全幅の行と下の_2_段に分ける() {
    let mut d = Doc::new();
    d.page(595, 842);
    two_columns(&mut d, 100, 6, "a");
    d.text(
        &format!("{:x<99}", "Figure 1: A caption spanning both columns"),
        50,
        190,
    );
    two_columns(&mut d, 220, 6, "b");
    let input = d.build();
    let order = test_flow::reading_order(&input);
    let texts = first_words(column_texts(&input, &order));
    assert_eq!(texts.len(), 5);
    assert_eq!(texts[0][0], "aL1");
    assert_eq!(texts[1][0], "aR1");
    assert_eq!(texts[2], vec!["Figure 1: A caption spanning both columns"]);
    assert_eq!(texts[3][0], "bL1");
    assert_eq!(texts[4][0], "bR1");
}

#[test]
fn 左に寄せた短い見出しは隣の全幅の行と同じフォントサイズなら全幅の帯に入れる() {
    let mut d = Doc::new();
    d.page(595, 842);
    d.text("Abstract", 50, 88);
    for r in 0..3 {
        d.text(
            &format!("{:x<99}", format!("abstract line {}", r + 1)),
            50,
            100 + r * 12,
        );
    }
    two_columns(&mut d, 150, 6, "");
    let input = d.build();
    let order = test_flow::reading_order(&input);
    let texts = first_words(column_texts(&input, &order));
    assert_eq!(texts[0][0], "Abstract");
    assert_eq!(texts[0].len(), 4);
    assert_eq!(texts[1][0], "L1");
}

#[test]
fn 段の境を横切る行がなく左の段が_5_行に満たないページは_1_段にする() {
    let mut d = Doc::new();
    d.page(595, 842);
    two_columns(&mut d, 100, 4, "");
    let input = d.build();
    let order = test_flow::reading_order(&input);
    assert_eq!(order.columns.len(), 1);
    assert!(order.columns[0].full_width);
}

#[test]
fn 一段組みのページで左に寄った短い行が縦に並んでも段の境の候補にしない() {
    // 1 段組み（本文は 50〜545 pt）の本文の行のあとに、表の行や別行数式のような短い行が 6 行続く（math-cm.tex、tables.tex）。
    // 短い行の右端（330 pt）の右に、どの行も覆わない区間ができるが、短い行は左の段の幅いっぱいに広がらない。
    let mut d = Doc::new();
    d.page(595, 842);
    for r in 0..3 {
        d.text(&format!("{:x<99}", format!("body{r}")), 50, 100 + r * 12);
    }
    for r in 0..6 {
        d.text(&format!("cell{r} 0.9 12"), 240, 150 + r * 12);
    }
    let lines = crate::lines::build_page_lines(&d.build(), 0).0;
    assert_eq!(
        column_gap_candidate(&lines, 595 * PT, 842 * PT, 10 * PT),
        None
    );
}

#[test]
fn 段間が中央からずれたページでも段の境を見つける() {
    // 左の段は 30〜250 pt、右の段は 268〜488 pt（ページの幅 540 pt の中央は 270 pt）。
    let mut d = Doc::new();
    d.page(540, 700);
    for r in 0..6 {
        let y = 100 + r * 12;
        d.text(&format!("{:x<44}", format!("L{}", r + 1)), 30, y);
        d.text(&format!("{:x<44}", format!("R{}", r + 1)), 268, y);
    }
    let input = d.build();
    let order = test_flow::reading_order(&input);
    let texts = first_words(column_texts(&input, &order));
    assert_eq!(texts.len(), 2);
    assert_eq!(texts[0][0], "L1");
    assert_eq!(texts[1][0], "R1");
}

#[test]
fn 同じ段の中で隙間で分かれた断片を_1_行につなぎ直す() {
    let mut d = Doc::new();
    d.page(595, 842);
    two_columns(&mut d, 100, 6, "");
    // 左の段の中の式と、右端の式の番号（間に 1.0 倍を超える隙間）。
    d.text("a = b", 120, 190);
    d.text("(1)", 265, 190);
    let input = d.build();
    let order = test_flow::reading_order(&input);
    let texts = column_texts(&input, &order);
    assert_eq!(texts[0].last().map(String::as_str), Some("a = b (1)"));
    assert_eq!(texts[1].len(), 6);
}

#[test]
fn 罫線の組の間にある表のセルの行は全幅の帯に入れる() {
    let mut d = Doc::new();
    d.page(595, 842);
    // 2 段にわたる表（罫線 2 本の間に、段の境を横切らない左右のセル）を上に置く。
    d.rule(50, 60, 495);
    d.text("cell a1", 120, 75).text("cell b1", 400, 75);
    d.text("cell a2", 120, 87).text("cell b2", 400, 87);
    d.rule(50, 95, 495);
    two_columns(&mut d, 120, 6, "");
    let input = d.build();
    let order = test_flow::reading_order(&input);
    let texts = first_words(column_texts(&input, &order));
    assert_eq!(texts[0], vec!["cell a1 cell b1", "cell a2 cell b2"]);
    assert_eq!(texts[1][0], "L1");
    assert_eq!(texts[2][0], "R1");
}

#[test]
fn 上下の表の罫線の間に_2_段組みの本文があれば罫線を組にしない() {
    let mut d = Doc::new();
    d.page(595, 842);
    d.rule(50, 80, 495);
    two_columns(&mut d, 100, 6, "");
    d.rule(50, 180, 495);
    let input = d.build();
    let order = test_flow::reading_order(&input);
    let texts = first_words(column_texts(&input, &order));
    assert_eq!(texts.len(), 2);
    assert_eq!(texts[0][0], "L1");
    assert_eq!(texts[1][0], "R1");
}

#[test]
fn ヘッダーとフッターの範囲の罫線は組にしない() {
    let mut d = Doc::new();
    d.page(595, 842);
    // ヘッダーの下の線とフッターの上の線（上端と下端から 6% の範囲）。
    d.rule(50, 30, 495);
    two_columns(&mut d, 100, 6, "");
    d.rule(50, 815, 495);
    let input = d.build();
    let order = test_flow::reading_order(&input);
    assert_eq!(order.columns.len(), 2);
}

#[test]
fn 片方の段に短い行が並んでも他方の段に本文が続けば罫線を組にしない() {
    let mut d = Doc::new();
    d.page(595, 842);
    d.rule(50, 80, 495);
    for r in 0..6 {
        let y = 100 + r * 12;
        d.text(&pad(&format!("L{}", r + 1)), 50, y);
        // 右の段は、同じ高さに短い行（15 文字、幅 75 pt）だけを置く。
        d.text(&format!("{:x<15}", format!("R{}", r + 1)), 315, y);
    }
    d.rule(50, 180, 495);
    let input = d.build();
    let order = test_flow::reading_order(&input);
    let texts = first_words(column_texts(&input, &order));
    assert_eq!(texts.len(), 2);
    assert_eq!(texts[0][0], "L1");
    assert_eq!(texts[1][0], "R1");
}

#[test]
fn 段の境を横切らない全幅の段落の最後の短い行は下に_2_段組みの本文が続いても全幅の帯に入れる() {
    let mut d = Doc::new();
    d.page(595, 842);
    // 9 pt の全幅の概要。最後の行は短く、段の境を横切らない。
    for r in 0..3 {
        d.styled(
            &format!("{:x<109}", format!("abstract line {}", r + 1)),
            50 * PT,
            (100 + r * 11) * PT,
            9 * PT,
            crate::test_flow::REGULAR,
        );
    }
    d.styled(
        "the end.",
        50 * PT,
        133 * PT,
        9 * PT,
        crate::test_flow::REGULAR,
    );
    two_columns(&mut d, 160, 6, "");
    let input = d.build();
    let order = test_flow::reading_order(&input);
    let texts = first_words(column_texts(&input, &order));
    assert_eq!(texts[0].last().map(String::as_str), Some("the end."));
    assert_eq!(texts[1][0], "L1");
}

#[test]
fn 段の境の候補を覆う行がない帯では候補のほかの空きを段の境にしない() {
    let mut d = Doc::new();
    d.page(595, 842);
    two_columns(&mut d, 100, 6, "a");
    d.text(
        &format!("{:x<99}", "Figure 1: A caption spanning both columns"),
        50,
        190,
    );
    // 下の帯の左の段には、短い行と、離れて置いた式の番号だけがある。
    d.text("abc", 50, 220).text("(1)", 230, 220);
    for r in 0..6 {
        d.text(&pad(&format!("bR{}", r + 1)), 315, 220 + r * 12);
    }
    let input = d.build();
    let order = test_flow::reading_order(&input);
    let texts = first_words(column_texts(&input, &order));
    assert_eq!(texts.len(), 5);
    assert_eq!(texts[3], vec!["abc (1)"]);
    assert_eq!(texts[4][0], "bR1");
}

#[test]
fn キャプションの始まりの形に合う行を見分ける() {
    let mut d = Doc::new();
    d.page(595, 842);
    d.text("Figure 3: A plot.", 50, 100);
    d.text("Fig. A.1 shows", 50, 120);
    d.text("Table S2. Results", 50, 140);
    d.text("Figure 3 shows the plot", 50, 160);
    d.text("Figure 2a", 50, 180);
    let input = d.build();
    let (ls, _) = lines::build_page_lines(&input, 0);
    let got: Vec<bool> = ls.iter().map(|l| caption_start(&input, l)).collect();
    assert_eq!(got, vec![true, false, true, false, true]);
}

#[test]
fn 番号まで太字で直後が太字でないキャプションの始まりを見分ける() {
    let mut d = Doc::new();
    d.page(595, 842);
    d.styled(
        "Figure 3",
        50 * PT,
        100 * PT,
        10 * PT,
        crate::test_flow::BOLD,
    );
    d.styled(
        "A plot",
        95 * PT,
        100 * PT,
        10 * PT,
        crate::test_flow::REGULAR,
    );
    let input = d.build();
    let (ls, _) = lines::build_page_lines(&input, 0);
    assert!(caption_start(&input, &ls[0]));
}

/// 左の段の途中に図（`top`〜`top + 50` pt）を置いたページ。左の段は図の上に 4 行、下に 4 行、
/// 右の段は図の高さを含めて 13 行の本文が続く。図の外接矩形は呼び出し側が置く。
fn figure_in_left_column(d: &mut Doc) {
    for r in 0..4 {
        d.text(&pad(&format!("L{}", r + 1)), 50, 100 + r * 12);
        d.text(&pad(&format!("L{}", r + 5)), 50, 210 + r * 12);
    }
    for r in 0..13 {
        d.text(&pad(&format!("R{}", r + 1)), 315, 100 + r * 12);
    }
}

fn left_and_right(n_left: i32, n_right: i32) -> Vec<Vec<String>> {
    vec![
        (1..=n_left).map(|r| format!("L{r}")).collect(),
        (1..=n_right).map(|r| format!("R{r}")).collect(),
    ]
}

#[test]
fn 段の中の図の_pathbox_が段間にはみ出しても右の段に入り込まなければ全幅の帯にしない() {
    let mut d = Doc::new();
    d.page(595, 842);
    figure_in_left_column(&mut d);
    // 段の境の候補（280〜315 pt）に 10 pt はみ出すが、右の段には入らない。
    d.path(60, 145, 230, 50);
    let input = d.build();
    let order = test_flow::reading_order(&input);
    assert_eq!(
        first_words(column_texts(&input, &order)),
        left_and_right(8, 13)
    );
}

#[test]
fn 隣の段の本文と縦に重なる_pathbox_と_imageref_は両方の段に入り込んでも全幅の帯にしない() {
    for image in [false, true] {
        let mut d = Doc::new();
        d.page(595, 842);
        figure_in_left_column(&mut d);
        // クリップの外まで広がった外接矩形。右の段の本文の行に重なる。
        if image {
            d.image(40, 145, 360, 50);
        } else {
            d.path(40, 145, 360, 50);
        }
        let input = d.build();
        let order = test_flow::reading_order(&input);
        assert_eq!(
            first_words(column_texts(&input, &order)),
            left_and_right(8, 13),
            "image: {image}"
        );
    }
}

#[test]
fn 両方の段に段の幅の_4_分の_1_以上入り込み隣に本文のない_pathbox_と_imageref_は全幅の帯にする() {
    for image in [false, true] {
        let mut d = Doc::new();
        d.page(595, 842);
        two_columns(&mut d, 100, 6, "a");
        // 2 段にわたる図。左右の段にそれぞれ 4 分の 1（57.5 pt）を少し超えて入り込み、中のラベルは段の境を横切らない。
        if image {
            d.image(220, 180, 155, 50);
        } else {
            d.path(220, 180, 155, 50);
        }
        d.text("left", 230, 210).text("right", 330, 210);
        two_columns(&mut d, 260, 6, "b");
        let input = d.build();
        let order = test_flow::reading_order(&input);
        let texts = first_words(column_texts(&input, &order));
        assert_eq!(texts.len(), 5, "image: {image}");
        assert_eq!(texts[0][0], "aL1");
        assert_eq!(texts[1][0], "aR1");
        assert_eq!(texts[2], vec!["left right"], "image: {image}");
        assert!(order.columns[2].full_width);
        assert_eq!(texts[3][0], "bL1");
        assert_eq!(texts[4][0], "bR1");
    }
}

#[test]
fn 段の境の候補に_1_pt_以内だけ入り込む行は候補を横切らない() {
    // LLaMA（arXiv 2302.13971v1）の 3 ページ目で、右の段のキャプションの行が候補の右端より 2/64 pt 左から始まり、
    // 左の段の行と 1 つの全幅の帯に入って交互に並んだ（2026-12-07）。
    let gap = XRange {
        start: 291 * PT,
        end: 305 * PT,
    };
    let line = |x: i32, right: i32| Rect {
        x,
        y: 0,
        w: right - x,
        h: PT,
    };
    assert!(!gap.crosses(&line(305 * PT - 2, 526 * PT)));
    assert!(!gap.crosses(&line(70 * PT, 291 * PT + PT)));
    assert!(gap.crosses(&line(305 * PT - PT - 1, 526 * PT)));
    assert!(gap.crosses(&line(70 * PT, 526 * PT)));
}

#[test]
fn 段の幅より少し広い表の罫線が段間に入り込んでも全幅の帯にしない() {
    // LLaMA（arXiv 2302.13971v1）の 10 ページの表 13：左の段の表の罫線が段間に 2.6 pt 入り込み、
    // 同じ高さの右の段の最初の行が表の見出しの行と 1 つの全幅の帯に入った（2026-12-07）。
    let mut d = Doc::new();
    d.page(595, 842);
    two_columns(&mut d, 100, 6, "");
    // 左の段（50〜280 pt）の表の罫線を 290 pt まで引き、1 行目の行の中心（97.5 pt）にかかる高さに置く。
    d.rule(50, 97, 240);
    let input = d.build();
    let order = test_flow::reading_order(&input);
    assert_eq!(
        first_words(column_texts(&input, &order)),
        vec![
            (1..=6).map(|r| format!("L{r}")).collect::<Vec<_>>(),
            (1..=6).map(|r| format!("R{r}")).collect(),
        ]
    );
}

/// 1 段のページ（幅 612 pt、本文 108〜503 pt）の右に寄せた図（wrapfigure）と表（wraptable）。
/// DPO（arXiv 2305.18290v3）の 27 ページと 10 ページの配置を写したもの（2026-12-07）。
/// 図の左の本文の行は 108〜268 pt、図と表は 277〜504 pt。下の段落の行は 378 pt までの短い行で、
/// ページの x のヒストグラムでは覆う行が最も少ない区間が図の右にでき、段の境の候補が見つからない（DPO の 27 ページと同じ）。
fn wrap_figure_page(image: bool) -> Input {
    let mut d = Doc::new();
    d.page(612, 792);
    for r in 0..3 {
        d.text(&format!("{:x<79}", format!("a{r}")), 108, 100 + r * 11);
    }
    if image {
        d.image(277, 135, 227, 120);
    } else {
        // 表の罫線（上、見出しの下、下）とセルの行。
        d.rule(277, 135, 227)
            .rule(277, 150, 227)
            .rule(277, 255, 227);
        for r in 0..8 {
            d.text("cell 1 2 3", 290, 165 + r * 11);
        }
    }
    for r in 0..12 {
        d.text(&format!("{:x<32}", format!("w{r}")), 108, 145 + r * 11);
    }
    d.text("Figure 1: A wrapped float.", 277, 265);
    d.text("Its second caption line.", 277, 276);
    for r in 0..3 {
        d.text(&format!("{:x<54}", format!("b{r}")), 108, 290 + r * 11);
    }
    d.build()
}

#[test]
fn 一段のページの右に寄せた図と表は横の本文と図の側の段に分ける() {
    for image in [true, false] {
        let input = wrap_figure_page(image);
        let order = test_flow::reading_order(&input);
        let texts = first_words(column_texts(&input, &order));
        assert_eq!(texts.len(), 4, "image: {image}: {texts:?}");
        assert_eq!(texts[0], vec!["a0", "a1", "a2"]);
        assert_eq!(texts[1].len(), 12, "image: {image}: {texts:?}");
        assert!(texts[1].iter().all(|t| t.starts_with('w')));
        let caption = texts[2].iter().position(|t| t.starts_with("Figure 1"));
        assert!(caption.is_some(), "image: {image}: {:?}", texts[2]);
        assert_eq!(texts[3], vec!["b0", "b1", "b2"]);
        assert!(order.columns[0].full_width);
        assert!(!order.columns[1].full_width);
        assert!(!order.columns[2].full_width);
    }
}

#[test]
fn 横に本文が_5_行に満たない図は回り込みにしない() {
    let mut d = Doc::new();
    d.page(612, 792);
    for r in 0..3 {
        d.text(&format!("a{r}{:x<77}", ""), 108, 100 + r * 11);
    }
    d.image(276, 135, 228, 40);
    for r in 0..3 {
        d.text(&format!("w{r}{:x<30}", ""), 108, 145 + r * 11);
    }
    d.text("Figure 1: A float.", 276, 185);
    let input = d.build();
    let order = test_flow::reading_order(&input);
    assert_eq!(order.columns.len(), 1);
    assert!(order.columns[0].full_width);
}

proptest! {
    // 設計書 14 章「読み順と段落」：帯と段に分けても、断片の字形を落とさず重ねない。
    #[test]
    fn 帯と段に分けても断片の字形をちょうど_1_回ずつ含む(input in arbitrary_input()) {
        let body = lines::body_font_size(&input);
        for p in 0..input.pages.len() {
            let (ls, outside) = lines::build_page_lines(&input, p);
            let mut expected: Vec<usize> = ls.iter().flat_map(|l| l.glyphs.iter().copied()).collect();
            expected.sort_unstable();
            let layout = layout_page(&input, p, ls, outside, body);
            let mut got: Vec<usize> = layout
                .bands
                .iter()
                .flat_map(|b| b.columns.iter())
                .flat_map(|c| c.lines.iter())
                .flat_map(|l| l.glyphs.iter().copied())
                .collect();
            got.sort_unstable();
            prop_assert_eq!(got, expected);
        }
    }
}
