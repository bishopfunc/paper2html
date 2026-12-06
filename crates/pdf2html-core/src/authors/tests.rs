use super::*;
use crate::types::{FONT_BOLD, FONT_ITALIC, Font, Glyph, MathClass, PT, PageInfo, Span};

const REGULAR: usize = 0;
const BOLD: usize = 1;
const MONO: usize = 2;
const SYMBOL: usize = 3;
const ITALIC: usize = 4;

/// Attention Is All You Need と同じ書体の組（実測、2026-12-07）。
fn input() -> Input {
    Input {
        pages: vec![PageInfo {
            index: 0,
            width: 612 * PT,
            height: 792 * PT,
            ..PageInfo::default()
        }],
        fonts: vec![
            Font {
                name: b"NimbusRomNo9L-Regu".to_vec(),
                ..Font::default()
            },
            Font {
                name: b"NimbusRomNo9L-Medi".to_vec(),
                flags: FONT_BOLD,
                ..Font::default()
            },
            Font {
                name: b"SFTT1000".to_vec(),
                ..Font::default()
            },
            Font {
                name: b"CMSY7".to_vec(),
                math_class: MathClass::Symbol,
                ..Font::default()
            },
            Font {
                name: b"NimbusRomNo9L-ReguItal".to_vec(),
                flags: FONT_ITALIC,
                ..Font::default()
            },
        ],
        ..Input::default()
    }
}

/// 10 pt の字形を、1 字 5 pt の幅で、x から左に詰めて並べる。空白の字は字形にせず 3 pt 空ける。戻り値は右端。
fn word(input: &mut Input, text: &str, x: f64, baseline: f64, font: usize) -> f64 {
    let mut x = x;
    for ch in text.chars() {
        if ch == ' ' {
            x += 3.0;
            continue;
        }
        push(input, ch, x, baseline, font, 10, 5.0);
        x += 5.0;
    }
    x
}

/// 右肩の記号（7 pt、3.5 pt 上げる）を x から並べる。
fn mark(input: &mut Input, text: &str, x: f64, baseline: f64) -> f64 {
    let mut x = x;
    for ch in text.chars() {
        push(input, ch, x, baseline - 3.5, SYMBOL, 7, 4.0);
        x += 4.0;
    }
    x
}

fn push(input: &mut Input, ch: char, x: f64, baseline: f64, font: usize, size: i32, w: f64) {
    let start = input.text.len();
    let mut buf = [0u8; 4];
    input
        .text
        .extend_from_slice(ch.encode_utf8(&mut buf).as_bytes());
    let px = |v: f64| (v * f64::from(PT)) as i32;
    input.glyphs.push(Glyph {
        text: Span {
            start,
            len: ch.len_utf8(),
        },
        x: px(x),
        y: px(baseline),
        w: px(w),
        h: size * PT * 7 / 10,
        depth: size * PT / 5,
        font_id: font,
        size: size * PT,
    });
}

/// 字形を、ベースラインの近いものごとに 1 本の行にする（コアの段組みの規則で全幅の行になった著者の行の代わり）。
fn lines_of(input: &mut Input) -> Vec<Line> {
    input.pages[0].glyphs = Span {
        start: 0,
        len: input.glyphs.len(),
    };
    let mut by_base: Vec<(i32, Vec<usize>)> = Vec::new();
    for (gi, g) in input.glyphs.iter().enumerate() {
        // 右肩の記号は 3.5 pt 上がっているので、上がり幅より広い 4 pt で同じ行にする。
        match by_base.iter_mut().find(|(b, _)| (g.y - b).abs() <= 4 * PT) {
            Some((_, v)) => v.push(gi),
            None => by_base.push((g.y, vec![gi])),
        }
    }
    by_base
        .into_iter()
        .filter_map(|(_, v)| lines::make_line(input, 0, v))
        .collect()
}

fn text(line: &AuthorLine) -> String {
    line.parts
        .iter()
        .map(|p| {
            let t = String::from_utf8_lossy(&p.text).into_owned();
            if p.mark { format!("^{t}") } else { t }
        })
        .collect()
}

fn cells(rows: &[AuthorRow]) -> Vec<Vec<Vec<String>>> {
    rows.iter()
        .map(|r| {
            r.cells
                .iter()
                .map(|c| c.lines.iter().map(text).collect())
                .collect()
        })
        .collect()
}

/// 1 人の著者のセル（名前、所属、メール）を、中心 cx に中央そろえで置く。名前の上端の行のベースラインは y。
fn author(
    input: &mut Input,
    cx: f64,
    y: f64,
    name: &str,
    sup: &str,
    affil: Option<&str>,
    email: &str,
) {
    let width = |s: &str| {
        s.chars()
            .map(|c| if c == ' ' { 3.0 } else { 5.0 })
            .sum::<f64>()
    };
    let nw = width(name) + 4.0 * sup.chars().count() as f64;
    let end = word(input, name, cx - nw / 2.0, y, BOLD);
    mark(input, sup, end, y);
    let mut y = y;
    if let Some(a) = affil {
        y += 11.0;
        word(input, a, cx - width(a) / 2.0, y, REGULAR);
    }
    y += 11.0;
    word(input, email, cx - width(email) / 2.0, y, MONO);
}

#[test]
fn 横に並べた著者を_1_人ずつのセルにし段ごとに左から並べる() {
    // Attention の 1 ページ目と同じく、4 人、3 人、1 人の 3 段。セルの中の行の間は 11 pt、段の間は 28 pt ほど。
    let mut inp = input();
    author(
        &mut inp,
        168.0,
        245.0,
        "Ann Ash",
        "*",
        Some("Lab One"),
        "ann@lab.org",
    );
    author(
        &mut inp,
        270.0,
        245.0,
        "Ben Bay",
        "*",
        Some("Lab One"),
        "ben@lab.org",
    );
    author(
        &mut inp,
        365.0,
        245.0,
        "Cy Cole",
        "*",
        Some("Lab Two"),
        "cy@lab.org",
    );
    author(
        &mut inp,
        460.0,
        245.0,
        "Di Dunn",
        "*",
        Some("Lab Two"),
        "di@lab.org",
    );
    author(
        &mut inp,
        170.0,
        295.0,
        "Ed Eck",
        "*",
        Some("Lab Two"),
        "ed@lab.org",
    );
    author(
        &mut inp,
        288.0,
        295.0,
        "Flo Fry",
        "*†",
        Some("Uni Three"),
        "flo@uni.edu",
    );
    author(
        &mut inp,
        425.0,
        295.0,
        "Gil Goh",
        "*",
        Some("Lab One"),
        "gil@lab.org",
    );
    author(
        &mut inp,
        306.0,
        345.0,
        "Hal Hill",
        "*‡",
        None,
        "hal@mail.com",
    );
    let lines = lines_of(&mut inp);
    let refs: Vec<&Line> = lines.iter().collect();
    let rows = grid(&inp, &refs);
    let cell = |n: &str, m: &str, a: Option<&str>, e: &str| {
        let mut v = vec![format!("{n}^{m}")];
        v.extend(a.map(str::to_string));
        v.push(e.to_string());
        v
    };
    assert_eq!(
        cells(&rows),
        vec![
            vec![
                cell("Ann Ash", "*", Some("Lab One"), "ann@lab.org"),
                cell("Ben Bay", "*", Some("Lab One"), "ben@lab.org"),
                cell("Cy Cole", "*", Some("Lab Two"), "cy@lab.org"),
                cell("Di Dunn", "*", Some("Lab Two"), "di@lab.org"),
            ],
            vec![
                cell("Ed Eck", "*", Some("Lab Two"), "ed@lab.org"),
                cell("Flo Fry", "*†", Some("Uni Three"), "flo@uni.edu"),
                cell("Gil Goh", "*", Some("Lab One"), "gil@lab.org"),
            ],
            vec![cell("Hal Hill", "*‡", None, "hal@mail.com")],
        ]
    );
    let first = &rows[0].cells[0].lines;
    assert_eq!(
        first
            .iter()
            .map(|l| (l.bold, l.italic, l.mono))
            .collect::<Vec<_>>(),
        vec![
            (true, false, false),
            (false, false, false),
            (false, false, true)
        ]
    );
}

#[test]
fn 下の段の著者が上の段のメールの下に重なっても上の段のセルに入れない() {
    // 2 段目の著者は 1 段目の 1 人目の真下にあり x の範囲が重なるが、段の間が 28 pt あるので別のセルにする。
    let mut inp = input();
    author(
        &mut inp,
        200.0,
        245.0,
        "Ann Ash",
        "",
        Some("Lab One"),
        "ann@lab.org",
    );
    author(
        &mut inp,
        200.0,
        295.0,
        "Ben Bay",
        "",
        Some("Lab One"),
        "ben@lab.org",
    );
    let lines = lines_of(&mut inp);
    let refs: Vec<&Line> = lines.iter().collect();
    let rows = grid(&inp, &refs);
    assert_eq!(rows.len(), 2);
    assert_eq!(rows[0].cells.len(), 1);
    assert_eq!(rows[1].cells.len(), 1);
    assert_eq!(rows[1].cells[0].lines.len(), 3);
}

#[test]
fn 語の間の空白では行を分けず_1_行の著者の並びは_1_つのセルにする() {
    let mut inp = input();
    let end = word(&mut inp, "Ann Ash,", 150.0, 245.0, REGULAR);
    let end = mark(&mut inp, "1", end, 245.0);
    word(&mut inp, " Ben Bay", end, 245.0, REGULAR);
    word(&mut inp, "Lab One", 190.0, 256.0, ITALIC);
    let lines = lines_of(&mut inp);
    let refs: Vec<&Line> = lines.iter().collect();
    let rows = grid(&inp, &refs);
    assert_eq!(
        cells(&rows),
        vec![vec![vec![
            "Ann Ash,^1 Ben Bay".to_string(),
            "Lab One".to_string()
        ]]]
    );
    let lines = &rows[0].cells[0].lines;
    assert!(!lines[0].italic && lines[1].italic);
}

#[test]
fn 字形をちょうど_1_回ずつ部分に入れる() {
    let mut inp = input();
    author(
        &mut inp,
        168.0,
        245.0,
        "Ann Ash",
        "*",
        Some("Lab One"),
        "ann@lab.org",
    );
    author(
        &mut inp,
        270.0,
        245.0,
        "Ben Bay",
        "*†",
        Some("Lab One"),
        "ben@lab.org",
    );
    let lines = lines_of(&mut inp);
    let refs: Vec<&Line> = lines.iter().collect();
    let rows = grid(&inp, &refs);
    let chars: usize = rows
        .iter()
        .flat_map(|r| &r.cells)
        .flat_map(|c| &c.lines)
        .flat_map(|l| &l.parts)
        .map(|p| {
            String::from_utf8_lossy(&p.text)
                .chars()
                .filter(|c| *c != ' ')
                .count()
        })
        .sum();
    assert_eq!(chars, inp.glyphs.len());
}

#[test]
fn 行がなければ格子も空() {
    assert!(grid(&input(), &[]).is_empty());
}

#[test]
fn 等幅のフォントを名前で見分ける() {
    for name in [
        "SFTT1000",
        "CMTT10",
        "LMMono10-Regular",
        "NimbusMonL-Regu",
        "Courier",
        "TeXGyreCursor-Regular",
        "Inconsolata",
    ] {
        assert!(is_mono(name.as_bytes()), "{name}");
    }
    for name in ["NimbusRomNo9L-Medi", "CMR10", "CMSY7", ""] {
        assert!(!is_mono(name.as_bytes()), "{name}");
    }
}
