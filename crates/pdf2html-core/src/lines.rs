//! 字形から行の断片を作る（設計書 7 章「段組みと読み順の復元」の 1 と 2）と、行の文字列と本文のフォントサイズ
//! （7 章「本文のフォントサイズ」）。
//!
//! 担当：コアの文字の流れ。

use crate::thresholds;
use crate::types::{Coord, Glyph, Input, Line, Rect};
use std::collections::BTreeMap;

/// 1 ページの字形から行の断片を作る。
///
/// - 入力：検査済みの `input` と、ページの番号 `page`（`input.pages` の中の位置）。
/// - 出力：行の断片の列（ページの中の上から下、同じ高さなら左から右の順）と、ページの外にあるとして除いた字形の番号。
///   断片の字形と除いた字形を合わせると、そのページの字形の番号をちょうど 1 回ずつ含む。
/// - 断片は、段を見つけるために横の隙間で仮に分けたものである（手順 2）。
///   断片のつなぎ直しは [`crate::layout::layout_page`] が段を決めたあとに行う（手順 5）。
///
/// ページの外の字形は、外接矩形の中心がページの矩形（端を含む）の外にあるものとする（手順 1）。
/// ベースラインの左端で判定すると、ページの左端にかかる字形の扱いが字形の幅で変わるため。
pub fn build_page_lines(input: &Input, page: usize) -> (Vec<Line>, Vec<usize>) {
    let mut inside = Vec::new();
    let mut outside = Vec::new();
    let Some(info) = input.pages.get(page) else {
        return (Vec::new(), Vec::new());
    };
    let page_rect = Rect {
        x: 0,
        y: 0,
        w: info.width,
        h: info.height,
    };
    for gi in info.glyphs.range() {
        match input.glyphs.get(gi) {
            Some(g) => {
                let (cx, cy) = center(&g.rect());
                if page_rect.contains_point(cx, cy) {
                    inside.push(gi);
                } else {
                    outside.push(gi);
                }
            }
            None => outside.push(gi),
        }
    }
    (fragments(input, page, inside), outside)
}

/// 矩形の中心。
pub fn center(r: &Rect) -> (Coord, Coord) {
    (r.x.saturating_add(r.w / 2), r.y.saturating_add(r.h / 2))
}

/// 作りかけの断片。
struct Open {
    glyphs: Vec<usize>,
    /// 基準の字形（最もフォントサイズの大きい字形、同じなら最初の字形）。
    base: usize,
    /// 字形の右端の最大値。
    right: Coord,
}

/// 断片 `o` の字形のうち、字形 `g` の核：後ろから見て、右端と `g` の左端の隙間が 2 つ目の条件の上限以内で、
/// `g` のフォントサイズがその 0.85 倍より小さい最初の字形（手順 2 の 2 つ目の但し書き）。
///
/// 最後の字形だけを見ないのは、`π^*_θ` の `θ` のように、同じ大きさの添字が `∗` の直前に来るためである。
fn nucleus<'a>(input: &'a Input, o: &Open, g: &Glyph) -> Option<&'a Glyph> {
    let reach = thresholds::LINE_FRAGMENT_GAP.of(g.size);
    for &gi in o.glyphs.iter().rev() {
        let h = input.glyphs.get(gi)?;
        // x の順に足したので、隙間の上限より左で終わる字形があれば、それより前の字形は核にしない。
        if i64::from(h.rect().right()) + reach < i64::from(g.x) {
            return None;
        }
        if !thresholds::SCRIPT_SIZE.ge(i64::from(g.size), i64::from(h.size)) {
            return Some(h);
        }
    }
    None
}

/// 根号がベースラインから下に垂れる TeX の記号のフォント（cmsy と、同じ字形の寸法の Latin Modern）の名前の先頭。
/// Adobe の Symbol（StandardSymL）の根号はベースラインの上にあるので含めない。
const TEX_SYMBOL_FONTS: [&[u8]; 4] = [b"CMSY", b"CMBSY", b"LMMathSymbols", b"lmsy"];

/// 行に入れる字形の縦の範囲。ふつうは字形の外接矩形で、TeX の記号のフォントの根号（`√`）だけは、ベースラインから下へ
/// フォントサイズ分とする（手順 2 の但し書き）。cmsy10 の根号は高さ 0.04 em、深さ 0.96 em で、ベースラインが根号の上の
/// 横線の高さにあるが、pdf.js はフォント全体の高さと深さを返すので、インライン数式の `\sqrt{d_k}` の根号が
/// 1 本上の行に入り、上の行の語に重なって描かれたため（Attention の 3.2.1 節、2026-12-07）。
/// Adobe の Symbol の根号（AFM の外接矩形は -38〜917）はベースラインに載るので、外接矩形のままにする。
/// 下へ伸ばすと、下の行に入るため（レビューの指摘、2026-12-07）。
///
/// CMEX の大きさを決めた区切り（`\bigl(`〜`\Biggr)`）は、外接矩形の上端から、ベースラインの下へ cmex10 の高さと深さの和までとする
/// （同じ但し書き）。pdf.js は CMEX のフォント全体の高さと深さ（0.04 em と 0.6 em）を返し、字形の下半分が抜けるので、
/// インライン数式の `\exp\Bigl(\frac{1}{\beta} r\Bigr)` の括弧と分子の `1` が 1 本上の行の断片になり、段落の先頭に
/// `(1 )` と描かれたため（DPO の 4 節、2026-12-07）。
fn line_rect(input: &Input, gi: usize, g: &Glyph) -> Rect {
    let font = input.glyph_font(gi);
    let radical = input.glyph_text(gi) == "√".as_bytes()
        && font.is_some_and(|f| {
            f.math_class == crate::types::MathClass::Symbol
                && TEX_SYMBOL_FONTS.iter().any(|p| f.name.starts_with(p))
        });
    if radical {
        return Rect {
            x: g.x,
            y: g.y,
            w: g.w,
            h: g.size,
        };
    }
    let rect = g.rect();
    if font.is_some_and(|f| f.math_class == crate::types::MathClass::LargeSymbol)
        && let Some(tenths) = sized_delim(input.glyph_text(gi))
    {
        let bottom = i64::from(g.y) + i64::from(g.size) * tenths / 10;
        let bottom = Coord::try_from(bottom).unwrap_or(Coord::MAX);
        if bottom > rect.bottom() {
            return Rect {
                h: bottom.saturating_sub(rect.y),
                ..rect
            };
        }
    }
    rect
}

/// 1 文字の字形の文字列が CMEX の大きさを決めた区切りなら、その高さと深さの和（フォントサイズの 10 分の 1 を単位にした値）。
fn sized_delim(text: &[u8]) -> Option<i64> {
    let s = core::str::from_utf8(text).ok()?;
    let mut chars = s.chars();
    let c = chars.next()?;
    if chars.next().is_some() {
        return None;
    }
    crate::math::symbols::cmex_delim_depth_tenths(c)
}

/// 2 つの縦の範囲（上端と下端）の重なり。重ならなければ 0 以下。
pub fn vertical_overlap(a: &Rect, b: &Rect) -> i64 {
    i64::from(a.bottom().min(b.bottom())) - i64::from(a.y.max(b.y))
}

/// 2 つの縦の範囲が、背の低いほうの高さの半分以上重なるか（手順 2 の 1 つ目の条件）。
pub fn overlaps_enough(a: &Rect, b: &Rect) -> bool {
    let overlap = vertical_overlap(a, b);
    let shorter = i64::from(a.h.min(b.h));
    overlap > 0 && thresholds::LINE_VERTICAL_OVERLAP.ge(overlap, shorter)
}

/// 基準の字形より小さい字形（上付きと下付き）が、基準の字形と縦の範囲で少しでも重なるか（手順 2 の 1 つ目の条件の但し書き）。
///
/// 小さい字形は、フォントサイズが基準の字形の 0.85 倍より小さいもの（[`thresholds::SCRIPT_SIZE`]）とする。
/// 半分以上の重なりだけでは、インライン数式の ∫ の上の添字と `e^{-x^2}` の `2` が本文の行に入らず、
/// 1 字だけの行として本文の行の間に並び、段落を割るため（`math-cm.tex`、`large.tex` で起きた、2026-12-04）。
pub fn script_overlaps(g: &Glyph, base: &Glyph) -> bool {
    !thresholds::SCRIPT_SIZE.ge(i64::from(g.size), i64::from(base.size))
        && vertical_overlap(&g.rect(), &base.rect()) > 0
}

/// 字形の番号の列から断片を作る（手順 2）。字形を x の順に見ていき、条件を満たす断片のうち
/// 縦の重なりの最も大きい断片に足す。
fn fragments(input: &Input, page: usize, mut glyphs: Vec<usize>) -> Vec<Line> {
    glyphs.sort_by_key(|&gi| {
        let g = input.glyphs.get(gi).copied().unwrap_or_default();
        (g.x, g.y, gi)
    });
    // 断片に足せる隙間の上限は、その断片と字形のフォントサイズで決まる。
    // ページの最大のフォントサイズより右に離れた断片には、もう足せないので、作りかけの列から外して探す数を抑える。
    let max_size = glyphs
        .iter()
        .filter_map(|&gi| input.glyphs.get(gi))
        .map(|g| g.size)
        .max()
        .unwrap_or(0);
    let max_gap = thresholds::LINE_FRAGMENT_GAP.of(max_size);
    let mut open: Vec<Open> = Vec::new();
    let mut done: Vec<Open> = Vec::new();
    for gi in glyphs {
        let Some(g) = input.glyphs.get(gi) else {
            continue;
        };
        let rect = line_rect(input, gi, g);
        // x の順に見ているので、右端が遠く左にある断片は、この後の字形も足せない。
        let mut k = 0;
        while k < open.len() {
            let far = open
                .get(k)
                .is_some_and(|o| i64::from(o.right) + max_gap < i64::from(g.x));
            if far {
                done.push(open.swap_remove(k));
            } else {
                k += 1;
            }
        }
        let mut best: Option<(usize, i64)> = None;
        for (k, o) in open.iter().enumerate() {
            let Some(base) = input.glyphs.get(o.base) else {
                continue;
            };
            // 基準の字形も、行に入れる字形と同じ決め方の縦の範囲で比べる（括弧で始まる断片のため）。
            let base_rect = line_rect(input, o.base, base);
            // 添字の添字は、基準の字形ではなく直前の核の字形と重なる（手順 2 の 2 つ目の但し書き）。
            // 本文の字形のように基準の字形より小さくない字形は、核を探さない（探す手間を添字だけにする）。
            let last = if thresholds::SCRIPT_SIZE.ge(i64::from(g.size), i64::from(base.size)) {
                None
            } else {
                nucleus(input, o, g).filter(|l| script_overlaps(g, l))
            };
            if !overlaps_enough(&rect, &base_rect) && !script_overlaps(g, base) && last.is_none() {
                continue;
            }
            // 隙間は、断片の基準の字形と足す字形のフォントサイズの小さいほうと比べる。
            // 大きいほうと比べると、2 段組みの右の段の見出し（14.4 pt）が、段間 10 pt を越えて左の段の本文の行に足されるため。
            let gap = i64::from(g.x) - i64::from(o.right);
            if gap > thresholds::LINE_FRAGMENT_GAP.of(g.size.min(base.size)) {
                continue;
            }
            let mut overlap = vertical_overlap(&rect, &base_rect);
            if let Some(l) = last {
                overlap = overlap.max(vertical_overlap(&rect, &l.rect()));
            }
            if best.is_none_or(|(_, b)| overlap > b) {
                best = Some((k, overlap));
            }
        }
        match best.and_then(|(k, _)| open.get_mut(k)) {
            Some(o) => {
                o.glyphs.push(gi);
                o.right = o.right.max(rect.right());
                let base_size = input.glyphs.get(o.base).map_or(0, |b| b.size);
                if g.size > base_size {
                    o.base = gi;
                }
            }
            None => open.push(Open {
                glyphs: vec![gi],
                base: gi,
                right: rect.right(),
            }),
        }
    }
    done.extend(open);
    let mut lines: Vec<Line> = done
        .into_iter()
        .filter_map(|o| make_line(input, page, o.glyphs))
        .collect();
    sort_lines(&mut lines);
    lines
}

/// 行を上から下（ベースラインの順）、同じベースラインなら左から右に並べる。
pub fn sort_lines(lines: &mut [Line]) {
    lines.sort_by_key(|l| (l.baseline, l.bbox.x, l.glyphs.first().copied()));
}

/// 字形の番号の列から [`Line`] を作る。字形を x の順に並べ、外接矩形と、基準の字形（最もフォントサイズの大きい字形、
/// 同じなら x の順で最初の字形）のベースラインとフォントサイズを求める。列が空なら `None`。
pub fn make_line(input: &Input, page: usize, mut glyphs: Vec<usize>) -> Option<Line> {
    glyphs.sort_by_key(|&gi| {
        let g = input.glyphs.get(gi).copied().unwrap_or_default();
        (g.x, g.y, gi)
    });
    let mut bbox: Option<Rect> = None;
    let mut baseline = 0;
    let mut size = 0;
    for &gi in &glyphs {
        if let Some(g) = input.glyphs.get(gi) {
            let r = g.rect();
            bbox = Some(match bbox {
                Some(b) => b.union(&r),
                None => r,
            });
            if g.size > size {
                size = g.size;
                baseline = g.y;
            }
        }
    }
    bbox.map(|bbox| Line {
        page,
        glyphs,
        bbox,
        baseline,
        size,
    })
}

/// 行の基準の字形（最もフォントサイズの大きい字形、同じなら最初の字形）。
pub fn base_glyph<'a>(input: &'a Input, line: &Line) -> Option<&'a Glyph> {
    let mut best: Option<&Glyph> = None;
    for &gi in &line.glyphs {
        if let Some(g) = input.glyphs.get(gi)
            && best.is_none_or(|b| g.size > b.size)
        {
            best = Some(g);
        }
    }
    best
}

/// 行の字形のフォントサイズの最頻値（同じ数なら小さいほう）。字形がなければ行の `size`。
pub fn size_mode(input: &Input, line: &Line) -> Coord {
    let mut counts: BTreeMap<Coord, usize> = BTreeMap::new();
    for &gi in &line.glyphs {
        if let Some(g) = input.glyphs.get(gi) {
            *counts.entry(g.size).or_insert(0) += 1;
        }
    }
    let mut best = line.size;
    let mut best_count = 0;
    for (&size, &count) in &counts {
        if count > best_count {
            best = size;
            best_count = count;
        }
    }
    best
}

/// 行の文字列（生の UTF-8）。字形の間の隙間が、後ろの字形のフォントサイズの 0.15 倍を超えたら空白を 1 つ入れる
/// （設計書 7 章「段組みと読み順の復元」の 2。空白は字形の隙間だけから決める）。
pub fn line_text(input: &Input, line: &Line) -> Vec<u8> {
    let mut out = Vec::new();
    let mut prev_right: Option<i32> = None;
    for &gi in &line.glyphs {
        let g = match input.glyphs.get(gi) {
            Some(g) => g,
            None => continue,
        };
        if let Some(right) = prev_right
            && needs_space(right, g)
        {
            out.push(b' ');
        }
        out.extend_from_slice(input.glyph_text(gi));
        prev_right = Some(g.x.saturating_add(g.w));
    }
    out
}

/// [`line_text`] の合字を構成する文字に分けた文字列と、そのバイトごとの字形の番号（入れた空白では `None`）。
/// キャプションの始まりのように、文字列で比べる判定に使う（設計書 7 章「段組みと読み順の復元」の 10 の後ろ）。
pub fn line_text_with_glyphs(input: &Input, line: &Line) -> (Vec<u8>, Vec<Option<usize>>) {
    let mut out = Vec::new();
    let mut owners = Vec::new();
    let mut prev_right: Option<i32> = None;
    for &gi in &line.glyphs {
        let Some(g) = input.glyphs.get(gi) else {
            continue;
        };
        if let Some(right) = prev_right
            && needs_space(right, g)
        {
            out.push(b' ');
            owners.push(None);
        }
        let t = decompose_ligatures(input.glyph_text(gi));
        out.extend_from_slice(&t);
        owners.extend(core::iter::repeat_n(Some(gi), t.len()));
        prev_right = Some(g.x.saturating_add(g.w));
    }
    (out, owners)
}

/// 合字（U+FB00〜U+FB06）を構成する文字に分ける（設計書 7 章「段組みと読み順の復元」の 10）。
/// 正しくない UTF-8 のバイトはそのまま残す（検査を通った入力では起きない）。
pub fn decompose_ligatures(text: &[u8]) -> Vec<u8> {
    let Ok(s) = core::str::from_utf8(text) else {
        return text.to_vec();
    };
    let mut out = Vec::with_capacity(text.len());
    for ch in s.chars() {
        match ligature(ch) {
            Some(parts) => out.extend_from_slice(parts.as_bytes()),
            None => {
                let mut buf = [0u8; 4];
                out.extend_from_slice(ch.encode_utf8(&mut buf).as_bytes());
            }
        }
    }
    out
}

/// 合字の構成する文字（Unicode の互換分解と同じ）。合字でなければ `None`。
pub fn ligature(ch: char) -> Option<&'static str> {
    match ch {
        '\u{FB00}' => Some("ff"),
        '\u{FB01}' => Some("fi"),
        '\u{FB02}' => Some("fl"),
        '\u{FB03}' => Some("ffi"),
        '\u{FB04}' => Some("ffl"),
        '\u{FB05}' | '\u{FB06}' => Some("st"),
        _ => None,
    }
}

/// 前の字形の右端 `prev_right` と字形 `g` の間に空白を入れるか（手順 2）。
pub fn needs_space(prev_right: Coord, g: &Glyph) -> bool {
    let gap = i64::from(g.x) - i64::from(prev_right);
    gap > thresholds::SPACE_GAP.of(g.size)
}

/// 本文のフォントサイズ：すべての字形のフォントサイズのうち最も多いもの（設計書 7 章「本文のフォントサイズ」）。
/// 同じ数なら小さいほうにする。字形がなければ 10 pt。
pub fn body_font_size(input: &Input) -> i32 {
    let mut counts: BTreeMap<i32, u64> = BTreeMap::new();
    for g in &input.glyphs {
        let c = counts.entry(g.size).or_insert(0);
        *c = c.saturating_add(1);
    }
    let mut best = 10 * crate::types::PT;
    let mut best_count = 0u64;
    for (&size, &count) in &counts {
        if count > best_count {
            best = size;
            best_count = count;
        }
    }
    best
}

/// 行の基準の字形のフォントサイズを、行の字形の数で重みを付けて数え、最も多いものを返す（設計書 5 章「変換の出力」の `fontSizes`）。
/// 同じ数なら小さいほう。行がなければ `None`。
pub fn dominant_line_size(lines: &[&Line]) -> Option<i32> {
    let mut counts: BTreeMap<i32, u64> = BTreeMap::new();
    for line in lines {
        let c = counts.entry(line.size).or_insert(0);
        *c = c.saturating_add(line.glyphs.len() as u64);
    }
    let mut best = None;
    let mut best_count = 0u64;
    for (&size, &count) in &counts {
        if count > best_count {
            best = Some(size);
            best_count = count;
        }
    }
    best
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::{arbitrary_input, one_page_input, push_glyph};
    use crate::types::PT;
    use proptest::prelude::*;

    /// 字形のない A4 の 1 ページ。
    fn empty_page() -> Input {
        let mut input = one_page_input();
        input.glyphs.clear();
        input.text.clear();
        input
    }

    fn finish(input: &mut Input) {
        input.pages[0].glyphs.len = input.glyphs.len();
    }

    fn texts(input: &Input, lines: &[Line]) -> Vec<String> {
        lines
            .iter()
            .map(|l| String::from_utf8(line_text(input, l)).expect("UTF-8"))
            .collect()
    }

    /// `text` の各文字を、幅 5 pt の字形として x から左に詰めて置く。
    fn word(input: &mut Input, text: &str, x: i32, y: i32) {
        for (i, ch) in text.chars().enumerate() {
            push_glyph(input, &ch.to_string(), x + i as i32 * 5 * PT, y);
        }
    }

    #[test]
    fn 記号のフォントの根号はベースラインから下の行に入れる() {
        // Attention の 3.2.1 節の `\sqrt{d_k}`：根号のベースラインは上の横線の高さ（下の行のベースラインの 8 pt 上）にあり、
        // 外接矩形（高さ 7 pt、深さ 2 pt）で比べると、11 pt 上の行と重なりが大きくなる。
        let mut input = empty_page();
        input.fonts.push(crate::types::Font {
            name: b"CMSY10".to_vec(),
            flags: 0,
            math_class: crate::types::MathClass::Symbol,
        });
        word(&mut input, "above", 0, 89 * PT);
        word(&mut input, "x", 0, 100 * PT);
        push_glyph(&mut input, "√", 5 * PT, 92 * PT);
        if let Some(g) = input.glyphs.last_mut() {
            g.font_id = 1;
        }
        word(&mut input, "d", 10 * PT, 100 * PT);
        finish(&mut input);
        let (lines, _) = build_page_lines(&input, 0);
        assert_eq!(texts(&input, &lines), vec!["above", "x√d"]);
    }

    #[test]
    fn adobe_の_symbol_の根号は外接矩形のまま行に入れる() {
        // Adobe の Symbol の根号はベースラインに載る。下へフォントサイズ分伸ばすと、11 pt 下の行と重なりが大きくなる。
        let mut input = empty_page();
        input.fonts.push(crate::types::Font {
            name: b"Symbol".to_vec(),
            flags: 0,
            math_class: crate::types::MathClass::Symbol,
        });
        word(&mut input, "x", 0, 100 * PT);
        push_glyph(&mut input, "√", 5 * PT, 100 * PT);
        if let Some(g) = input.glyphs.last_mut() {
            g.font_id = 1;
        }
        word(&mut input, "d", 10 * PT, 100 * PT);
        word(&mut input, "below", 0, 111 * PT);
        finish(&mut input);
        let (lines, _) = build_page_lines(&input, 0);
        assert_eq!(texts(&input, &lines), vec!["x√d", "below"]);
    }

    /// CMEX10 のフォントを足し、その番号を返す。
    fn push_cmex(input: &mut Input) -> usize {
        input.fonts.push(crate::types::Font {
            name: b"CMEX10".to_vec(),
            flags: 0,
            math_class: crate::types::MathClass::LargeSymbol,
        });
        input.fonts.len() - 1
    }

    /// CMEX の字形を、pdf.js の返す縦の範囲（高さ 0.04 em、深さ 0.6 em）で置く。
    fn cmex_glyph(input: &mut Input, font: usize, text: &str, x: i32, y: i32) {
        push_glyph(input, text, x, y);
        if let Some(g) = input.glyphs.last_mut() {
            g.font_id = font;
            g.w = 6 * PT;
            g.h = 10 * PT * 4 / 100;
            g.depth = 6 * PT;
        }
    }

    #[test]
    fn 大きさを決めた_cmex_の括弧と分数の分子はインライン数式の本文の行に入れる() {
        // DPO の 4 節の `\exp\Bigl(\frac{1}{\beta} r(x, y)\Bigr)`：`\Bigl(` のベースラインは本文のベースラインの 11 pt 上で、
        // pdf.js の縦の範囲（88.6〜95 pt）は本文の 93〜102 pt と 2 pt しか重ならない。実際の字形は 107 pt まで下へ伸びる。
        let mut input = empty_page();
        let cmex = push_cmex(&mut input);
        word(&mut input, "above", 0, 78 * PT);
        word(&mut input, "exp", 0, 100 * PT);
        cmex_glyph(&mut input, cmex, "\u{10}", 16 * PT, 89 * PT);
        // 分子の `1` と分母の `β`（7 pt）。
        sized(&mut input, "1", 22 * PT + PT / 2, 96 * PT, 7 * PT);
        sized(&mut input, "β", 22 * PT + PT / 2, 103 * PT + PT / 2, 7 * PT);
        word(&mut input, "r", 27 * PT, 100 * PT);
        cmex_glyph(&mut input, cmex, "\u{11}", 32 * PT, 89 * PT);
        finish(&mut input);
        let (lines, _) = build_page_lines(&input, 0);
        assert_eq!(texts(&input, &lines), vec!["above", "exp\u{10}1βr\u{11}"]);
    }

    #[test]
    fn 大きさを決めた_cmex_の括弧で始まる断片にも本文の字形を足す() {
        // 括弧が断片の基準の字形になっても、縦の範囲を実際の字形の大きさで比べる。
        let mut input = empty_page();
        let cmex = push_cmex(&mut input);
        cmex_glyph(&mut input, cmex, "\u{10}", 0, 89 * PT);
        word(&mut input, "x", 6 * PT, 100 * PT);
        cmex_glyph(&mut input, cmex, "\u{11}", 11 * PT, 89 * PT);
        finish(&mut input);
        let (lines, _) = build_page_lines(&input, 0);
        assert_eq!(texts(&input, &lines), vec!["\u{10}x\u{11}"]);
    }

    #[test]
    fn 大きさの分からない_cmex_の字形は_pdf_js_の縦の範囲のまま比べる() {
        // ToUnicode で `{` になった CMEX の字形は、大きさが分からないので、下へ伸ばさない。
        let mut input = empty_page();
        let cmex = push_cmex(&mut input);
        word(&mut input, "x", 0, 100 * PT);
        cmex_glyph(&mut input, cmex, "{", 6 * PT, 89 * PT);
        finish(&mut input);
        let (lines, _) = build_page_lines(&input, 0);
        assert_eq!(texts(&input, &lines), vec!["{", "x"]);
    }

    #[test]
    fn 字形の隙間がフォントサイズの_0_15_倍を超えたら空白を入れる() {
        let mut input = empty_page();
        // 10 pt の字形で、幅 5 pt。隙間 1 pt（0.1 倍）では空白を入れず、2 pt（0.2 倍）では入れる。
        push_glyph(&mut input, "a", 0, 100 * PT);
        push_glyph(&mut input, "b", 6 * PT, 100 * PT);
        push_glyph(&mut input, "c", 13 * PT, 100 * PT);
        finish(&mut input);
        let (lines, _) = build_page_lines(&input, 0);
        assert_eq!(texts(&input, &lines), vec!["ab c"]);
    }

    #[test]
    fn ページの外の字形を除く() {
        let mut input = one_page_input();
        push_glyph(&mut input, "z", -5 * PT, 100 * PT);
        finish(&mut input);
        let (lines, outside) = build_page_lines(&input, 0);
        assert_eq!(outside, vec![input.glyphs.len() - 1]);
        assert_eq!(lines.len(), 1);
    }

    #[test]
    fn 外接矩形の中心がページの中にあれば左端がページの外でも除かない() {
        let mut input = empty_page();
        push_glyph(&mut input, "a", -2 * PT, 100 * PT);
        finish(&mut input);
        let (lines, outside) = build_page_lines(&input, 0);
        assert_eq!(outside, Vec::<usize>::new());
        assert_eq!(lines.len(), 1);
    }

    /// フォントサイズ `size` pt の字形を置く（幅は 0.5 倍、高さは 0.7 倍、深さは 0.2 倍）。
    fn sized(input: &mut Input, text: &str, x: i32, y: i32, size: i32) {
        push_glyph(input, text, x, y);
        if let Some(g) = input.glyphs.last_mut() {
            g.size = size;
            g.w = size / 2;
            g.h = size * 7 / 10;
            g.depth = size / 5;
        }
    }

    #[test]
    fn 添字の添字は上の行の基準の字形とわずかに重なっても直前の字形の行に入れる() {
        // DPO の論文の PDF の `objectiv∗e`：下の行の分子 `π^*_θ` の `∗`（5 pt）が、上の行の字形とだけわずかに重なる。
        let mut input = empty_page();
        // 上の行：ベースライン 101 pt、縦の範囲 94〜103 pt。
        word(&mut input, "objective", 50 * PT, 101 * PT);
        // 下の行：`r`（10 pt、107〜116 pt）、分子の `π`（7 pt、105.1〜111.4 pt）、その右肩の `∗`（5 pt、102.5〜107 pt）。
        sized(&mut input, "r", 60 * PT, 114 * PT, 10 * PT);
        // `π` の右下の `θ`（5 pt）を、`∗` より少し左に置く。`∗` の核は直前の `θ` ではなく `π`。
        sized(&mut input, "π", 65 * PT, 110 * PT, 7 * PT);
        sized(&mut input, "θ", 68 * PT + PT / 4, 112 * PT, 5 * PT);
        sized(&mut input, "∗", 68 * PT + PT / 2, 106 * PT, 5 * PT);
        finish(&mut input);
        let (lines, _) = build_page_lines(&input, 0);
        assert_eq!(texts(&input, &lines), vec!["objective", "rπθ∗"]);
    }

    #[test]
    fn 横の隙間がフォントサイズの_0_8_倍を超えたら断片を分ける() {
        let mut input = empty_page();
        // 左の段の語の右端は 85 pt。右の段の語は 9 pt 離す（10 pt の字形の 0.9 倍）。
        // 標準の article の 2 段組みは段間が 10 pt で、本文のフォントサイズと同じなので、1.0 倍では分けられない。
        word(&mut input, "left", 65 * PT, 100 * PT);
        word(&mut input, "right", 94 * PT, 100 * PT);
        finish(&mut input);
        let (lines, _) = build_page_lines(&input, 0);
        assert_eq!(texts(&input, &lines), vec!["left", "right"]);
    }

    #[test]
    fn 横の隙間がフォントサイズの_0_8_倍以下なら同じ断片に足す() {
        let mut input = empty_page();
        word(&mut input, "left", 65 * PT, 100 * PT);
        word(&mut input, "right", 93 * PT, 100 * PT);
        finish(&mut input);
        let (lines, _) = build_page_lines(&input, 0);
        assert_eq!(texts(&input, &lines), vec!["left right"]);
    }

    #[test]
    fn 横の隙間は小さいほうのフォントサイズと比べる() {
        let mut input = empty_page();
        // 10 pt の本文の右端は 85 pt。10 pt 離れた 14 pt の見出しは、14 pt の 0.8 倍（11.2 pt）以内でも分ける。
        word(&mut input, "left", 65 * PT, 100 * PT);
        word(&mut input, "Head", 95 * PT, 100 * PT);
        let n = input.glyphs.len();
        for g in &mut input.glyphs[n - 4..] {
            g.size = 14 * PT;
            g.h = 10 * PT;
        }
        finish(&mut input);
        let (lines, _) = build_page_lines(&input, 0);
        assert_eq!(texts(&input, &lines), vec!["left", "Head"]);
    }

    #[test]
    fn 上付きと下付きの字形は本文の行に入る() {
        let mut input = empty_page();
        word(&mut input, "x", 100 * PT, 100 * PT);
        // 7 pt の上付き：ベースラインが 3 pt 高い。縦の範囲は 92〜98.4 pt で、本文の 93〜102 pt と 5.4 pt 重なる。
        push_glyph(&mut input, "2", 105 * PT, 97 * PT);
        let last = input.glyphs.len() - 1;
        input.glyphs[last].size = 7 * PT;
        input.glyphs[last].h = 5 * PT;
        input.glyphs[last].depth = PT + 26;
        finish(&mut input);
        let (lines, _) = build_page_lines(&input, 0);
        assert_eq!(texts(&input, &lines), vec!["x2"]);
        assert_eq!(lines[0].size, 10 * PT);
    }

    #[test]
    fn 縦の範囲が半分も重ならない小さい上付きの字形も本文の行に入る() {
        let mut input = empty_page();
        // 本文の x の縦の範囲は 93〜102 pt。
        word(&mut input, "e", 100 * PT, 100 * PT);
        // `e^{-x^2}` の `2`（5 pt）：縦の範囲は 90〜94.5 pt で、本文と 1.5 pt（5 pt の字形の高さの 3 分の 1）だけ重なる。
        push_glyph(&mut input, "2", 105 * PT, 93 * PT);
        let last = input.glyphs.len() - 1;
        input.glyphs[last].size = 5 * PT;
        input.glyphs[last].h = 3 * PT;
        input.glyphs[last].depth = 3 * PT / 2;
        finish(&mut input);
        let (lines, _) = build_page_lines(&input, 0);
        assert_eq!(texts(&input, &lines), vec!["e2"]);
    }

    #[test]
    fn 本文と同じ大きさの字形は縦の範囲が半分以上重ならなければ本文の行に入れない() {
        let mut input = empty_page();
        word(&mut input, "a", 100 * PT, 100 * PT);
        // 縦の範囲は 87〜96 pt で、本文の 93〜102 pt と 3 pt（高さ 9 pt の 3 分の 1）だけ重なる。
        word(&mut input, "b", 106 * PT, 94 * PT);
        finish(&mut input);
        let (lines, _) = build_page_lines(&input, 0);
        assert_eq!(texts(&input, &lines), vec!["b", "a"]);
    }

    #[test]
    fn 半行ずれた左右の段の行は_1_本の断片にまとまらない() {
        let mut input = empty_page();
        // 左の段の 2 行（ベースライン 100 pt と 112 pt）と、右の段の 1 行（106 pt）。段間は 4 pt しかないが、
        // 右の行は左の 2 行のどちらとも縦の範囲が半分以上は重ならない。
        word(&mut input, "aaaa", 60 * PT, 100 * PT);
        word(&mut input, "bbbb", 60 * PT, 112 * PT);
        word(&mut input, "cccc", 84 * PT, 106 * PT);
        finish(&mut input);
        let (lines, _) = build_page_lines(&input, 0);
        assert_eq!(texts(&input, &lines), vec!["aaaa", "cccc", "bbbb"]);
    }

    #[test]
    fn 断片は上から下同じ高さなら左から右に並べる() {
        let mut input = empty_page();
        word(&mut input, "lower", 60 * PT, 200 * PT);
        word(&mut input, "right", 300 * PT, 100 * PT);
        word(&mut input, "left", 60 * PT, 100 * PT);
        finish(&mut input);
        let (lines, _) = build_page_lines(&input, 0);
        assert_eq!(texts(&input, &lines), vec!["left", "right", "lower"]);
    }

    #[test]
    fn 本文のフォントサイズは最も多いフォントサイズにする() {
        let mut input = one_page_input();
        push_glyph(&mut input, "x", 0, 0);
        let last = input.glyphs.len() - 1;
        input.glyphs[last].size = 20 * PT;
        assert_eq!(body_font_size(&input), 10 * PT);
    }

    /// 字形の数が n で、基準の字形のフォントサイズが size の行。
    fn sized_line(size: i32, n: usize) -> Line {
        Line {
            glyphs: (0..n).collect(),
            size,
            ..Line::default()
        }
    }

    #[test]
    fn 行のフォントサイズは行の数ではなく字形の数で重みを付けて最も多いものにする() {
        let short_a = sized_line(9 * PT, 3);
        let short_b = sized_line(9 * PT, 3);
        let long = sized_line(10 * PT, 10);
        assert_eq!(
            dominant_line_size(&[&short_a, &short_b, &long]),
            Some(10 * PT)
        );
    }

    #[test]
    fn 行のフォントサイズの字形の数が同じなら小さいほうにする() {
        let small = sized_line(8 * PT, 5);
        let large = sized_line(10 * PT, 5);
        assert_eq!(dominant_line_size(&[&large, &small]), Some(8 * PT));
    }

    #[test]
    fn 行がなければ行のフォントサイズはない() {
        assert_eq!(dominant_line_size(&[]), None);
    }

    proptest! {
        // 設計書 14 章「読み順と段落」：行の断片と除いた字形を合わせると、ページの字形をちょうど 1 回ずつ含む。
        #[test]
        fn 断片と除いた字形を合わせるとページの字形をちょうど_1_回ずつ含む(input in arbitrary_input()) {
            for (p, info) in input.pages.iter().enumerate() {
                let (lines, outside) = build_page_lines(&input, p);
                let mut all: Vec<usize> = lines.iter().flat_map(|l| l.glyphs.iter().copied()).chain(outside).collect();
                all.sort_unstable();
                let expected: Vec<usize> = info.glyphs.range().collect();
                prop_assert_eq!(all, expected);
            }
        }
    }
}
