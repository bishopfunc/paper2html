// 確認用の PDF から書き出したコアの入力（fixtures/tex/math-*.input.txt）で、組み立てた TeX を、元の TeX と正規化して比べる
// （設計書 14 章「数式」）。一致率と適合率を fixtures/tex/<名前>.math-score.json に記録し、下がったら失敗させる。
//
// 行はコアの文字の流れの担当が作る（crate::lines）が、この試験では数式の判定だけを確かめるため、
// 設計書 7 章「段組みと読み順の復元」の 2 の 1 つ目と 2 つ目の条件を簡単にした規則で、ここで行を作る。
// 段落と別行数式の並べ方も crate::paragraph::group_blocks と同じ順にここで並べる。
//
// 組み立てた TeX は fixtures/tex/<名前>.math-out.txt に残し、KaTeX で描けることを
// extension/test/integration/math-katex.test.ts が確かめる。
// 出力が変わったら、PDF2HTML_UPDATE_MATH_FIXTURES=1 cargo test -p pdf2html-core fixture で書き直し、同じ PR でコミットする。

use super::normalize::{matched, normalize};
use super::{assemble, find_display_in_column, find_inline};
use crate::lines;
use crate::types::{Font, Glyph, Input, Line, LineGroup, MathClass, PageInfo, Rect, Rule, Span};
use std::path::PathBuf;

const NAMES: &[&str] = &["math-cm", "math-ptm"];

fn fixture_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/tex")
}

fn hex(s: &str) -> Vec<u8> {
    (0..s.len() / 2)
        .map(|i| u8::from_str_radix(&s[2 * i..2 * i + 2], 16).expect("16 進"))
        .collect()
}

/// math-dump.ts の書き出しを読み、コアの入力にする。
fn load(name: &str) -> Input {
    let text = std::fs::read_to_string(fixture_dir().join(format!("{name}.input.txt")))
        .expect("入力のファイル");
    let mut input = Input::default();
    for line in text.lines() {
        if line.starts_with('#') || line.is_empty() {
            continue;
        }
        let t: Vec<&str> = line.split(' ').collect();
        let num = |k: usize| t[k].parse::<i32>().expect("整数");
        match t[0] {
            "font" => input.fonts.push(Font {
                name: hex(t.get(3).copied().unwrap_or("")),
                flags: num(1) as u32,
                math_class: MathClass::from_i32(num(2)).expect("math_class"),
            }),
            "page" => {
                let index = input.pages.len();
                input.pages.push(PageInfo {
                    index,
                    width: num(1),
                    height: num(2),
                    glyphs: Span {
                        start: input.glyphs.len(),
                        len: 0,
                    },
                    rules: Span {
                        start: input.rules.len(),
                        len: 0,
                    },
                    ..PageInfo::default()
                });
            }
            "glyph" => {
                let bytes = hex(t[8]);
                let start = input.text.len();
                input.text.extend_from_slice(&bytes);
                input.glyphs.push(Glyph {
                    text: Span {
                        start,
                        len: bytes.len(),
                    },
                    x: num(1),
                    y: num(2),
                    w: num(3),
                    h: num(4),
                    depth: num(5),
                    font_id: num(6) as usize,
                    size: num(7),
                });
                input.pages.last_mut().expect("ページ").glyphs.len += 1;
            }
            "rule" => {
                input.rules.push(Rule {
                    rect: Rect {
                        x: num(1),
                        y: num(2),
                        w: num(3),
                        h: num(4),
                    },
                });
                input.pages.last_mut().expect("ページ").rules.len += 1;
            }
            other => panic!("知らない行：{other}"),
        }
    }
    input
}

/// 字形を、縦の範囲が基準の字形と半分以上重なり、横の隙間がフォントサイズ以内の行にまとめる（7 章の手順 2 の簡易版）。
fn build_lines(input: &Input, page: usize) -> Vec<Line> {
    let info = &input.pages[page];
    // (基準の字形, 字形の列, 右端)
    let mut groups: Vec<(usize, Vec<usize>, i32)> = Vec::new();
    for gi in info.glyphs.range() {
        let g = input.glyphs[gi];
        let r = g.rect();
        let found = groups.iter_mut().find(|(ref_id, _, right)| {
            let rg = input.glyphs[*ref_id].rect();
            let overlap = r.bottom().min(rg.bottom()) - r.y.max(rg.y);
            let shorter = r.h.min(rg.h);
            let gap = g.x - *right;
            // 基準より小さい字形（添字）は、縦の範囲が少しでも重なれば同じ行に入れる。
            // 設計書の「半分以上」では、インライン数式の ∫ の上の添字（7 pt で 5.56 pt 上）が行から外れたため（実測、2026-12-04）。
            let small = g.size * 100 < input.glyphs[*ref_id].size * 85;
            let vertical = if small {
                overlap > 0
            } else {
                overlap * 2 >= shorter
            };
            vertical && gap <= g.size && g.x >= rg.x - g.size
        });
        match found {
            Some((ref_id, members, right)) => {
                members.push(gi);
                *right = (*right).max(g.x + g.w);
                if g.size > input.glyphs[*ref_id].size {
                    *ref_id = gi;
                }
            }
            None => groups.push((gi, vec![gi], g.x + g.w)),
        }
    }
    let mut out: Vec<Line> = groups
        .into_iter()
        .filter_map(|(_, mut members, _)| {
            members.sort_by_key(|&i| (input.glyphs[i].x, i));
            lines::make_line(input, page, members)
        })
        .collect();
    // 段の中で、ベースラインの差が本文のフォントサイズの 0.2 倍以下の断片をつなぎ直す（7 章の手順 5 の簡易版）。
    // CMEX の字形の y は本文のベースラインからずれ、前の本文の行と重なりうるので、CMEX の字形だけの断片はつながない。
    let body = lines::body_font_size(input);
    let cmex = |gi: usize| {
        input
            .glyph_font(gi)
            .is_some_and(|f| f.math_class == MathClass::LargeSymbol)
    };
    let key = |l: &Line| -> Option<i32> {
        l.glyphs
            .iter()
            .copied()
            .filter(|&g| !cmex(g))
            .map(|g| input.glyphs[g].y)
            .max()
    };
    out.sort_by_key(|l| (key(l).unwrap_or(l.baseline), l.bbox.x));
    let mut joined: Vec<Line> = Vec::new();
    for l in out {
        let k = key(&l);
        match joined.last_mut() {
            Some(prev)
                if k.is_some() && key(prev).is_some_and(|pk| (k.unwrap_or(0) - pk) * 5 <= body) =>
            {
                let mut members = prev.glyphs.clone();
                members.extend(l.glyphs.iter().copied());
                members.sort_by_key(|&i| (input.glyphs[i].x, i));
                *prev = lines::make_line(input, page, members).expect("字形がある");
            }
            _ => joined.push(l),
        }
    }
    joined.sort_by_key(|l| (l.bbox.y, l.bbox.x));
    joined
}

/// 段の左右の端：全ページの行の外接矩形の左右の端（1 段組みの確認用の PDF なので、本文の版面になる）。
fn text_block(input: &Input) -> (i32, i32) {
    let all: Vec<Line> = (0..input.pages.len())
        .flat_map(|p| build_lines(input, p))
        .collect();
    let left = all.iter().map(|l| l.bbox.x).min().unwrap_or(0);
    let right = all.iter().map(|l| l.bbox.right()).max().unwrap_or(0);
    (left, right)
}

/// 1 つの数式の出力（`D` か `I` と、TeX か失敗の理由）。
fn convert_math(input: &Input) -> Vec<(bool, Result<String, String>)> {
    let body = lines::body_font_size(input);
    let mut out = Vec::new();
    let mut emit = |span: &crate::types::MathSpan, display: bool| {
        let tex = assemble(input, span, display, body)
            .map(|t| String::from_utf8(t).expect("UTF-8"))
            .map_err(|e| format!("{e:?}"));
        out.push((display, tex));
    };
    let (x_min, x_max) = text_block(input);
    for page in 0..input.pages.len() {
        let page_lines = build_lines(input, page);
        let displays = find_display_in_column(input, &page_lines, x_min, x_max, body);
        let mut used = vec![false; page_lines.len()];
        for d in &displays {
            for &li in &d.lines {
                used[li] = true;
            }
        }
        let mut group: Vec<Line> = Vec::new();
        let flush = |group: &mut Vec<Line>, emit: &mut dyn FnMut(&crate::types::MathSpan, bool)| {
            if group.is_empty() {
                return;
            }
            let g = LineGroup {
                page,
                lines: std::mem::take(group),
            };
            for span in find_inline(input, &g, body) {
                emit(&span, false);
            }
        };
        for (li, line) in page_lines.iter().enumerate() {
            if let Some(d) = displays.iter().find(|d| d.lines.first() == Some(&li)) {
                flush(&mut group, &mut emit);
                emit(&d.span, true);
            }
            if !used[li] {
                group.push(line.clone());
            }
        }
        flush(&mut group, &mut emit);
    }
    out
}

fn expected(name: &str) -> Vec<String> {
    std::fs::read_to_string(fixture_dir().join(format!("{name}.math.txt")))
        .expect("期待する TeX の一覧")
        .lines()
        .filter(|l| !l.is_empty() && !l.starts_with('%'))
        .map(str::to_string)
        .collect()
}

/// 記録した一致率と適合率（一致した数、期待した数、出力した数）。
fn read_score(name: &str) -> Option<(usize, usize, usize)> {
    let text =
        std::fs::read_to_string(fixture_dir().join(format!("{name}.math-score.json"))).ok()?;
    let field = |key: &str| -> Option<usize> {
        let at = text.find(&format!("\"{key}\""))?;
        let rest = &text[at + key.len() + 2..];
        let rest = rest.trim_start_matches([':', ' ']);
        let end = rest.find(|c: char| !c.is_ascii_digit())?;
        rest[..end].parse().ok()
    };
    Some((field("matched")?, field("expected")?, field("output")?))
}

fn score_json(m: usize, e: usize, o: usize) -> String {
    let ratio = |a: usize, b: usize| if b == 0 { 0.0 } else { a as f64 / b as f64 };
    format!(
        "{{\n  \"matched\": {m},\n  \"expected\": {e},\n  \"output\": {o},\n  \"recall\": {:.3},\n  \"precision\": {:.3}\n}}\n",
        ratio(m, e),
        ratio(m, o)
    )
}

fn out_text(outputs: &[(bool, Result<String, String>)]) -> String {
    let mut s = String::from(
        "# 組み立てた数式（D は別行数式、I はインライン数式。! は組み立ての失敗）。fixture_tests.rs が書き出す。\n",
    );
    for (display, tex) in outputs {
        let kind = if *display { 'D' } else { 'I' };
        match tex {
            Ok(t) => s.push_str(&format!("{kind}\t{t}\n")),
            Err(e) => s.push_str(&format!("{kind}\t!{e}\n")),
        }
    }
    s
}

#[test]
fn 確認用の_pdf_の数式を正規化して比べ_一致率と適合率が記録より下がらない() {
    let update = std::env::var("PDF2HTML_UPDATE_MATH_FIXTURES").is_ok_and(|v| v == "1");
    for name in NAMES {
        let input = load(name);
        assert_eq!(
            crate::validate::validate(&input),
            Ok(()),
            "{name} の入力は検査を通る"
        );
        let outputs = convert_math(&input);
        let want: Vec<String> = expected(name).iter().map(|t| normalize(t)).collect();
        let got: Vec<String> = outputs
            .iter()
            .map(|(_, t)| match t {
                Ok(t) => normalize(t),
                Err(e) => format!("!{e}"),
            })
            .collect();
        let m = matched(&want, &got);
        let (e, o) = (want.len(), got.len());
        if let Some((pm, pe, po)) = read_score(name) {
            // 一致率 m/e と適合率 m/o が、記録した値より下がっていないこと（分母を払って比べる）。
            assert!(
                m * pe >= pm * e,
                "{name} の一致率が下がった：{m}/{e}（記録は {pm}/{pe}）"
            );
            assert!(
                m * po >= pm * o,
                "{name} の適合率が下がった：{m}/{o}（記録は {pm}/{po}）"
            );
        }
        let out_path = fixture_dir().join(format!("{name}.math-out.txt"));
        let score_path = fixture_dir().join(format!("{name}.math-score.json"));
        let new_out = out_text(&outputs);
        let new_score = score_json(m, e, o);
        if update {
            std::fs::write(&out_path, &new_out).expect("書き出す");
            std::fs::write(&score_path, &new_score).expect("書き出す");
        } else {
            let old_out = std::fs::read_to_string(&out_path).unwrap_or_default();
            let old_score = std::fs::read_to_string(&score_path).unwrap_or_default();
            assert!(
                old_out == new_out && old_score == new_score,
                "{name} の出力か値が変わった。PDF2HTML_UPDATE_MATH_FIXTURES=1 で書き直してコミットする\n{new_score}\n{new_out}"
            );
        }
    }
}
