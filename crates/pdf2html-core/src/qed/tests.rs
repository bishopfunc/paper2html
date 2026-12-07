// 線で描いた証明の終わりの □ の単体テスト（設計書 7 章「段組みと読み順の復元」の 11）。

use super::*;
use crate::test_flow::Doc;
use crate::types::{PT, Rule, Span};

/// 太さ 0.4 pt の線（1/64 pt で 26）。
const THICK: Coord = 26;

/// 左上が (`x`, `y`)、外寸が `w` × `h`（1/64 pt）の □ を、Rule 4 本（左、右、上、下）で描く。
fn open_box(x: Coord, y: Coord, w: Coord, h: Coord) -> Vec<Rect> {
    vec![
        Rect { x, y, w: THICK, h },
        Rect {
            x: x + w - THICK,
            y,
            w: THICK,
            h,
        },
        Rect {
            x: x + THICK,
            y,
            w: w - 2 * THICK,
            h: THICK,
        },
        Rect {
            x: x + THICK,
            y: y + h - THICK,
            w: w - 2 * THICK,
            h: THICK,
        },
    ]
}

/// DPO の 5 節の証明の概略の終わりの □：外寸は幅 6.8 pt、高さ 6.7 pt で、下端が行のベースライン（100 pt）にある。
fn dpo_box(x_pt: Coord) -> Vec<Rect> {
    open_box(x_pt * PT, 100 * PT - 430, 434, 430)
}

/// 1 ページ目の Rule を `rules` にした入力。
fn with_rules(mut input: Input, rules: Vec<Rect>) -> Input {
    let start = input.rules.len();
    input
        .rules
        .extend(rules.into_iter().map(|rect| Rule { rect }));
    if let Some(p) = input.pages.first_mut() {
        p.rules = Span {
            start,
            len: input.rules.len() - start,
        };
    }
    input
}

/// 1 ページ目の行をすべて 1 つの段落にした行の列。
fn group(input: &Input) -> LineGroup {
    let (lines, _) = crate::lines::build_page_lines(input, 0);
    LineGroup { page: 0, lines }
}

#[test]
fn 段落の最後の行の右に_rule_4_本で描いた正方形があれば証明の終わりとみなす() {
    let input = Doc::new().page(612, 792).text("end.", 50, 100).build();
    let input = with_rules(input, dpo_box(300));
    assert!(ends_with_proof_box(&input, &group(&input)));
}

#[test]
fn 辺が_1_本欠けた正方形は証明の終わりとみなさない() {
    let input = Doc::new().page(612, 792).text("end.", 50, 100).build();
    let mut rules = dpo_box(300);
    rules.remove(1);
    let input = with_rules(input, rules);
    assert!(!ends_with_proof_box(&input, &group(&input)));
}

#[test]
fn 行のフォントサイズより大きい正方形は証明の終わりとみなさない() {
    // 表の空のセルのように、11 pt 四方の枠は、10 pt の行の □ にしない。
    let input = Doc::new().page(612, 792).text("end.", 50, 100).build();
    let input = with_rules(input, open_box(300 * PT, 89 * PT, 11 * PT, 11 * PT));
    assert!(!ends_with_proof_box(&input, &group(&input)));
}

#[test]
fn 下端が行のベースラインから離れた正方形は証明の終わりとみなさない() {
    // 下端がベースラインの 3 pt 上（フォントサイズの 0.3 倍）。
    let input = Doc::new().page(612, 792).text("end.", 50, 100).build();
    let input = with_rules(input, open_box(300 * PT, 97 * PT - 430, 434, 430));
    assert!(!ends_with_proof_box(&input, &group(&input)));
}

#[test]
fn 行と正方形の間に同じ高さの字形があれば証明の終わりとみなさない() {
    // 2 段組みの左の段の最後の行と、右の段の行の右端の □。右の段の行の字形が間に来る。
    let input = Doc::new()
        .page(612, 792)
        .text("end.", 50, 100)
        .text("right", 250, 100)
        .build();
    let input = with_rules(input, dpo_box(300));
    let (lines, _) = crate::lines::build_page_lines(&input, 0);
    let left: Vec<Line> = lines.into_iter().filter(|l| l.bbox.x < 100 * PT).collect();
    let g = LineGroup {
        page: 0,
        lines: left,
    };
    assert!(!ends_with_proof_box(&input, &g));
}

#[test]
fn 変換した段落の終わりに空白と証明の終わりの記号を足す() {
    let input = Doc::new()
        .page(612, 792)
        .text("Proof. The claim holds.", 50, 100)
        .build();
    let input = with_rules(input, dpo_box(300));
    let out = crate::convert(&input).expect("変換できる");
    let html = String::from_utf8(out.html).expect("UTF-8");
    assert!(html.contains("holds. □</p>"), "{html}");
}
