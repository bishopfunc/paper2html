// 表の範囲と、HTML の表にするかの判定（設計書 7 章「表」、14 章「図と画像」）。
// fixtures/tex/tables.tex の表は pdf.js で測った値（2026-12-04）を pt の整数に丸めて写し、
// fixtures にない形は同じ組み方（article、10 pt、booktabs）に合わせて作る。本文の行は左端を 72 pt にそろえる。

use super::*;
use crate::figures::test_page::{PageBuilder, body_lines, join, rect_pt};
use crate::types::{CellAlign, Line, PT};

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
        TableContent::Cells { columns, rows, .. } => (*columns, rows),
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

// --- 実在の論文（LLaMA、DPO、Attention、2026-12-07 に pdf.js で測った）で見つかった形 ---

/// 字形の行のテキストを、行ごとに並べる（2 行以上のセルを確かめるため）。
fn cell_lines(input: &Input, cell: &DraftTableCell) -> Vec<String> {
    cell.group
        .lines
        .iter()
        .map(|l| String::from_utf8(lines::line_text(input, l)).expect("UTF-8"))
        .collect()
}

/// 罫線 3 本（上、見出しの下、下）の間に、見出しの行 `header` と本文の行 `body` を 12 pt おきに置いた表。
/// キャプションは表の上に置き、前後に本文の段落を置く。罫線は x = 60 pt から幅 300 pt。
fn ruled_table(header: &[Cells<'_>], body: &[Cells<'_>]) -> (Input, ReadingOrder, Vec<Region>) {
    let mut b = PageBuilder::new(1);
    let mut rows: Vec<Vec<Line>> = vec![
        body_lines(&mut b, 0, 40, 5),
        vec![b.line(0, 72, 100, 10, "Table 1: Results.")],
    ];
    let mut y = 117;
    for cells in header {
        rows.push(row(&mut b, y, cells));
        y += 12;
    }
    let mid = y - 7;
    y += 5;
    for cells in body {
        rows.push(row(&mut b, y, cells));
        y += 12;
    }
    let bottom = y - 7;
    rows.push(body_lines(&mut b, 0, y + 30, 5));
    b.column(0, join(rows));
    b.rule(0, rect_pt(60, 106, 300, 1));
    b.rule(0, rect_pt(60, mid, 300, 1));
    b.rule(0, rect_pt(60, bottom, 300, 1));
    let (input, order) = b.finish();
    let tables = find_tables(&input, &order, &[], BODY);
    (input, order, tables)
}

#[test]
fn 段の幅いっぱいに本文の大きさで組んだ表の行は本文の段落とみなさない() {
    // LLaMA の表 1：表の行が本文と同じ 10.9 pt で段の幅いっぱいに組まれ、本文の段落の行の続きとみなされて、
    // キャプションの上の罫線を探す範囲が表の行の下で止まり、表にならなかった。列の間はフォントサイズの 1.0 倍を超える。
    let mut b = PageBuilder::new(1);
    let mut rows: Vec<Vec<Line>> = vec![body_lines(&mut b, 0, 40, 5)];
    rows.push(row(
        &mut b,
        120,
        &[(72, "Data"), (240, "Prop"), (397, "Siz")],
    ));
    for (k, name) in ["Common", "Github", "Books"].iter().enumerate() {
        let y = 137 + 12 * k as i32;
        rows.push(row(&mut b, y, &[(72, name), (240, "67.0"), (397, "3.3")]));
    }
    rows.push(vec![b.line(0, 72, 185, 10, "Table 1: Wide rows.")]);
    rows.push(body_lines(&mut b, 0, 210, 5));
    b.column(0, join(rows));
    b.rule(0, rect_pt(72, 108, 345, 1));
    b.rule(0, rect_pt(72, 125, 345, 1));
    b.rule(0, rect_pt(72, 166, 345, 1));
    let (input, order) = b.finish();
    let tables = find_tables(&input, &order, &[], BODY);
    assert_eq!(tables.len(), 1);
    assert_eq!(tables[0].rect, rect_pt(72, 108, 345, 59));
}

#[test]
fn 同じ位置に重ねて描いた罫線は_1_本と数える() {
    // LLaMA の表 2：キャプションの下にある図の目盛りの線が同じ位置に 2 度描かれ、2 本の罫線として表の範囲になった。
    let mut b = PageBuilder::new(1);
    let mut rows: Vec<Vec<Line>> = vec![body_lines(&mut b, 0, 40, 5)];
    rows.push(row(&mut b, 120, &[(160, "Name"), (260, "Value")]));
    for (y, name) in [(137, "a"), (149, "b"), (161, "c")] {
        rows.push(row(&mut b, y, &[(160, name), (260, "1")]));
    }
    rows.push(vec![b.line(0, 72, 185, 10, "Table 2: Twice drawn.")]);
    rows.push(body_lines(&mut b, 0, 215, 5));
    b.column(0, join(rows));
    b.rule(0, rect_pt(140, 108, 200, 1));
    b.rule(0, rect_pt(140, 125, 200, 1));
    b.rule(0, rect_pt(140, 166, 200, 1));
    b.rule(0, rect_pt(140, 195, 200, 1));
    b.rule(0, rect_pt(140, 195, 200, 1));
    let (input, order) = b.finish();
    let tables = find_tables(&input, &order, &[], BODY);
    assert_eq!(tables.len(), 1);
    assert_eq!(tables[0].rect, rect_pt(140, 108, 200, 59));
}

#[test]
fn キャプションの上と下の両方に罫線があればキャプションに近いほうを表にする() {
    // LLaMA の表 13 と 14：表 13 のキャプション（表の下）の下に表 14 が続き、表 13 のキャプションから下を先に探すと
    // 表 14 の罫線を表 13 にして、表 14 が表にならなかった。
    let mut b = PageBuilder::new(1);
    let mut rows: Vec<Vec<Line>> = vec![body_lines(&mut b, 0, 10, 3)];
    for (y, name) in [(70, "a"), (82, "b"), (94, "c")] {
        rows.push(row(&mut b, y, &[(160, name), (260, "1")]));
    }
    rows.push(vec![b.line(0, 72, 125, 10, "Table 13: Upper.")]);
    rows.push(vec![b.line(0, 72, 137, 10, "More caption.")]);
    for (y, name) in [(175, "x"), (187, "y"), (199, "z")] {
        rows.push(row(&mut b, y, &[(160, name), (260, "2")]));
    }
    rows.push(vec![b.line(0, 72, 230, 10, "Table 14: Lower.")]);
    rows.push(body_lines(&mut b, 0, 260, 5));
    b.column(0, join(rows));
    for y in [60, 75, 99] {
        b.rule(0, rect_pt(150, y, 200, 1));
    }
    for y in [160, 180, 204] {
        b.rule(0, rect_pt(150, y, 200, 1));
    }
    let (input, order) = b.finish();
    let tables = find_tables(&input, &order, &[], BODY);
    let numbers: Vec<Option<Vec<u8>>> = tables.iter().map(|t| t.number.clone()).collect();
    assert_eq!(numbers, vec![Some(b"13".to_vec()), Some(b"14".to_vec())]);
    assert_eq!(tables[0].rect, rect_pt(150, 60, 200, 40));
    assert_eq!(tables[1].rect, rect_pt(150, 160, 200, 45));
}

#[test]
fn 列の間が狭い表もフォントサイズの_0_5_倍を超える隙間で列に分ける() {
    // LLaMA の表 8：列の間がフォントサイズの 0.73〜1.07 倍で、1.0 倍の隙間では `137B 14.0` が 1 つのセルになった。
    let (input, _, tables) = ruled_table(
        &[&[(72, "Model"), (130, "Size"), (165, "Acc")]],
        &[
            &[(72, "a"), (132, "137B"), (160, "14.0")],
            &[(72, "b"), (137, "8B"), (165, "3.6")],
            &[(72, "c"), (132, "540B"), (160, "26.2")],
        ],
    );
    let content = build_table(&input, &tables[0], BODY);
    let (columns, rows) = cells(&content);
    assert_eq!(columns, 3);
    assert_eq!(row_texts(&input, &rows[1]), vec!["a", "137B", "14.0"]);
}

#[test]
fn 隣の列の見出しの間が狭くても語の中心がある列ごとのセルに分ける() {
    // LLaMA の表 3：`SIQA HellaSwag` の間がフォントサイズの 0.38 倍で、1 つのセルが 2 つの列にまたがった。
    let (input, _, tables) = ruled_table(
        &[&[(72, "Model"), (164, "SIQA HellaSwag")]],
        &[
            &[(72, "a"), (160, "50.6"), (190, "79.20000")],
            &[(72, "b"), (160, "51.3"), (190, "80.80000")],
            &[(72, "c"), (160, "48.9"), (190, "76.10000")],
        ],
    );
    let content = build_table(&input, &tables[0], BODY);
    let (columns, rows) = cells(&content);
    assert_eq!(columns, 3);
    assert_eq!(
        row_texts(&input, &rows[0]),
        vec!["Model", "SIQA", "HellaSwag"]
    );
    assert!(rows[0].cells.iter().all(|c| c.colspan == 1));
}

#[test]
fn 列にまたがる見出しが列の境を覆っても本文の行だけで列の境を求める() {
    // DPO の表 1：本文の行が 2 行だけの小さな表で、2 つの列にまたがる見出しが列の境を覆い、
    // 8 割以上の行で隙間になる列の境が見つからなかった。
    let (input, _, tables) = ruled_table(
        &[
            &[(125, "Win rate vs truth")],
            &[(72, "Alg."), (120, "T0"), (170, "T25")],
        ],
        &[
            &[(72, "DPO"), (120, "0.36"), (170, "0.31")],
            &[(72, "PPO"), (120, "0.26"), (170, "0.23")],
        ],
    );
    let content = build_table(&input, &tables[0], BODY);
    let (columns, rows) = cells(&content);
    assert_eq!(columns, 3);
    let spans: Vec<u32> = rows[0].cells.iter().map(|c| c.colspan).collect();
    assert_eq!(spans, vec![1, 2]);
    assert!(rows[0].header && rows[1].header && !rows[2].header);
}

#[test]
fn 最初の_2_本の罫線の間の行が表の行の半分を超えれば見出しにせず罫線を行の間に引く() {
    // LLaMA の表 10：見出しのない表で、2 つのまとまりを分ける罫線までの 6 行が太字の見出しになり、
    // まとまりを分ける罫線も出なかった。
    let (input, _, tables) = ruled_table(
        &[
            &[(72, "OPT"), (200, "26.1")],
            &[(72, "GLM"), (200, "44.8")],
            &[(72, "PaLM"), (200, "55.1")],
        ],
        &[
            &[(72, "OPT-IML"), (200, "43.2")],
            &[(72, "Flan"), (200, "55.1")],
        ],
    );
    let content = build_table(&input, &tables[0], BODY);
    let (_, rows) = cells(&content);
    assert!(rows.iter().all(|r| !r.header));
    let ruled: Vec<bool> = rows.iter().map(|r| r.rule_above).collect();
    assert_eq!(ruled, vec![false, false, false, true, false]);
}

#[test]
fn 折り返した見出しの行は_1_つの見出しの行の_2_行のセルにまとめる() {
    // LLaMA の表 15 と Attention の表 1：セルの中で折り返した見出しが別の見出しの行に分かれた。
    let (input, _, tables) = ruled_table(
        &[
            &[(130, "GPU"), (200, "Total")],
            &[(72, "Model"), (130, "Hours"), (200, "power")],
        ],
        &[
            &[(72, "OPT"), (130, "809"), (200, "356")],
            &[(72, "BLOOM"), (130, "1082"), (200, "475")],
            &[(72, "LLaMA"), (130, "82"), (200, "36")],
        ],
    );
    let content = build_table(&input, &tables[0], BODY);
    let (_, rows) = cells(&content);
    assert_eq!(rows.len(), 4);
    assert!(rows[0].header && !rows[1].header);
    assert_eq!(cell_lines(&input, &rows[0].cells[1]), vec!["GPU", "Hours"]);
    assert_eq!(cell_lines(&input, &rows[0].cells[0]), vec!["Model"]);
}

#[test]
fn 見出しの行の間に一部の列の罫線があれば見出しの行をまとめない() {
    // DPO の表 2：`\cmidrule` の上下の見出しの行（`DPO SFT` と `N respondents 272 122`）が 1 行にまとまった。
    let mut b = PageBuilder::new(1);
    let mut rows: Vec<Vec<Line>> = vec![
        body_lines(&mut b, 0, 40, 5),
        vec![b.line(0, 72, 100, 10, "Table 2: Respondents.")],
    ];
    rows.push(row(&mut b, 117, &[(130, "DPO"), (200, "SFT")]));
    rows.push(row(&mut b, 132, &[(72, "N"), (130, "272"), (200, "122")]));
    for (y, name) in [(149, "a"), (161, "b"), (173, "c")] {
        rows.push(row(&mut b, y, &[(72, name), (130, "47"), (200, "27")]));
    }
    rows.push(body_lines(&mut b, 0, 210, 5));
    b.column(0, join(rows));
    b.rule(0, rect_pt(60, 106, 300, 1));
    b.rule(0, rect_pt(125, 122, 100, 1));
    b.rule(0, rect_pt(60, 137, 300, 1));
    b.rule(0, rect_pt(60, 178, 300, 1));
    let (input, order) = b.finish();
    let tables = find_tables(&input, &order, &[], BODY);
    let content = build_table(&input, &tables[0], BODY);
    let (_, rows) = cells(&content);
    assert_eq!(rows.len(), 5);
    assert!(rows[0].header && rows[1].header);
    // 一部の列の罫線は、その上のセルの下の罫線にする。
    // 1 本の罫線が 2 つのセルの下を通るので、続いた線にする。
    let below: Vec<(bool, bool)> = rows[0]
        .cells
        .iter()
        .map(|c| (c.rules.below, c.rules.below_joined))
        .collect();
    assert_eq!(below, vec![(false, false), (true, true), (true, true)]);
}

#[test]
fn 最初の列だけに字形のある行は上下の行と縦に結合したセルにする() {
    // LLaMA の表 3、4、8：`\multirow` で縦の中央に置いた `LLaMA` が、本文の行の間の 1 行になった。
    let mut b = PageBuilder::new(1);
    let mut rows: Vec<Vec<Line>> = vec![
        body_lines(&mut b, 0, 40, 5),
        vec![b.line(0, 72, 100, 10, "Table 3: Groups.")],
    ];
    rows.push(row(
        &mut b,
        117,
        &[(72, "Model"), (130, "Size"), (200, "Acc")],
    ));
    rows.push(row(
        &mut b,
        134,
        &[(72, "GPT"), (130, "175B"), (200, "60.5")],
    ));
    rows.push(row(&mut b, 146, &[(130, "7B"), (200, "76.5")]));
    rows.push(row(&mut b, 158, &[(130, "13B"), (200, "78.1")]));
    rows.push(row(&mut b, 164, &[(72, "LLaMA")]));
    rows.push(row(&mut b, 170, &[(130, "33B"), (200, "83.1")]));
    rows.push(row(&mut b, 182, &[(130, "65B"), (200, "85.3")]));
    rows.push(body_lines(&mut b, 0, 220, 5));
    b.column(0, join(rows));
    b.rule(0, rect_pt(60, 106, 300, 1));
    b.rule(0, rect_pt(60, 122, 300, 1));
    b.rule(0, rect_pt(60, 138, 300, 1));
    b.rule(0, rect_pt(60, 187, 300, 1));
    let (input, order) = b.finish();
    let tables = find_tables(&input, &order, &[], BODY);
    let content = build_table(&input, &tables[0], BODY);
    let (_, rows) = cells(&content);
    assert_eq!(rows.len(), 6);
    assert_eq!(row_texts(&input, &rows[2]), vec!["LLaMA", "7B", "76.5"]);
    assert_eq!(rows[2].cells[0].rowspan, 4);
    assert!(rows[2].rule_above);
    // 縦に結合したセルの下の行には、最初の列のセルを置かない。
    assert_eq!(row_texts(&input, &rows[3]), vec!["13B", "78.1"]);
    assert_eq!(row_texts(&input, &rows[5]), vec!["65B", "85.3"]);
}

#[test]
fn 上下の行の数の差が_2_以上なら縦に結合しない() {
    let (input, _, tables) = ruled_table(
        &[&[(72, "Model"), (130, "Size")]],
        &[
            &[(72, "GPT"), (130, "0")],
            &[(130, "1")],
            &[(130, "2")],
            &[(130, "3")],
            &[(72, "Name")],
            &[(130, "4")],
        ],
    );
    let content = build_table(&input, &tables[0], BODY);
    let (_, rows) = cells(&content);
    assert_eq!(rows.len(), 7);
    assert!(rows.iter().flat_map(|r| &r.cells).all(|c| c.rowspan == 1));
}

#[test]
fn まとまりの名前を最初の行に置いた罫線のない表は縦に結合しない() {
    // 名前の行（`A`、`B`）がまとまりの最初の行にある表で、`B` を、上の `A` のまとまりの行と結合しない。
    let (input, _, tables) = ruled_table(
        &[&[(72, "Model"), (130, "Size")]],
        &[
            &[(72, "A")],
            &[(130, "1")],
            &[(130, "2")],
            &[(72, "B")],
            &[(130, "3")],
            &[(130, "4")],
        ],
    );
    let content = build_table(&input, &tables[0], BODY);
    let (_, rows) = cells(&content);
    assert_eq!(rows.len(), 7);
    assert!(rows.iter().flat_map(|r| &r.cells).all(|c| c.rowspan == 1));
}

#[test]
fn 列のそろえ方をセルの字形の端と中心から決める() {
    // 名前の列は左、数字の列は右、幅の違う語を中央に置いた列は中央にそろう。
    // 幅の同じセルだけの列は、どのそろえ方にも当てはまるので中央にする。
    let (input, _, tables) = ruled_table(
        &[&[(72, "Name"), (185, "Val"), (285, "Mid"), (340, "EN")]],
        &[
            &[(72, "alpha"), (185, "1.5"), (340, "40")],
            &[(72, "b"), (175, "12.25"), (290, "ab"), (340, "41")],
            &[(72, "gamma"), (175, "123.0"), (280, "abcdef"), (340, "42")],
        ],
    );
    let content = build_table(&input, &tables[0], BODY);
    let (_, rows) = cells(&content);
    let aligns: Vec<CellAlign> = rows[2].cells.iter().map(|c| c.align).collect();
    assert_eq!(
        aligns,
        vec![
            CellAlign::Left,
            CellAlign::Right,
            CellAlign::Center,
            CellAlign::Center
        ]
    );
}

#[test]
fn 縦の罫線をセルの左右の罫線にする() {
    // Attention の表 4：列の間と表の左の縦の罫線が出なかった。
    let mut b = PageBuilder::new(1);
    let mut rows: Vec<Vec<Line>> = vec![
        body_lines(&mut b, 0, 40, 5),
        vec![b.line(0, 72, 100, 10, "Table 4: Parsing.")],
    ];
    rows.push(row(&mut b, 117, &[(72, "Parser"), (200, "F1")]));
    rows.push(row(&mut b, 134, &[(72, "a"), (200, "88.3")]));
    rows.push(row(&mut b, 146, &[(72, "b"), (200, "90.4")]));
    rows.push(body_lines(&mut b, 0, 190, 5));
    b.column(0, join(rows));
    b.rule(0, rect_pt(60, 106, 300, 1));
    b.rule(0, rect_pt(60, 122, 300, 1));
    b.rule(0, rect_pt(60, 151, 300, 1));
    b.rule(0, rect_pt(66, 106, 1, 46));
    b.rule(0, rect_pt(150, 106, 1, 46));
    let (input, order) = b.finish();
    let tables = find_tables(&input, &order, &[], BODY);
    let content = build_table(&input, &tables[0], BODY);
    let (_, rows) = cells(&content);
    for r in rows {
        let rules: Vec<(bool, bool)> = r
            .cells
            .iter()
            .map(|c| (c.rules.left, c.rules.right))
            .collect();
        assert_eq!(rules, vec![(true, true), (false, false)]);
    }
}

#[test]
fn 行の間隔と罫線の太さを表の見た目として残す() {
    // Attention の表 4 は行の間隔がフォントサイズの 1.1 倍で、罫線は細い `\hline`（0.4 pt）と太い区切り（1.0 pt）。
    let mut b = PageBuilder::new(1);
    let mut rows: Vec<Vec<Line>> = vec![
        body_lines(&mut b, 0, 40, 5),
        vec![b.line(0, 72, 100, 10, "Table 4: Tight.")],
    ];
    for (y, name) in [
        (117, "Parser"),
        (128, "a"),
        (139, "b"),
        (150, "c"),
        (161, "d"),
    ] {
        rows.push(row(&mut b, y, &[(72, name), (200, "1")]));
    }
    rows.push(body_lines(&mut b, 0, 200, 5));
    b.column(0, join(rows));
    let thin = |y: i32| Rect {
        h: 25,
        ..rect_pt(60, y, 300, 0)
    };
    b.rule(0, thin(108));
    b.rule(0, thin(120));
    b.rule(0, rect_pt(60, 142, 300, 1));
    b.rule(0, thin(164));
    let (input, order) = b.finish();
    let tables = find_tables(&input, &order, &[], BODY);
    let TableContent::Cells {
        compact,
        thin_frame,
        rows,
        ..
    } = build_table(&input, &tables[0], BODY)
    else {
        panic!("HTML の表にならなかった");
    };
    assert!(compact && thin_frame);
    let heavy: Vec<bool> = rows.iter().map(|r| r.heavy_rule_above).collect();
    assert_eq!(heavy, vec![false, false, false, true, false]);
    // booktabs の表（行の間隔 12 pt、罫線 1 pt）は詰めず、上下の罫線を太く引く。
    let (input, order) = booktabs_page();
    let tables = find_tables(&input, &order, &[], BODY);
    let TableContent::Cells {
        compact,
        thin_frame,
        ..
    } = build_table(&input, &tables[0], BODY)
    else {
        panic!("HTML の表にならなかった");
    };
    assert!(!compact && !thin_frame);
}

#[test]
fn 同じ列にかかる_2_つのスパンの間がフォントサイズを超えれば画像にする() {
    let (input, _, tables) = ruled_table(
        &[&[(72, "Name"), (120, "Long value text here"), (250, "N")]],
        &[
            &[(72, "a"), (120, "Long value text here"), (250, "1")],
            &[(72, "b"), (120, "Long value text here"), (250, "2")],
            &[(72, "c"), (120, "Long value text here"), (250, "3")],
            &[(72, "d"), (120, "x"), (160, "y"), (250, "4")],
        ],
    );
    assert_eq!(build_table(&input, &tables[0], BODY), TableContent::Image);
}

#[test]
fn キャプションが表の下にあるかを範囲との位置で決める() {
    let (input, order) = booktabs_page();
    let tables = find_tables(&input, &order, &[], BODY);
    assert!(!caption_below(&tables[0]));
    let mut below = tables[0].clone();
    for l in &mut below.caption {
        l.bbox.y = below.rect.bottom() + PT;
    }
    assert!(caption_below(&below));
}

#[test]
fn 表の字の大きさは最も多くの表のフォントサイズにする() {
    // LLaMA：小さな字の大きな表 1 つが、字形の数で数えるとほかの 15 の表の字を小さくした。
    assert_eq!(common_size(&[10, 10, 8]), Some(10));
    assert_eq!(common_size(&[10, 8]), Some(8));
    assert_eq!(common_size(&[]), None);
}

#[test]
fn 本文を横に回り込ませた表のキャプションは回り込んだ本文の行を飛ばして続ける() {
    // DPO の表 1：キャプションの行と左の本文の行が交互に並び、キャプションが 1 行目だけになった。
    let mut b = PageBuilder::new(1);
    let mut lines: Vec<Line> = (0..10)
        .map(|k| b.line(0, 72, 100 + 11 * k, 10, &"w".repeat(35)))
        .collect();
    lines.extend(row(&mut b, 110, &[(270, "Alg"), (330, "T0")]));
    lines.extend(row(&mut b, 121, &[(270, "DPO"), (330, "0.36")]));
    lines.push(b.line(0, 270, 145, 9, "Table 1: Win rates"));
    lines.push(b.line(0, 270, 155, 9, "vs. ground truth"));
    lines.push(b.line(0, 270, 165, 9, "summaries."));
    lines.sort_by_key(|l| l.baseline);
    b.column(0, lines);
    b.rule(0, rect_pt(265, 101, 100, 1));
    b.rule(0, rect_pt(265, 113, 100, 1));
    b.rule(0, rect_pt(265, 126, 100, 1));
    let (input, order) = b.finish();
    let tables = find_tables(&input, &order, &[], BODY);
    assert_eq!(tables.len(), 1);
    assert_eq!(tables[0].caption.len(), 3);
}
