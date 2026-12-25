// 図の範囲、キャプション、描く画素数の頭打ち（設計書 7 章「図の範囲」「描く画素数」、14 章「図と画像」）。
// fixtures/tex/figures.tex の配置は pdf.js で測った値を写し、fixtures にない形は同じ組み方（article、10 pt）に合わせて作る。

use super::test_page::{BOLD, PageBuilder, REGULAR, body_lines, join, rect_pt};
use super::*;
use crate::test_support::{one_page_input, push_glyph};
use crate::types::{ColumnLines, Line, PT};

const BODY: i32 = 10 * PT;

fn head(text: &str) -> Option<(CaptionKind, String, bool)> {
    parse_caption_head(text.as_bytes()).map(|h| {
        (
            h.kind,
            String::from_utf8(h.number).expect("UTF-8"),
            h.delimited,
        )
    })
}

#[test]
fn キャプションの始まりの形と番号を読む() {
    assert_eq!(
        head("Figure 3: Results"),
        Some((CaptionKind::Figure, "3".into(), true))
    );
    assert_eq!(
        head("Fig. A.1. Appendix"),
        Some((CaptionKind::Figure, "A.1".into(), true))
    );
    assert_eq!(
        head("Table 2a — x"),
        Some((CaptionKind::Table, "2a".into(), true))
    );
    assert_eq!(
        head("Figure S1 | x"),
        Some((CaptionKind::Figure, "S1".into(), true))
    );
    assert_eq!(
        head("TABLE IV"),
        Some((CaptionKind::Table, "IV".into(), true))
    );
    assert_eq!(
        head("Figure 3 shows the result"),
        Some((CaptionKind::Figure, "3".into(), false))
    );
}

#[test]
fn 語の続きや番号のない行はキャプションの始まりにしない() {
    assert_eq!(head("Figures 3 and 4"), None);
    assert_eq!(head("Figure Captions"), None);
    assert_eq!(head("Tables: x"), None);
    assert_eq!(head("In Figure 3: x"), None);
}

#[test]
fn 合字を構成する文字に分ける() {
    assert_eq!(
        decompose_ligatures("e\u{FB03}cient \u{FB01}t".as_bytes()),
        b"efficient fit".to_vec()
    );
}

#[test]
fn 区切りのない番号は太字の見出しのあとに太字でない字形が続くときだけキャプションにする() {
    let mut b = PageBuilder::new(1);
    let bold = b.line_runs(0, 72, 100, 10, &[("Figure 3", BOLD), (" Results", REGULAR)]);
    let plain = b.line(0, 72, 120, 10, "Figure 3 shows the result");
    let (input, _) = b.finish();
    assert_eq!(
        caption_start(&input, &bold),
        Some((CaptionKind::Figure, b"3".to_vec()))
    );
    assert_eq!(caption_start(&input, &plain), None);
}

/// fixtures/pdf/figures.pdf の 1 ページ目：キャプションのない画像、見出し、本文、図 1（64 × 64 px の画像）、
/// 行頭に `Figure 3 shows` がある段落。座標は pdf.js で測った値（2026-12-04）を pt の整数に丸めたもの。
/// 本文の行は左端を 72 pt にそろえ、段落の字下げ（15 pt）だけを写す。
fn figures_page1() -> (Input, ReadingOrder) {
    let mut b = PageBuilder::new(1);
    let lines = join(vec![
        vec![b.line_runs(0, 134, 354, 14, &[("1 Introduction", BOLD)])],
        body_lines(&mut b, 0, 375, 4),
        vec![b.line(
            0,
            188,
            589,
            10,
            "Figure 1: A raster image drawn larger than its pixels.",
        )],
        body_lines(&mut b, 0, 613, 3),
        vec![b.line(
            0,
            87,
            649,
            10,
            "Figure 3 shows a label drawn over the image, and this line must",
        )],
        body_lines(&mut b, 0, 661, 2),
    ]);
    b.column(0, lines);
    b.image(0, rect_pt(263, 236, 85, 85), 64, 64);
    b.image(0, rect_pt(235, 425, 142, 142), 64, 64);
    b.finish()
}

#[test]
fn キャプションの上の画像だけの図は画像の矩形を範囲にし元の画素数で頭打ちにする() {
    let (input, order) = figures_page1();
    let figs = find_figures(&input, &order, BODY);
    let fig1 = figs
        .iter()
        .find(|f| f.number.as_deref() == Some(b"1".as_slice()))
        .expect("図 1");
    assert_eq!(fig1.rect, rect_pt(235, 425, 142, 142));
    assert_eq!(fig1.caption.len(), 1);
    assert_eq!(fig1.pixel_cap, Some((64, 64)));
}

#[test]
fn キャプションのない大きな画像を番号のない図にする() {
    let (input, order) = figures_page1();
    let figs = find_figures(&input, &order, BODY);
    assert_eq!(figs.len(), 2);
    assert_eq!(figs[0].rect, rect_pt(263, 236, 85, 85));
    assert_eq!(figs[0].number, None);
    assert!(figs[0].caption.is_empty());
}

#[test]
fn 本文の行頭の_figure_3_shows_はキャプションにしない() {
    let (input, order) = figures_page1();
    let figs = find_figures(&input, &order, BODY);
    let numbers: Vec<Option<Vec<u8>>> = figs.iter().map(|f| f.number.clone()).collect();
    assert_eq!(numbers, vec![None, Some(b"1".to_vec())]);
}

/// fixtures/pdf/figures.pdf の 2 ページ目：枠の外に目盛りの数字と軸の名前がある pgfplots の図 2 と、
/// 画像に白い枠と文字を重ねた図 3。座標は pdf.js で測った値（2026-12-04）を pt の整数に丸めたもの。
fn figures_page2() -> (Input, ReadingOrder) {
    let mut b = PageBuilder::new(1);
    let mut lines = vec![
        b.line(0, 316, 136, 10, "(a)"),
        b.line(0, 237, 158, 10, "1"),
        b.line(0, 229, 193, 10, "0.5"),
        b.line(0, 237, 229, 10, "0"),
    ];
    for (x, t) in [
        (256, "0"),
        (281, "2"),
        (307, "4"),
        (332, "6"),
        (358, "8"),
        (381, "10"),
    ] {
        lines.push(b.line(0, x, 240, 10, t));
    }
    lines.push(b.line(0, 308, 254, 10, "Epoch"));
    lines.push(b.line(0, 135, 281, 10, "Figure 2: A vector plot."));
    lines.push(b.line(0, 294, 355, 10, "Label"));
    lines.push(b.line(
        0,
        164,
        430,
        10,
        "Figure 3: A low resolution image with a text label drawn over it.",
    ));
    lines.push(b.line_runs(0, 134, 462, 14, &[("A More figures", BOLD)]));
    lines.extend(body_lines(&mut b, 0, 484, 5));
    b.column(0, lines);
    b.path(0, rect_pt(245, 148, 154, 83));
    b.path(0, rect_pt(258, 155, 128, 69));
    b.image(0, rect_pt(249, 295, 113, 113), 64, 64);
    b.path(0, rect_pt(290, 345, 31, 14));
    b.finish()
}

#[test]
fn ベクターの図は_path_box_と枠の外の目盛りの数字と軸の名前を含めた範囲にする() {
    let (input, order) = figures_page2();
    let figs = find_figures(&input, &order, BODY);
    assert_eq!(figs.len(), 2);
    assert_eq!(figs[0].number, Some(b"2".to_vec()));
    // 左端は `0.5` の左端（229 pt）、上端は `(a)` の上端（136 pt − 10 pt × 0.7）、
    // 右端は枠の右端（399 pt）、下端は `Epoch` の下端（254 pt + 10 pt × 0.2）。
    // `Epoch` は枠から 16 pt 離れ、2 回目に目盛りの数字から測って足す。
    assert_eq!(
        figs[0].rect,
        Rect {
            x: 14656,
            y: 8256,
            w: 25536 - 14656,
            h: 16384 - 8256
        }
    );
    assert_eq!(figs[0].pixel_cap, None);
}

#[test]
fn 画像に枠と文字を重ねた図は画像の矩形を範囲にし元の画素数で頭打ちにしない() {
    let (input, order) = figures_page2();
    let figs = find_figures(&input, &order, BODY);
    assert_eq!(figs[1].number, Some(b"3".to_vec()));
    assert_eq!(figs[1].rect, rect_pt(249, 295, 113, 113));
    assert_eq!(figs[1].pixel_cap, None);
}

#[test]
fn 図の範囲の字形を読み順から外し範囲ごとに数える() {
    let (input, mut order) = figures_page2();
    let figs = find_figures(&input, &order, BODY);
    let removed = remove_region_glyphs(&input, &mut order, &figs);
    // 図 2：`(a)` の 3 字、縦の目盛りの 5 字、横の目盛りの 7 字、`Epoch` の 5 字。図 3：`Label` の 5 字。
    assert_eq!(removed, vec![20, 5]);
    // 残るのは見出しと本文の 6 行（キャプションの行も Region::caption に移したので外す）。
    assert_eq!(order.columns[0].lines.len(), 6);
}

#[test]
fn ロゴの大きさの画像とヘッダーの画像はキャプションのない図にしない() {
    let mut b = PageBuilder::new(1);
    let lines = body_lines(&mut b, 0, 600, 5);
    b.column(0, lines);
    let big = rect_pt(72, 200, 200, 100);
    b.image(0, big, 800, 400);
    b.image(0, rect_pt(72, 400, 20, 20), 32, 32);
    b.image(0, rect_pt(72, 10, 100, 30), 300, 90);
    let (input, order) = b.finish();
    let figs = find_figures(&input, &order, BODY);
    assert_eq!(figs.len(), 1);
    assert_eq!(figs[0].rect, big);
    assert_eq!(figs[0].pixel_cap, Some((800, 400)));
}

#[test]
fn キャプションの上に要素がなければ下を探す() {
    let mut b = PageBuilder::new(1);
    let lines = join(vec![
        body_lines(&mut b, 0, 64, 5),
        vec![b.line(0, 72, 130, 10, "Figure 1. A caption above.")],
        body_lines(&mut b, 0, 260, 5),
    ]);
    b.column(0, lines);
    let image = rect_pt(150, 140, 200, 100);
    b.image(0, image, 64, 64);
    let (input, order) = b.finish();
    let figs = find_figures(&input, &order, BODY);
    assert_eq!(figs.len(), 1);
    assert_eq!(figs[0].rect, image);
}

#[test]
fn 縦に並んだ_2_つの図はそれぞれのキャプションの上の画像だけを範囲にする() {
    let mut b = PageBuilder::new(1);
    let lines = join(vec![
        vec![b.line(0, 72, 195, 10, "Figure 1: Upper.")],
        vec![b.line(0, 72, 305, 10, "Figure 2: Lower.")],
        body_lines(&mut b, 0, 330, 5),
    ]);
    b.column(0, lines);
    let upper = rect_pt(150, 100, 200, 80);
    let lower = rect_pt(150, 210, 200, 80);
    b.image(0, upper, 64, 64);
    b.image(0, lower, 64, 64);
    let (input, order) = b.finish();
    let figs = find_figures(&input, &order, BODY);
    assert_eq!(figs.len(), 2);
    assert_eq!(
        (figs[0].rect, figs[0].number.clone()),
        (upper, Some(b"1".to_vec()))
    );
    assert_eq!(
        (figs[1].rect, figs[1].number.clone()),
        (lower, Some(b"2".to_vec()))
    );
}

#[test]
fn 図のすぐ上の表の罫線は図につながない() {
    let mut b = PageBuilder::new(1);
    let lines = join(vec![
        vec![b.line(0, 72, 100, 10, "Table 1: Numbers.")],
        vec![b.line(0, 160, 116, 9, "a b")],
        vec![b.line(0, 160, 132, 9, "1 2")],
        vec![b.line(0, 160, 144, 9, "3 4")],
        vec![b.line(0, 160, 156, 9, "5 6")],
        vec![b.line(0, 72, 290, 10, "Figure 1: Image.")],
        body_lines(&mut b, 0, 320, 5),
    ]);
    b.column(0, lines);
    b.rule(0, rect_pt(150, 106, 200, 1));
    b.rule(0, rect_pt(150, 120, 200, 1));
    b.rule(0, rect_pt(150, 160, 200, 1));
    let image = rect_pt(150, 170, 200, 100);
    b.image(0, image, 64, 64);
    let (input, order) = b.finish();
    let figs = find_figures(&input, &order, BODY);
    assert_eq!(figs.len(), 1);
    assert_eq!(figs[0].rect, image);
}

#[test]
fn ヘッダーの線は図につながない() {
    let mut b = PageBuilder::new(1);
    let lines = join(vec![
        vec![b.line(0, 72, 175, 10, "Figure 1: Top of the page.")],
        body_lines(&mut b, 0, 200, 5),
    ]);
    b.column(0, lines);
    b.rule(0, rect_pt(72, 40, 345, 1));
    let image = rect_pt(150, 60, 200, 100);
    b.image(0, image, 64, 64);
    let (input, order) = b.finish();
    let figs = find_figures(&input, &order, BODY);
    assert_eq!(figs.len(), 1);
    assert_eq!(figs[0].rect, image);
}

#[test]
fn 要素の見つからないキャプションは図にせず行を残す() {
    let mut b = PageBuilder::new(1);
    let lines = join(vec![
        body_lines(&mut b, 0, 64, 5),
        vec![b.line(0, 72, 130, 10, "Figure 1: Nothing here.")],
        body_lines(&mut b, 0, 150, 5),
    ]);
    b.column(0, lines);
    let (input, order) = b.finish();
    assert!(find_figures(&input, &order, BODY).is_empty());
}

#[test]
fn キャプションは段落と同じ条件で続く行までにする() {
    let mut b = PageBuilder::new(1);
    let lines = join(vec![
        vec![b.line(0, 72, 300, 10, "Figure 1: A long caption that")],
        vec![b.line(0, 72, 312, 10, "continues here.")],
        body_lines(&mut b, 0, 340, 5),
    ]);
    b.column(0, lines);
    b.image(0, rect_pt(122, 130, 200, 150), 64, 64);
    let (input, order) = b.finish();
    let figs = find_figures(&input, &order, BODY);
    assert_eq!(figs[0].caption.len(), 2);
}

#[test]
fn 範囲ごとに外した字形の数を返しキャプションの字形は数えずに外す() {
    let mut input = one_page_input();
    push_glyph(&mut input, "b", 200 * PT, 100 * PT);
    push_glyph(&mut input, "c", 400 * PT, 100 * PT);
    input.pages[0].glyphs.len = input.glyphs.len();
    let mut order = ReadingOrder {
        columns: vec![ColumnLines {
            lines: vec![Line {
                glyphs: vec![0, 1, 2],
                ..Line::default()
            }],
            ..ColumnLines::default()
        }],
        ..ReadingOrder::default()
    };
    let figure = Region {
        rect: Rect {
            x: 190 * PT,
            y: 0,
            w: 20 * PT,
            h: 200 * PT,
        },
        caption: vec![Line {
            glyphs: vec![2],
            ..Line::default()
        }],
        ..Region::default()
    };
    let empty = Region::default();
    let counts = remove_region_glyphs(&input, &mut order, &[figure, empty]);
    assert_eq!(counts, vec![1, 0]);
    assert_eq!(order.columns[0].lines[0].glyphs, vec![0]);
}

#[test]
fn 段間に中心がある全幅の本文の行も左の段のキャプションの仕切りにする() {
    // 2 段組みのページで、全幅の本文の上の画像を、その下の左の段のキャプションにつながない。
    let mut b = PageBuilder::new(1);
    let full: Vec<Line> = (0..3)
        .map(|k| b.line(0, 72, 200 + 12 * k, 10, &"x".repeat(90)))
        .collect();
    b.column(0, full);
    let mut left = vec![b.line(0, 72, 300, 10, "Figure 1: Left.")];
    left.extend((0..5).map(|k| b.line(0, 72, 330 + 12 * k, 10, &"x".repeat(40))));
    b.column(0, left);
    b.image(0, rect_pt(80, 100, 150, 80), 64, 64);
    let (input, order) = b.finish();
    let figs = find_figures(&input, &order, BODY);
    assert_eq!(figs.len(), 1);
    assert_eq!(figs[0].number, None);
}

#[test]
fn 空白だけの字形は太字の判定で読み飛ばす() {
    let mut input = Input {
        pages: vec![crate::types::PageInfo {
            width: 595 * PT,
            height: 842 * PT,
            ..crate::types::PageInfo::default()
        }],
        fonts: vec![
            crate::types::Font::default(),
            crate::types::Font {
                flags: crate::types::FONT_BOLD,
                ..crate::types::Font::default()
            },
        ],
        ..Input::default()
    };
    // `Figure 3` と直後の空白が太字、`Overview` が太字でない。
    let parts = [
        ("F", 1),
        ("i", 1),
        ("g", 1),
        ("u", 1),
        ("r", 1),
        ("e", 1),
        (" ", 0),
        ("3", 1),
        (" ", 1),
        ("O", 0),
        ("v", 0),
    ];
    for (k, (t, font)) in parts.iter().enumerate() {
        push_glyph(&mut input, t, (72 + 6 * k as i32) * PT, 100 * PT);
        if let Some(g) = input.glyphs.last_mut() {
            g.font_id = *font;
        }
    }
    input.pages[0].glyphs.len = input.glyphs.len();
    let line = lines::make_line(&input, 0, (0..input.glyphs.len()).collect()).expect("行");
    assert_eq!(
        caption_start(&input, &line),
        Some((CaptionKind::Figure, b"3".to_vec()))
    );
}

#[test]
fn 段の行が短いキャプションだけでも読み順の段の端までの要素を図にする() {
    // 図だけのページ：中央揃えの短いキャプションの上に、左右 2 枚のパネルがある。
    // パネルの横の中心はキャプションの行の端の外にあるが、読み順の段（72〜523 pt）の中にある。
    let mut b = PageBuilder::new(1);
    let cap = vec![b.line(0, 270, 400, 10, "Figure 1: Two.")];
    b.column_span(0, cap, 72, 523);
    b.image(0, rect_pt(80, 200, 170, 150), 64, 64);
    b.image(0, rect_pt(345, 200, 170, 150), 64, 64);
    let (input, order) = b.finish();
    let figs = find_figures(&input, &order, BODY);
    assert_eq!(figs.len(), 1);
    assert_eq!(figs[0].number.as_deref(), Some(b"1".as_slice()));
    assert_eq!(figs[0].rect, rect_pt(80, 200, 435, 150));
}

#[test]
fn 全幅の段では行の端の外にあるページの中の要素も図にする() {
    // 全幅の段で、行は中央の短いキャプションだけ、左右のパネルは本文の版面（72〜523 pt）の外まで広がる。
    let mut b = PageBuilder::new(1);
    let cap = vec![b.line(0, 270, 400, 10, "Figure 1: Wide.")];
    b.column_full(0, cap);
    b.image(0, rect_pt(40, 200, 200, 150), 64, 64);
    b.image(0, rect_pt(355, 200, 200, 150), 64, 64);
    let (input, order) = b.finish();
    let figs = find_figures(&input, &order, BODY);
    assert_eq!(figs.len(), 1);
    assert_eq!(figs[0].number.as_deref(), Some(b"1".as_slice()));
    assert_eq!(figs[0].rect, rect_pt(40, 200, 515, 150));
}

#[test]
fn キャプションの行の端と重ならない見出しも探す横の範囲と重なれば仕切りにする() {
    // 左寄せの見出しは中央の短いキャプションの行と横に重ならないが、探す横の範囲（読み順の段 72〜523 pt）とは重なる。
    // 見出しの上の画像は、見出しを越えてキャプションにつながない。
    let mut b = PageBuilder::new(1);
    let lines = vec![
        b.line_runs(0, 72, 250, 12, &[("2 Method", BOLD)]),
        b.line(0, 270, 400, 10, "Figure 1: Short."),
    ];
    b.column_span(0, lines, 72, 523);
    b.image(0, rect_pt(80, 100, 420, 100), 64, 64);
    let (input, order) = b.finish();
    let figs = find_figures(&input, &order, BODY);
    assert_eq!(figs.len(), 1);
    assert_eq!(figs[0].number, None);
}

#[test]
fn 見出しの太字の判定は空白だけの字形を読み飛ばす() {
    let mut input = Input {
        pages: vec![crate::types::PageInfo {
            width: 595 * PT,
            height: 842 * PT,
            ..crate::types::PageInfo::default()
        }],
        fonts: vec![
            crate::types::Font::default(),
            crate::types::Font {
                flags: crate::types::FONT_BOLD,
                ..crate::types::Font::default()
            },
        ],
        ..Input::default()
    };
    // `2`、`Method` が太字で、間の空白だけが太字でない。
    for (k, (t, font)) in [("2", 1), (" ", 0), ("M", 1), ("e", 1), ("t", 1)]
        .iter()
        .enumerate()
    {
        push_glyph(&mut input, t, (72 + 6 * k as i32) * PT, 100 * PT);
        if let Some(g) = input.glyphs.last_mut() {
            g.font_id = *font;
        }
    }
    input.pages[0].glyphs.len = input.glyphs.len();
    let line = lines::make_line(&input, 0, (0..input.glyphs.len()).collect()).expect("行");
    assert!(heading_like(&input, &line, BODY, 0));
}

#[test]
fn 数字で始まる語は見出しの番号の形にしない() {
    assert!(heading_number_form(b"3 Method"));
    assert!(heading_number_form(b"3.2. Data"));
    assert!(!heading_number_form(b"3D mesh"));
    assert!(!heading_number_form(b"10ms latency"));
}

mod safety {
    // 設計書 14 章「安全性」：どんな入力でも panic しない。字形 1 つずつを行にした読み順に、
    // 無作為な Rule、PathBox、ImageRef と、キャプションの始まりの形の行を混ぜる。
    use super::super::*;
    use crate::tables::{build_table, find_tables};
    use crate::test_support::arbitrary_input;
    use crate::types::{ColumnLines, ImageRef, PT, PathBox, Rule, Span};
    use proptest::prelude::*;

    fn rects() -> impl Strategy<Value = Vec<Rect>> {
        prop::collection::vec(
            (0i32..600, 0i32..850, 0i32..300, 0i32..300).prop_map(|(x, y, w, h)| Rect {
                x: x * PT,
                y: y * PT,
                w: w * PT,
                h: h * PT,
            }),
            0..12,
        )
    }

    proptest! {
        #[test]
        fn どんな入力でも_panic_しない(
            mut input in arbitrary_input(),
            rules in rects(),
            paths in rects(),
            images in rects(),
            body in 1i32..20,
        ) {
            let n = input.pages.len();
            input.rules = rules.into_iter().map(|rect| Rule { rect }).collect();
            input.paths = paths.into_iter().map(|rect| PathBox { rect }).collect();
            input.images = images
                .into_iter()
                .enumerate()
                .map(|(i, rect)| ImageRef { id: i as i32, rect, pixel_width: rect.w / PT, pixel_height: rect.h / PT })
                .collect();
            for (p, info) in input.pages.iter_mut().enumerate() {
                let take = |len: usize| if p == 0 { Span { start: 0, len } } else { Span { start: len, len: 0 } };
                info.rules = take(input.rules.len());
                info.paths = take(input.paths.len());
                info.images = take(input.images.len());
            }
            let mut order = ReadingOrder::default();
            for p in 0..n {
                let lines: Vec<Line> = input.pages[p]
                    .glyphs
                    .range()
                    .filter_map(|gi| lines::make_line(&input, p, vec![gi]))
                    .collect();
                order.columns.push(ColumnLines { page: p, lines, ..ColumnLines::default() });
            }
            let body = body * PT;
            let figures = find_figures(&input, &order, body);
            let tables = find_tables(&input, &order, &figures, body);
            for t in &tables {
                let _ = build_table(&input, t, body);
            }
            let mut all = figures.clone();
            all.extend(tables);
            let removed = remove_region_glyphs(&input, &mut order, &all);
            prop_assert_eq!(removed.len(), all.len());
        }
    }

    proptest! {
        #[test]
        fn キャプションと要素を無作為に置いても_panic_しない(
            lines in prop::collection::vec((0usize..5, 40i32..800, 50i32..300), 0..20),
            rules in rects(),
            paths in rects(),
            images in rects(),
        ) {
            use crate::figures::test_page::{PageBuilder, body_line};
            const TEXTS: [&str; 4] = ["Figure 1: a", "Table 2: b", "a b c", "FIG. IV"];
            let mut b = PageBuilder::new(1);
            let mut sorted = lines;
            sorted.sort_by_key(|(_, y, _)| *y);
            let made: Vec<Line> = sorted
                .into_iter()
                .map(|(k, y, x)| match TEXTS.get(k) {
                    Some(t) => b.line(0, x, y, 10, t),
                    None => body_line(&mut b, 0, y),
                })
                .collect();
            b.column(0, made);
            for r in rules { b.rule(0, r); }
            for r in paths { b.path(0, r); }
            for r in images { b.image(0, r, r.w / PT, r.h / PT); }
            let (input, mut order) = b.finish();
            let figures = find_figures(&input, &order, 10 * PT);
            let tables = find_tables(&input, &order, &figures, 10 * PT);
            for t in &tables {
                let _ = build_table(&input, t, 10 * PT);
            }
            let mut all = figures.clone();
            all.extend(tables);
            let removed = remove_region_glyphs(&input, &mut order, &all);
            prop_assert_eq!(removed.len(), all.len());
        }
    }
}

#[test]
fn 段の中の図の外接矩形が隣の段に広がっても図の範囲は隣の段の行の手前で切る() {
    let mut b = PageBuilder::new(1);
    // 左の段（50〜280 pt）：図のキャプションと、その下の本文。
    let mut left = vec![b.line(0, 50, 200, 10, "Figure 1: A clipped curve.")];
    left.extend((0..5).map(|k| b.line(0, 50, 230 + 12 * k, 10, &"x".repeat(46))));
    // 右の段（315〜545 pt）：図の高さに並ぶ本文。
    let right: Vec<Line> = (0..6)
        .map(|k| b.line(0, 315, 120 + 12 * k, 10, &"y".repeat(46)))
        .collect();
    b.column(0, left);
    b.column(0, right.clone());
    // クリップのパスで切っていない曲線の外接矩形。左はページの外から、右は右の段の本文まで広がる。
    b.path(0, rect_pt(-100, 110, 550, 75));
    let (input, order) = b.finish();
    let regions = find_figures(&input, &order, BODY);
    assert_eq!(regions.len(), 1);
    let r = regions[0].rect;
    // 左に段はないのでページの左端で、右は右の段の行の左端で切る（キャプションの段の行の端では切らない）。
    assert!(r.x >= 0 && r.right() <= 315 * PT, "{r:?}");
    for line in &right {
        assert!(
            !overlaps(&line.bbox, &r),
            "右の段の行 {:?} が図に入った",
            line.bbox
        );
    }
}

#[test]
fn 段の幅より少し広い画像は隣に行がなければ図の範囲を切り落とさない() {
    // 段の行は 72〜417 pt。画像は段の幅より 5% 広く、左右に 9 pt ずつはみ出す。隣の段はない。
    let mut b = PageBuilder::new(1);
    let lines = join(vec![
        vec![b.line(0, 72, 330, 10, "Figure 1: A wide image.")],
        body_lines(&mut b, 0, 350, 5),
    ]);
    b.column(0, lines);
    b.image(0, rect_pt(63, 200, 363, 110), 64, 64);
    let (input, order) = b.finish();
    let figs = find_figures(&input, &order, BODY);
    assert_eq!(figs.len(), 1);
    assert_eq!(figs[0].number.as_deref(), Some(b"1".as_slice()));
    assert_eq!(figs[0].rect, rect_pt(63, 200, 363, 110));
}

#[test]
fn 段の行が短いキャプションだけでも広い画像を図の範囲で切り落とさない() {
    // 図だけのページ：読み順の段の端は短いキャプションの行の端と同じで、その上に広い画像がある。
    let mut b = PageBuilder::new(1);
    let cap = vec![b.line(0, 250, 400, 10, "Figure 2: Short.")];
    b.column(0, cap);
    b.image(0, rect_pt(100, 200, 395, 150), 64, 64);
    let (input, order) = b.finish();
    let figs = find_figures(&input, &order, BODY);
    assert_eq!(figs.len(), 1);
    assert_eq!(figs[0].number.as_deref(), Some(b"2".as_slice()));
    assert_eq!(figs[0].rect, rect_pt(100, 200, 395, 150));
}

#[test]
fn 外接矩形が上の見出しとキャプションの下まで広がっても図の範囲は見出しとキャプションの間に切る() {
    // クリップで切っていない曲線の外接矩形が、上は見出しの上まで、下はキャプションとその下の本文まで広がる。
    let mut b = PageBuilder::new(1);
    let heading = b.line_runs(0, 72, 100, 12, &[("2 Method", BOLD)]);
    let cap = b.line(0, 72, 250, 10, "Figure 1: A curve.");
    let lines = join(vec![
        vec![heading.clone(), cap.clone()],
        body_lines(&mut b, 0, 270, 5),
    ]);
    b.column(0, lines);
    b.path(0, rect_pt(72, 40, 300, 300));
    let (input, order) = b.finish();
    let figs = find_figures(&input, &order, BODY);
    assert_eq!(figs.len(), 1);
    let r = figs[0].rect;
    let margin = Coord::try_from(thresholds::FIGURE_CLIP_TEXT_MARGIN.of(BODY)).expect("余白");
    assert_eq!(
        (r.x, r.y, r.right(), r.bottom()),
        (
            72 * PT,
            heading.bbox.bottom(),
            372 * PT,
            cap.bbox.y - margin
        )
    );
}

#[test]
fn キャプションの上を探した図の範囲はキャプションの上端から少し上で切る() {
    // 図の白い背景の矩形がキャプションの上端まで広がる。字のインクは字形の上端より少し上に出ることがあり、
    // 上端でちょうど切ると、描いた図の下端にキャプションの字の頭が写る。
    let mut b = PageBuilder::new(1);
    let cap = b.line(0, 72, 250, 10, "Figure 1: A curve.");
    let lines = join(vec![vec![cap.clone()], body_lines(&mut b, 0, 270, 5)]);
    b.column(0, lines);
    b.path(
        0,
        Rect {
            x: 72 * PT,
            y: 60 * PT,
            w: 300 * PT,
            h: cap.bbox.y - 60 * PT,
        },
    );
    let (input, order) = b.finish();
    let figs = find_figures(&input, &order, BODY);
    assert_eq!(figs.len(), 1);
    let margin = Coord::try_from(thresholds::FIGURE_CLIP_TEXT_MARGIN.of(BODY)).expect("余白");
    assert!(margin > 0);
    assert_eq!(figs[0].rect.bottom(), cap.bbox.y - margin);
    assert_eq!(figs[0].rect.y, 60 * PT);
}

#[test]
fn 図のすぐ上の段落の最後の短い行は図の範囲に入れない() {
    // 本文の行の続きのすぐ下に、同じ行間で字下げせずに始まる段落の最後の短い行がある。
    let mut b = PageBuilder::new(1);
    let body = body_lines(&mut b, 0, 60, 5);
    let short = b.line(0, 72, 120, 10, "short end.");
    let cap = b.line(0, 72, 250, 10, "Figure 1: A curve.");
    let lines = join(vec![body, vec![short.clone(), cap]]);
    b.column(0, lines);
    b.path(0, rect_pt(72, 40, 300, 200));
    let (input, order) = b.finish();
    let figs = find_figures(&input, &order, BODY);
    assert_eq!(figs.len(), 1);
    let r = figs[0].rect;
    assert_eq!((r.y, r.bottom()), (short.bbox.bottom(), 240 * PT));
    assert!(!overlaps(&short.bbox, &r), "{r:?}");
}

#[test]
fn 図の範囲はヘッダーとして除いた字形の下で切る() {
    // ランニングヘッダーは読み順から除かれ、仕切りの行にならない。外接矩形はその上まで広がる。
    let mut b = PageBuilder::new(1);
    let header = b.line(0, 72, 40, 8, "Running Head");
    let lines = join(vec![
        vec![b.line(0, 72, 250, 10, "Figure 1: Under the head.")],
        body_lines(&mut b, 0, 270, 5),
    ]);
    b.column(0, lines);
    b.path(0, rect_pt(72, 10, 300, 230));
    let (input, mut order) = b.finish();
    order.furniture = header.glyphs.clone();
    let figs = find_figures(&input, &order, BODY);
    assert_eq!(figs.len(), 1);
    assert_eq!(figs[0].rect.y, header.bbox.bottom());
}

#[test]
fn 隣の段の横の余白の行番号では図の範囲の上端を切らない() {
    // 左の段（50〜280 pt）の上に図があり、右の段（315〜545 pt）の横の余白に、上から 12% の範囲に入る行番号がある。
    // 行番号は数字だけの行として読み順から除かれ furniture に入るが、図の横の範囲には重ならない。
    let mut b = PageBuilder::new(1);
    let mut left = vec![b.line(0, 50, 200, 10, "Figure 1: At the top.")];
    left.extend((0..5).map(|k| b.line(0, 50, 230 + 12 * k, 10, &"x".repeat(46))));
    let right: Vec<Line> = (0..12)
        .map(|k| b.line(0, 315, 70 + 12 * k, 10, &"y".repeat(46)))
        .collect();
    let number = b.line(0, 555, 94, 8, "3");
    b.column(0, left);
    b.column(0, right);
    b.path(0, rect_pt(60, 60, 200, 120));
    let (input, mut order) = b.finish();
    order.furniture = number.glyphs.clone();
    let figs = find_figures(&input, &order, BODY);
    assert_eq!(figs.len(), 1);
    assert_eq!(figs[0].rect.y, 60 * PT, "{:?}", figs[0].rect);
}

#[test]
fn キャプションの下を探した図の範囲はキャプションの下端から始める() {
    // キャプションの下の曲線の外接矩形が、上はキャプションまで広がる。
    let mut b = PageBuilder::new(1);
    let cap = b.line(0, 72, 100, 10, "Figure 1: Above the curve.");
    b.column_span(0, vec![cap.clone()], 72, 523);
    b.path(0, rect_pt(72, 60, 300, 140));
    let (input, order) = b.finish();
    let figs = find_figures(&input, &order, BODY);
    assert_eq!(figs.len(), 1);
    let r = figs[0].rect;
    assert_eq!((r.y, r.bottom()), (cap.bbox.bottom(), 200 * PT));
}

#[test]
fn キャプションの下を探した図の範囲は下の仕切りの行の上端から少し上で切る() {
    // キャプションの下の曲線の外接矩形が、下は本文の行の中まで広がる。
    let mut b = PageBuilder::new(1);
    let cap = b.line(0, 72, 100, 10, "Figure 1: Above the curve.");
    let body = body_lines(&mut b, 0, 270, 5);
    let first = body[0].clone();
    b.column_span(0, join(vec![vec![cap.clone()], body]), 72, 523);
    b.path(0, rect_pt(72, 110, 300, 170));
    let (input, order) = b.finish();
    let figs = find_figures(&input, &order, BODY);
    assert_eq!(figs.len(), 1);
    let margin = Coord::try_from(thresholds::FIGURE_CLIP_TEXT_MARGIN.of(BODY)).expect("余白");
    let r = figs[0].rect;
    assert_eq!((r.y, r.bottom()), (110 * PT, first.bbox.y - margin));
}

/// 本文のフォントサイズで段の幅いっぱいに広がる、セルの間に大きな空きのある表の行（`Name` と 3 つの数）。
fn table_row(b: &mut PageBuilder, baseline: i32) -> Line {
    let mut glyphs = Vec::new();
    for (x, t) in [(72, "Name"), (200, "1.0"), (300, "2.0"), (400, "3.33333")] {
        glyphs.extend(b.line(0, x, baseline, 10, t).glyphs);
    }
    crate::lines::make_line(&b.input, 0, glyphs).expect("行")
}

#[test]
fn セルの間に大きな空きのある行は本文の段落の行とみなさず表を罫線から探せる() {
    // LLaMA（arXiv 2302.13971v1）の表 1 と表 2：本文と同じ大きさの表の行が段の幅いっぱいに広がる（2026-12-07）。
    let mut b = PageBuilder::new(1);
    let mut lines = body_lines(&mut b, 0, 100, 5);
    for k in 0..3 {
        lines.push(table_row(&mut b, 180 + 12 * k));
    }
    lines.push(b.line(0, 72, 230, 10, "Table 1: Numbers."));
    lines.extend(body_lines(&mut b, 0, 260, 5));
    b.column(0, lines);
    b.rule(0, rect_pt(72, 165, 345, 1));
    b.rule(0, rect_pt(72, 220, 345, 1));
    let (input, order) = b.finish();
    let ctx = PageCtx::new(&input, &order, 0, BODY);
    let barriers: Vec<bool> = ctx.lines.iter().map(|l| l.barrier).collect();
    assert_eq!(&barriers[5..8], &[false, false, false]);
    assert!(barriers[0] && barriers[1]);
    let tables = crate::tables::find_tables(&input, &order, &[], BODY);
    assert_eq!(tables.len(), 1);
    assert_eq!(tables[0].rect.y, 165 * PT);
}

/// 番号のない太字の大きい見出しのすぐ下の、見出しの下端に接するまで外接矩形が広がるベクターの図。
/// Transformer の論文（arXiv 1706.03762v7）の 13 ページの `Attention Visualizations` と図 3 の配置を写したもの（2026-12-07）。
fn plain_heading_page(heading_left: i32) -> (Input, ReadingOrder) {
    let mut b = PageBuilder::new(1);
    let lines = vec![
        b.line_runs(
            0,
            heading_left,
            82,
            12,
            &[("Attention Visualizations", BOLD)],
        ),
        b.line(0, 150, 200, 8, "word"),
        b.line(
            0,
            108,
            316,
            10,
            "Figure 3: An example of the attention mechanism.",
        ),
    ];
    b.column(0, lines);
    b.path(0, rect_pt(120, 84, 385, 218));
    b.finish()
}

#[test]
fn 段の左端から始まる番号のない太字の大きい見出しは図の範囲に入れない() {
    let (input, order) = plain_heading_page(108);
    let figs = find_figures(&input, &order, BODY);
    assert_eq!(figs.len(), 1);
    // 見出しの下端（ベースライン 82 pt + 12 pt × 0.2）より下から始める。
    assert!(
        figs[0].rect.y >= 82 * PT + 12 * PT / 5,
        "{:?}",
        figs[0].rect
    );
}

#[test]
fn 字下げした太字の大きい行は仕切りの行にせず図の範囲に入れる() {
    // グラフの上の中央に寄せた太字の題のような行は、番号も名前もなければ仕切りの行にしない。
    let (input, order) = plain_heading_page(200);
    let figs = find_figures(&input, &order, BODY);
    assert_eq!(figs.len(), 1);
    assert!(figs[0].rect.y < 82 * PT, "{:?}", figs[0].rect);
}

/// 枠の PathBox（x = 90、y = 180、300 × 150 pt）の中に、目盛りの Rule を `bars` 個置く。
/// 抽出 Worker は重なる PathBox を 1 つにまとめて渡すので、枠の中に残る要素は主に Rule である（設計書 5 章）。
fn push_chart(b: &mut PageBuilder, bars: i32) {
    b.path(0, rect_pt(90, 180, 300, 150));
    for k in 0..bars {
        b.rule(0, rect_pt(100 + 4 * k, 260, 1, 40));
    }
}

/// 本文の段落の下に、グラフの枠と、枠の中の行 `inside` を置いたページ。
fn chart_page(
    bars: i32,
    inside: &[(i32, i32, i32, &str, usize)],
    caption: bool,
) -> (Input, ReadingOrder) {
    let mut b = PageBuilder::new(1);
    let mut lines = body_lines(&mut b, 0, 100, 5);
    for &(x, y, size, text, font) in inside {
        lines.push(b.line_runs(0, x, y, size, &[(text, font)]));
    }
    if caption {
        lines.push(b.line(0, 72, 350, 10, "Figure 1: Scores."));
    }
    lines.extend(body_lines(&mut b, 0, 400, 5));
    b.column(0, lines);
    push_chart(&mut b, bars);
    b.finish()
}

#[test]
fn グラフの枠の中の太字の番号のような行で図の範囲を切らない() {
    // Nemotron-Cascade（arXiv 2512.13607v2）の図 1：棒の上の太字の `76 74` が見出しになり、図が途中で切れた。
    let (input, order) = chart_page(60, &[(80, 230, 12, "76 Models", BOLD)], true);
    let figs = find_figures(&input, &order, BODY);
    assert_eq!(figs.len(), 1);
    assert!(figs[0].rect.y <= 185 * PT, "{:?}", figs[0].rect);
    // 枠の中の要素が少なければグラフの枠ではなく、太字の番号つきの行は見出しなので、図の範囲をそこで切る。
    let (input, order) = chart_page(20, &[(80, 230, 12, "76 Models", BOLD)], true);
    let figs = find_figures(&input, &order, BODY);
    assert!(figs[0].rect.y >= 230 * PT, "{:?}", figs[0].rect);
}

#[test]
fn キャプションのないグラフの枠は番号のない図にする() {
    let (input, order) = chart_page(60, &[(120, 320, 6, "AIME", REGULAR)], false);
    let figs = find_figures(&input, &order, BODY);
    assert_eq!(figs.len(), 1);
    assert_eq!(figs[0].number, None);
    assert_eq!(figs[0].rect, rect_pt(90, 180, 300, 150));
    let (input, order) = chart_page(20, &[(120, 320, 6, "AIME", REGULAR)], false);
    assert!(find_figures(&input, &order, BODY).is_empty());
}

#[test]
fn 文章の行が続く枠はグラフの枠にしない() {
    // 付録のプロンプトの例を囲む枠。枠の幅の半分以上の、空きのない行が 2 行続く。
    let prose = "y".repeat(50);
    let (input, order) = chart_page(
        60,
        &[
            (100, 200, 8, &prose, REGULAR),
            (100, 210, 8, &prose, REGULAR),
        ],
        false,
    );
    assert!(find_figures(&input, &order, BODY).is_empty());
}

#[test]
fn 段の行の多くが小さい字の表でもキャプションの_2_行目以降を続きにする() {
    // Nemotron-Cascade（arXiv 2512.13607v2）の表 21：行間の中央値が表の行間（5 pt）になる。
    let mut b = PageBuilder::new(1);
    let long = "x".repeat(60);
    let mut lines = vec![
        b.line(0, 72, 100, 10, &format!("Table 1: {long}")),
        b.line(0, 72, 114, 10, &"x".repeat(69)),
        b.line(0, 72, 128, 10, &"x".repeat(69)),
    ];
    for k in 0..12 {
        lines.push(b.line_runs(0, 80, 150 + 5 * k, 4, &[("A B C", BOLD)]));
    }
    b.column(0, lines);
    b.rule(0, rect_pt(72, 140, 345, 1));
    b.rule(0, rect_pt(72, 210, 345, 1));
    let (input, order) = b.finish();
    let tables = crate::tables::find_tables(&input, &order, &[], BODY);
    assert_eq!(tables.len(), 1);
    assert_eq!(tables[0].caption.len(), 3);
    assert_eq!(tables[0].rect.y, 140 * PT);
    assert_eq!(tables[0].rect.bottom(), 211 * PT);
}
