// 著者の欄の格子（設計書 7 章「題名、著者、概要」の著者の格子、14 章「見出しと目次」）。

use super::*;
use crate::test_flow::{BOLD, Doc, REGULAR};
use crate::types::{Font, PT, Rect};

/// 等幅の Font の番号（[`with_mono`] が足す）。
const MONO: usize = 3;

/// 1 行ぶんの断片（文字列、左端 pt、フォントサイズ pt、Font、ベースラインの上がり pt）。
type Piece<'a> = (&'a str, i32, i32, usize, i32);

/// 断片を並べた行を上から順に置き、行ごとの [`Line`] を作る。行はベースライン `y` pt と断片の列。
fn build(rows: &[(i32, &[Piece<'_>])]) -> (Input, Vec<Line>) {
    let mut d = Doc::new();
    d.page(600, 800);
    let mut counts = Vec::new();
    for &(y, pieces) in rows {
        let mut n = 0;
        for &(text, x, size, font, raise) in pieces {
            d.styled(text, x * PT, (y - raise) * PT, size * PT, font);
            n += text.chars().filter(|c| *c != ' ').count();
        }
        counts.push((y, n));
    }
    let mut input = d.build();
    input.fonts.push(Font {
        name: b"CMTT10".to_vec(),
        ..Font::default()
    });
    let mut lines = Vec::new();
    let mut start = 0;
    for (y, n) in counts {
        let glyphs: Vec<usize> = (start..start + n).collect();
        start += n;
        let rects: Vec<Rect> = glyphs
            .iter()
            .filter_map(|&g| input.glyphs.get(g).map(|g| g.rect()))
            .collect();
        let x = rects.iter().map(|r| r.x).min().unwrap_or(0);
        let right = rects.iter().map(|r| r.x + r.w).max().unwrap_or(0);
        let top = rects.iter().map(|r| r.y).min().unwrap_or(0);
        let bottom = rects.iter().map(|r| r.y + r.h).max().unwrap_or(0);
        let size = glyphs
            .iter()
            .filter_map(|&g| input.glyphs.get(g).map(|g| g.size))
            .max()
            .unwrap_or(0);
        lines.push(Line {
            page: 0,
            glyphs,
            bbox: Rect {
                x,
                y: top,
                w: right - x,
                h: bottom - top,
            },
            baseline: y * PT,
            size,
        });
    }
    (input, lines)
}

/// 段ごと、セルごとの行の文字列。上付きは `^` で、太字は `*` で、等幅は `` ` `` で囲む。
fn shape(rows: &[AuthorRow]) -> Vec<Vec<Vec<String>>> {
    rows.iter()
        .map(|r| {
            r.cells
                .iter()
                .map(|c| {
                    c.lines
                        .iter()
                        .map(|l| {
                            l.iter()
                                .map(|s| {
                                    let t = String::from_utf8(s.text.clone()).unwrap_or_default();
                                    let t = if s.mono { format!("`{t}`") } else { t };
                                    let t = if s.bold { format!("*{t}*") } else { t };
                                    if s.sup { format!("^{t}^") } else { t }
                                })
                                .collect::<String>()
                        })
                        .collect()
                })
                .collect()
        })
        .collect()
}

fn strings(rows: &[&[&[&str]]]) -> Vec<Vec<Vec<String>>> {
    rows.iter()
        .map(|r| {
            r.iter()
                .map(|c| c.iter().map(|s| (*s).to_string()).collect())
                .collect()
        })
        .collect()
}

#[test]
fn 広く空いて横に並ぶ著者のまとまりを段ごとのセルにし名前と所属とメールを縦に積む() {
    // Attention Is All You Need の形：2 人の名前、所属、メールが 3 行で横に並び、その下にもう 1 人。
    let (input, lines) = build(&[
        (
            100,
            &[
                ("Ann Lee", 100, 10, BOLD, 0),
                ("*", 135, 6, REGULAR, 3),
                ("Bo Kim", 300, 10, BOLD, 0),
            ],
        ),
        (
            111,
            &[
                ("Google Brain", 90, 10, REGULAR, 0),
                ("Univ Tokyo", 295, 10, REGULAR, 0),
            ],
        ),
        (
            122,
            &[
                ("ann@g.com", 95, 10, MONO, 0),
                ("bo@u.jp", 300, 10, MONO, 0),
            ],
        ),
        (150, &[("Cy Doe", 200, 10, BOLD, 0)]),
        (161, &[("cy@x.org", 198, 10, MONO, 0)]),
    ]);
    let refs: Vec<&Line> = lines.iter().collect();
    assert_eq!(
        shape(&grid(&input, &refs)),
        strings(&[
            &[
                &["*Ann Lee*^*^", "Google Brain", "`ann@g.com`"],
                &["*Bo Kim*", "Univ Tokyo", "`bo@u.jp`"],
            ],
            &[&["*Cy Doe*", "`cy@x.org`"]],
        ])
    );
}

#[test]
fn 普通の空白で続く行は_1_つのセルにし行間が広く空いたところで段を分ける() {
    // LLaMA の形：コンマで区切った名前の行が続き、広く空けて所属が来る。
    let (input, lines) = build(&[
        (100, &[("Ann Lee, Bo Kim", 100, 12, BOLD, 0)]),
        (114, &[("Cy Doe, Dan Roe", 102, 12, BOLD, 0)]),
        (136, &[("Meta AI", 130, 12, REGULAR, 0)]),
    ]);
    let refs: Vec<&Line> = lines.iter().collect();
    assert_eq!(
        shape(&grid(&input, &refs)),
        strings(&[
            &[&["*Ann Lee, Bo Kim*", "*Cy Doe, Dan Roe*"]],
            &[&["Meta AI"]],
        ])
    );
}

#[test]
fn 断片の数か横の範囲が前の行と合わない行は別の段にする() {
    // 3 人の名前の行の下に、1 つにつないだ所属の行が狭い行間で続く（DPO の形）。
    let (input, lines) = build(&[
        (
            100,
            &[
                ("Ann", 100, 10, BOLD, 0),
                ("Bo", 200, 10, BOLD, 0),
                ("Cy", 300, 10, BOLD, 0),
            ],
        ),
        (111, &[("Stanford University", 150, 10, REGULAR, 0)]),
    ]);
    let refs: Vec<&Line> = lines.iter().collect();
    assert_eq!(
        shape(&grid(&input, &refs)),
        strings(&[
            &[&["*Ann*"], &["*Bo*"], &["*Cy*"]],
            &[&["Stanford University"]]
        ])
    );
}

#[test]
fn 著者の行がなければ段は空() {
    let input = Doc::new().page(100, 100).build();
    assert!(grid(&input, &[]).is_empty());
}

#[test]
fn 等幅のフォントを名前で見分ける() {
    for name in [
        "CMTT10",
        "SFTT1000",
        "Inconsolatazi4-Regular",
        "NimbusMonL-Regu",
        "Courier",
    ] {
        assert!(mono_font(name.as_bytes()), "{name}");
    }
    // Monotype 社の書体（MonotypeCorsiva、MonotypeSorts）は名前に `Mono` を含むが等幅ではない。
    for name in [
        "NimbusRomNo9L-Regu",
        "CMR10",
        "ArialMT",
        "MonotypeCorsiva",
        "MonotypeSorts",
        "",
    ] {
        assert!(!mono_font(name.as_bytes()), "{name}");
    }
}
