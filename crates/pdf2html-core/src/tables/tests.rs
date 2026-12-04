// 表の範囲と、HTML の表にするかの判定（設計書 7 章「表」、14 章「図と画像」）。
// fixtures/tex/tables.tex の表は pdf.js で測った値（2026-12-04）を pt の整数に丸めて写し、
// fixtures にない形は同じ組み方（article、10 pt、booktabs）に合わせて作る。本文の行は左端を 72 pt にそろえる。

use super::*;
use crate::figures::test_page::{PageBuilder, body_lines, join, rect_pt};
use crate::types::{Line, PT};

const BODY: i32 = 10 * PT;

/// 1 行に置くセルの（左端、文字列）。
type Cells<'a> = &'a [(i32, &'a str)];

fn row(b: &mut PageBuilder, y: i32, cells: Cells<'_>) -> Vec<Line> {
    cells.iter().map(|(x, t)| b.line(0, *x, y, 10, t)).collect()
}

/// tables.pdf の 1 ページ目の表 1（booktabs、見出しの行 1 行とデータの行 5 行）と、その前後の本文。
fn booktabs_page() -> (Input, ReadingOrder) {
    let mut b = PageBuilder::new(1);
    let mut rows: Vec<Vec<Line>> = vec![
        body_lines(&mut b, 0, 270, 3),
        vec![b.line(
            0,
            208,
            325,
            10,
            "Table 1: Accuracy and time of each method.",
        )],
    ];
    rows.push(row(
        &mut b,
        340,
        &[(257, "Method"), (304, "Acc"), (332, "Time")],
    ));
    for (k, name) in ["A", "B", "C", "D", "E"].iter().enumerate() {
        let y = 357 + 12 * k as i32;
        rows.push(row(&mut b, y, &[(257, name), (302, "0.91"), (345, "12")]));
    }
    rows.push(body_lines(&mut b, 0, 433, 3));
    b.column(0, join(rows));
    b.rule(0, rect_pt(251, 328, 110, 1));
    b.rule(0, rect_pt(251, 345, 110, 1));
    b.rule(0, rect_pt(251, 410, 110, 1));
    b.finish()
}

fn cell_text(input: &Input, cell: &DraftTableCell) -> String {
    let text: Vec<u8> = cell
        .group
        .lines
        .iter()
        .flat_map(|l| lines::line_text(input, l))
        .collect();
    String::from_utf8(text).expect("UTF-8")
}

fn row_texts(input: &Input, row: &DraftTableRow) -> Vec<String> {
    row.cells.iter().map(|c| cell_text(input, c)).collect()
}

fn cells(content: &TableContent) -> (u32, &Vec<DraftTableRow>) {
    match content {
        TableContent::Cells { columns, rows } => (*columns, rows),
        TableContent::Image => panic!("HTML の表にならなかった"),
    }
}

#[test]
fn booktabs_の表の範囲は_toprule_から_bottomrule_までにする() {
    let (input, order) = booktabs_page();
    let tables = find_tables(&input, &order, &[], BODY);
    assert_eq!(tables.len(), 1);
    assert_eq!(tables[0].rect, rect_pt(251, 328, 110, 83));
    assert_eq!(tables[0].number, Some(b"1".to_vec()));
    assert_eq!(tables[0].caption.len(), 1);
}

#[test]
fn booktabs_の表をセルに分け最初の_2_本の罫線の間を見出しの行にする() {
    let (input, order) = booktabs_page();
    let tables = find_tables(&input, &order, &[], BODY);
    let content = build_table(&input, &tables[0], BODY);
    let (columns, rows) = cells(&content);
    assert_eq!(columns, 3);
    assert_eq!(rows.len(), 6);
    assert!(rows[0].header);
    assert!(rows[1..].iter().all(|r| !r.header));
    assert!(
        rows.iter()
            .all(|r| r.cells.len() == 3 && r.cells.iter().all(|c| c.colspan == 1))
    );
    // 右揃えの列で、見出しの `Time` が数字より左に広がっても、右の列に入る。
    assert_eq!(row_texts(&input, &rows[0]), vec!["Method", "Acc", "Time"]);
    assert_eq!(row_texts(&input, &rows[5]), vec!["E", "0.91", "12"]);
}

#[test]
fn 列にまたがる見出しのセルは_colspan_にし_cmidrule_は見出しの行を分けない() {
    // tables.pdf の表 2。`\toprule` はキャプションのベースラインの 1.4 pt 下にあり、キャプションの字形の矩形に入る。
    let mut b = PageBuilder::new(1);
    let mut rows: Vec<Vec<Line>> = vec![
        body_lines(&mut b, 0, 433, 3),
        vec![b.line(0, 216, 487, 10, "Table 2: A table with a two-level header.")],
    ];
    rows.push(row(
        &mut b,
        500,
        &[(243, "Model"), (282, "Precision and recall")],
    ));
    rows.push(row(&mut b, 517, &[(288, "P"), (361, "R")]));
    for (y, name) in [(534, "a"), (546, "b"), (558, "c")] {
        rows.push(row(&mut b, y, &[(243, name), (282, "0.5"), (355, "0.7")]));
    }
    rows.push(body_lines(&mut b, 0, 590, 3));
    b.column(0, join(rows));
    // pdf.js では罫線の右端は 374 pt だが、PageBuilder の字形の幅（フォントサイズの 0.5 倍）は実際より広く、
    // `Precision and recall` の末尾が 374 pt を越えるので、罫線の右端を 380 pt まで延ばす。
    b.rule(0, rect_pt(237, 488, 143, 1));
    b.rule(0, rect_pt(281, 505, 88, 1));
    b.rule(0, rect_pt(237, 522, 143, 1));
    b.rule(0, rect_pt(237, 563, 143, 1));
    let (input, order) = b.finish();
    let tables = find_tables(&input, &order, &[], BODY);
    assert_eq!(tables.len(), 1);
    assert_eq!(tables[0].rect, rect_pt(237, 488, 143, 76));
    let content = build_table(&input, &tables[0], BODY);
    let (columns, rows) = cells(&content);
    assert_eq!(columns, 3);
    assert_eq!(rows.len(), 5);
    let spans: Vec<u32> = rows[0].cells.iter().map(|c| c.colspan).collect();
    assert_eq!(spans, vec![1, 2]);
    assert_eq!(
        row_texts(&input, &rows[0]),
        vec!["Model", "Precision and recall"]
    );
    assert_eq!(row_texts(&input, &rows[1]), vec!["", "P", "R"]);
    assert!(rows[0].header && rows[1].header);
    assert!(!rows[2].header);
}

#[test]
fn 値のない列には空のセルを置く() {
    // tables.pdf の表 3。
    let mut b = PageBuilder::new(1);
    let mut rows: Vec<Vec<Line>> = vec![
        body_lines(&mut b, 0, 560, 3),
        vec![b.line(0, 231, 605, 10, "Table 3: A table with empty cells.")],
    ];
    // 字形の幅をフォントサイズの 0.5 倍で近似すると `First` が実測（21 pt）より 4 pt 広くなるので、
    // `Second` の左端を実測（325 pt）より 5 pt 右に置き、`First` との隙間（実測 12 pt）を保つ。
    rows.push(row(
        &mut b,
        620,
        &[(255, "Name"), (293, "First"), (330, "Second")],
    ));
    rows.push(row(&mut b, 637, &[(255, "a"), (309, "1"), (351, "2")]));
    rows.push(row(&mut b, 649, &[(255, "b"), (351, "3")]));
    rows.push(row(&mut b, 661, &[(255, "c"), (309, "4")]));
    rows.push(body_lines(&mut b, 0, 690, 3));
    b.column(0, join(rows));
    b.rule(0, rect_pt(249, 608, 113, 1));
    b.rule(0, rect_pt(249, 625, 113, 1));
    b.rule(0, rect_pt(249, 666, 113, 1));
    let (input, order) = b.finish();
    let tables = find_tables(&input, &order, &[], BODY);
    let content = build_table(&input, &tables[0], BODY);
    let (columns, rows) = cells(&content);
    assert_eq!(columns, 3);
    assert_eq!(row_texts(&input, &rows[2]), vec!["b", "", "3"]);
    assert_eq!(row_texts(&input, &rows[3]), vec!["c", "4", ""]);
}

#[test]
fn 横長の罫線が上下の_2_本だけの表には見出しの行を作らない() {
    let mut b = PageBuilder::new(1);
    let mut rows: Vec<Vec<Line>> = vec![
        body_lines(&mut b, 0, 40, 5),
        vec![b.line(0, 72, 100, 10, "Table 1: Two rules.")],
    ];
    for (y, name) in [(117, "a"), (129, "b"), (141, "c")] {
        rows.push(row(&mut b, y, &[(160, name), (260, "1")]));
    }
    rows.push(body_lines(&mut b, 0, 200, 5));
    b.column(0, join(rows));
    b.rule(0, rect_pt(150, 106, 250, 1));
    b.rule(0, rect_pt(150, 150, 250, 1));
    let (input, order) = b.finish();
    let tables = find_tables(&input, &order, &[], BODY);
    let content = build_table(&input, &tables[0], BODY);
    let (_, rows) = cells(&content);
    assert!(rows.iter().all(|r| !r.header));
}

#[test]
fn 列が_1_つしかない表は画像にする() {
    let mut b = PageBuilder::new(1);
    let mut rows: Vec<Vec<Line>> = vec![
        body_lines(&mut b, 0, 40, 5),
        vec![b.line(0, 72, 100, 10, "Table 4: One column.")],
    ];
    for y in [117, 129, 141] {
        rows.push(vec![b.line(0, 160, y, 10, "value")]);
    }
    rows.push(body_lines(&mut b, 0, 200, 5));
    b.column(0, join(rows));
    b.rule(0, rect_pt(150, 106, 250, 1));
    b.rule(0, rect_pt(150, 150, 250, 1));
    let (input, order) = b.finish();
    let tables = find_tables(&input, &order, &[], BODY);
    assert_eq!(build_table(&input, &tables[0], BODY), TableContent::Image);
}

#[test]
fn 罫線のない表はキャプションから本文の段落の行の手前までを範囲にする() {
    // tables.pdf の 2 ページ目の表 4。
    let mut b = PageBuilder::new(1);
    let mut rows: Vec<Vec<Line>> = vec![vec![b.line(
        0,
        238,
        142,
        10,
        "Table 4: A table without rules.",
    )]];
    for (y, name, n) in [(151, "alpha", "1"), (163, "beta", "2"), (175, "gamma", "3")] {
        rows.push(row(&mut b, y, &[(281, name), (325, n)]));
    }
    rows.push(body_lines(&mut b, 0, 208, 3));
    b.column(0, join(rows));
    let (input, order) = b.finish();
    let tables = find_tables(&input, &order, &[], BODY);
    assert_eq!(tables.len(), 1);
    // 左端は `alpha` の左端、上端は 151 pt − 10 pt × 0.7、右端は数字の右端（330 pt）、下端は 175 pt + 10 pt × 0.2。
    assert_eq!(tables[0].rect, rect_pt(281, 144, 49, 33));
    let content = build_table(&input, &tables[0], BODY);
    let (columns, rows) = cells(&content);
    assert_eq!(columns, 2);
    assert_eq!(rows.len(), 3);
    assert!(rows.iter().all(|r| !r.header));
}

#[test]
fn キャプションの下に罫線がなければ上の罫線を探す() {
    // tables.pdf の 2 ページ目の表 5（キャプションを表の下に置いた表）。
    let mut b = PageBuilder::new(1);
    let rows = join(vec![
        body_lines(&mut b, 0, 208, 3),
        row(&mut b, 258, &[(277, "Item"), (310, "Value")]),
        row(&mut b, 275, &[(277, "x"), (329, "1")]),
        row(&mut b, 287, &[(277, "y"), (329, "2")]),
        vec![b.line(
            0,
            212,
            311,
            10,
            "Table 5: A table whose caption is below it.",
        )],
        body_lines(&mut b, 0, 335, 3),
    ]);
    b.column(0, rows);
    b.rule(0, rect_pt(271, 247, 69, 1));
    b.rule(0, rect_pt(271, 264, 69, 1));
    b.rule(0, rect_pt(271, 293, 69, 1));
    let (input, order) = b.finish();
    let tables = find_tables(&input, &order, &[], BODY);
    assert_eq!(tables.len(), 1);
    assert_eq!(tables[0].rect, rect_pt(271, 247, 69, 47));
}

#[test]
fn キャプションの続きは表の罫線で止める() {
    // 段の左端から始まる表の見出しの行は、行間とフォントサイズと字下げだけではキャプションの続きと区別できない。
    let mut b = PageBuilder::new(1);
    let rows = join(vec![
        body_lines(&mut b, 0, 40, 5),
        vec![b.line(0, 72, 100, 10, "Table 1: Wide table.")],
        row(&mut b, 112, &[(72, "Name"), (200, "Value")]),
        row(&mut b, 124, &[(72, "a"), (200, "1")]),
        row(&mut b, 136, &[(72, "b"), (200, "2")]),
        body_lines(&mut b, 0, 170, 5),
    ]);
    b.column(0, rows);
    b.rule(0, rect_pt(72, 103, 150, 1));
    b.rule(0, rect_pt(72, 115, 150, 1));
    b.rule(0, rect_pt(72, 140, 150, 1));
    let (input, order) = b.finish();
    let tables = find_tables(&input, &order, &[], BODY);
    assert_eq!(tables.len(), 1);
    assert_eq!(tables[0].caption.len(), 1);
    assert_eq!(tables[0].rect, rect_pt(72, 103, 150, 38));
}

#[test]
fn 図の範囲と重なる表は作らない() {
    let (input, order) = booktabs_page();
    let figure = Region {
        page: 0,
        rect: rect_pt(240, 320, 130, 100),
        ..Region::default()
    };
    assert!(find_tables(&input, &order, &[figure], BODY).is_empty());
}

#[test]
fn 図のすぐ上の表は罫線から範囲を求める() {
    let mut b = PageBuilder::new(1);
    let rows = join(vec![
        vec![b.line(0, 72, 100, 10, "Table 1: Numbers.")],
        vec![b.line(0, 160, 116, 9, "a b")],
        vec![b.line(0, 160, 132, 9, "1 2")],
        vec![b.line(0, 72, 290, 10, "Figure 1: Image.")],
        body_lines(&mut b, 0, 320, 5),
    ]);
    b.column(0, rows);
    b.rule(0, rect_pt(150, 106, 200, 1));
    b.rule(0, rect_pt(150, 120, 200, 1));
    b.rule(0, rect_pt(150, 160, 200, 1));
    b.image(0, rect_pt(150, 170, 200, 100), 64, 64);
    let (input, order) = b.finish();
    let figures = crate::figures::find_figures(&input, &order, BODY);
    let tables = find_tables(&input, &order, &figures, BODY);
    assert_eq!(tables.len(), 1);
    assert_eq!(tables[0].rect, rect_pt(150, 106, 200, 55));
}

#[test]
fn 罫線のない表は先に求めた表の罫線を使わずに行から範囲を求める() {
    // 表 1 の下に、罫線のない表 2 が続く。表 2 のキャプションの下に罫線はなく、上には表 1 の罫線がある。
    // 表 1 の罫線で表 2 を作ると表 1 と重なって表 2 を落とすので、表 1 の範囲を避け、行から範囲を求める。
    let mut b = PageBuilder::new(1);
    let mut rows: Vec<Vec<Line>> = vec![
        body_lines(&mut b, 0, 40, 5),
        vec![b.line(0, 72, 100, 10, "Table 1: Ruled.")],
    ];
    rows.push(row(&mut b, 117, &[(160, "Name"), (260, "Value")]));
    for (y, name) in [(134, "a"), (146, "b")] {
        rows.push(row(&mut b, y, &[(160, name), (260, "1")]));
    }
    rows.push(vec![b.line(0, 72, 180, 10, "Table 2: Plain.")]);
    for (y, name) in [(195, "x"), (207, "y")] {
        rows.push(row(&mut b, y, &[(160, name), (260, "2")]));
    }
    rows.push(body_lines(&mut b, 0, 240, 5));
    b.column(0, join(rows));
    b.rule(0, rect_pt(150, 106, 250, 1));
    b.rule(0, rect_pt(150, 122, 250, 1));
    b.rule(0, rect_pt(150, 151, 250, 1));
    let (input, order) = b.finish();
    let tables = find_tables(&input, &order, &[], BODY);
    let numbers: Vec<Option<Vec<u8>>> = tables.iter().map(|t| t.number.clone()).collect();
    assert_eq!(numbers, vec![Some(b"1".to_vec()), Some(b"2".to_vec())]);
    assert_eq!(tables[0].rect, rect_pt(150, 106, 250, 46));
    // 左端は `x` の左端、上端は 195 pt − 10 pt × 0.7、右端は `2` の右端（265 pt）、下端は 207 pt + 10 pt × 0.2。
    assert_eq!(tables[1].rect, rect_pt(160, 188, 105, 21));
}

#[test]
fn 段の行が短いキャプションだけでも読み順の段の端までの罫線で表にする() {
    // 全幅の表で、キャプションの段の行は左寄せの短いキャプションだけ、表の行は別の段にある。
    // 罫線の横の中心（400 pt）はキャプションの行の端の外にあるが、読み順の段（72〜523 pt）の中にある。
    let mut b = PageBuilder::new(1);
    let cap = vec![b.line(0, 72, 100, 10, "Table 1: T.")];
    b.column_span(0, cap, 72, 523);
    let mut table = row(&mut b, 117, &[(310, "Name"), (450, "Value")]);
    table.extend(row(&mut b, 134, &[(310, "a"), (450, "1")]));
    b.column_span(0, table, 300, 500);
    b.rule(0, rect_pt(300, 106, 200, 1));
    b.rule(0, rect_pt(300, 122, 200, 1));
    b.rule(0, rect_pt(300, 139, 200, 1));
    let (input, order) = b.finish();
    let tables = find_tables(&input, &order, &[], BODY);
    assert_eq!(tables.len(), 1);
    assert_eq!(tables[0].rect, rect_pt(300, 106, 200, 34));
}
