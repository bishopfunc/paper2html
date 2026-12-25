//! 数式の字形の見分け方と、別行数式とインライン数式の切り出し
//! （設計書 7 章「数式の字形の見分け方」「別行数式とインライン数式」、ADR-0004）。
//!
//! 証明の対象ではないので、普通の safe Rust で書く（設計書 4 章「コアの書き方」、15 章 U14）。

use crate::math::symbols::{self, FontKind, Sym};
use crate::thresholds;
use crate::types::{Coord, DisplayMath, Input, Line, LineGroup, MathSpan, Rect};

/// 判定に使う字形の値。
#[derive(Clone, Copy, Debug)]
pub(crate) struct G<'a> {
    /// 字形の番号（`Input::glyphs` の中の位置）。
    pub id: usize,
    /// 左端。
    pub x: Coord,
    /// 右端。
    pub right: Coord,
    /// ベースライン。
    pub y: Coord,
    /// 上端。
    pub top: Coord,
    /// 下端。
    pub bottom: Coord,
    /// フォントサイズ。
    pub size: Coord,
    /// フォントの種類。
    pub kind: FontKind,
    /// 文字列（生の UTF-8）。
    pub text: &'a [u8],
    /// 文字列がちょうど 1 文字なら、その文字。
    pub ch: Option<char>,
}

impl G<'_> {
    /// 横の中央。
    pub fn center_x(&self) -> Coord {
        // 細工した PDF の極端な座標で桁あふれしないよう、i64 で計算する。
        mid(self.x, self.right)
    }

    /// 外接矩形。
    pub fn rect(&self) -> Rect {
        Rect {
            x: self.x,
            y: self.top,
            w: self.right.saturating_sub(self.x),
            h: self.bottom.saturating_sub(self.top),
        }
    }

    fn is_letter(&self) -> bool {
        self.ch.is_some_and(|c| c.is_alphabetic())
    }

    pub(crate) fn is_space(&self) -> bool {
        self.ch.is_some_and(is_space_char)
    }
}

/// 空白の文字か。C0 の制御文字（タブと改行）は、文字の対応のないフォント（CMEX10 の大きい `}` は 0x09）の
/// 文字コードをそのまま文字にしたものなので、空白にしない（設計書 5 章「空白」）。
pub(crate) fn is_space_char(c: char) -> bool {
    c.is_whitespace() && !c.is_control()
}

/// `a` と `b` の中央。i64 で計算するので桁あふれしない（結果は `a` と `b` の間なので Coord に収まる）。
pub(crate) fn mid(a: Coord, b: Coord) -> Coord {
    let m = (i64::from(a) + i64::from(b)) / 2;
    Coord::try_from(m).unwrap_or(a)
}

/// 字形の値を引く。範囲外なら `None`。
pub(crate) fn glyph(input: &Input, id: usize) -> Option<G<'_>> {
    let g = input.glyphs.get(id)?;
    let text = input.glyph_text(id);
    Some(G {
        id,
        x: g.x,
        right: g.x.saturating_add(g.w),
        y: g.y,
        top: g.y.saturating_sub(g.h),
        bottom: g.y.saturating_add(g.depth),
        size: g.size,
        kind: symbols::font_kind(input.glyph_font(id)),
        text,
        ch: symbols::single_char(text),
    })
}

/// 行の字形を x の順に引く（空白だけの字形は除く）。
pub(crate) fn line_glyphs<'a>(input: &'a Input, line: &Line) -> Vec<G<'a>> {
    let mut v: Vec<G<'a>> = line
        .glyphs
        .iter()
        .filter_map(|&id| glyph(input, id))
        .filter(|g| !g.is_space())
        .collect();
    v.sort_by_key(|g| (g.x, g.id));
    v
}

/// 大きな記号のフォント（CMEX）の字形か、大きな演算子（`∑` など）の字形か。
/// mathptm で組んだ論文では、別行数式の ∑ が StandardSymL の字形を本文の 1.44 倍に拡大したもので、
/// フォントは大きな記号にならない（設計書 7 章「TeX の組み立て」の 1、2026-12-05）。
pub(crate) fn is_large_symbol(g: &G<'_>) -> bool {
    g.kind == FontKind::LargeSymbol || matches!(symbols::lookup(g.kind, g.text), Sym::LargeOp(_))
}

/// 字形の列の基準のベースライン：大きな記号と大きな演算子を除き、最も大きいフォントサイズの 0.85 倍以上の字形の、
/// ベースラインの最頻値（設計書 7 章「TeX の組み立て」の 1）。字形がなければ `None`。
pub(crate) fn reference_baseline(glyphs: &[G<'_>]) -> Option<(Coord, Coord)> {
    let candidates: Vec<&G<'_>> = glyphs.iter().filter(|g| !is_large_symbol(g)).collect();
    let pool: Vec<&G<'_>> = if candidates.is_empty() {
        glyphs.iter().collect()
    } else {
        candidates
    };
    let max = pool.iter().map(|g| g.size).max()?;
    // (ベースライン, 字形の数, そのベースラインの最も左の字形の x)
    let mut counts: Vec<(Coord, usize, Coord)> = Vec::new();
    for g in pool.iter().filter(|g| !smaller(g.size, max)) {
        match counts.iter_mut().find(|(y, _, _)| *y == g.y) {
            Some((_, c, x)) => {
                *c += 1;
                *x = (*x).min(g.x);
            }
            None => counts.push((g.y, 1, g.x)),
        }
    }
    // 同じ数なら、最も左の字形のあるベースラインにする（TeX では基準の字が添字より先に来る）。
    // 上のベースラインにすると、指数の中の分数の `\tau_s^2` のように基準と添字が同じ大きさで 1 字ずつのとき、
    // 上付きを基準に選び、基準の字を下付きにしてしまう（Codex のレビュー、PR #27、2026-12-05）。
    // それでも同じなら、上の（y の小さい）ベースラインにする。
    counts.sort_by_key(|&(y, c, x)| (core::cmp::Reverse(c), x, y));
    counts.first().map(|&(y, _, _)| (y, max))
}

/// フォントサイズ `size` が、`base` の 0.85 倍より小さいか（設計書 7 章「数式の字形の見分け方」の上付きと下付き）。
pub(crate) fn smaller(size: Coord, base: Coord) -> bool {
    !thresholds::SCRIPT_SIZE.ge(i64::from(size), i64::from(base))
}

/// `b` が `a` の右にあるときの隙間（重なれば負）。
fn gap(a: &G<'_>, b: &G<'_>) -> i64 {
    i64::from(b.x) - i64::from(a.right)
}

fn is_digit(g: &G<'_>) -> bool {
    g.ch.is_some_and(|c| c.is_ascii_digit())
}

fn is_open(g: &G<'_>) -> bool {
    matches!(g.ch, Some('(' | '['))
}

fn is_close(g: &G<'_>) -> bool {
    matches!(g.ch, Some(')' | ']'))
}

fn is_rel_op(g: &G<'_>) -> bool {
    g.kind != FontKind::LargeSymbol && g.ch.is_some_and(symbols::is_relation_or_operator)
}

/// 上付きか下付きの位置にある小さい字形か（設計書 7 章「数式の字形の見分け方」の上付きと下付き）。
pub(crate) fn script_position(g: &G<'_>, baseline: Coord, body: Coord) -> Option<bool> {
    if !smaller(g.size, body) {
        return None;
    }
    let raise = i64::from(baseline) - i64::from(g.y);
    if thresholds::SUPERSCRIPT_RAISE.ge(raise, i64::from(body)) {
        Some(true)
    } else if thresholds::SUBSCRIPT_DROP.ge(-raise, i64::from(body)) {
        Some(false)
    } else {
        None
    }
}

/// 脚注と所属の記号に使う文字か。
fn is_footnote_mark(g: &G<'_>) -> bool {
    matches!(g.ch, Some('0'..='9' | '*' | '∗' | '†' | '‡' | ','))
}

/// 本文の語の右肩の脚注の番号と、著者名の右肩の所属の番号と、脚注の先頭の記号を見つける
/// （設計書 7 章「数式の字形の見分け方」の上付きの但し書き）。
fn footnote_marks(glyphs: &[G<'_>], baseline: Coord, body: Coord) -> Vec<bool> {
    let n = glyphs.len();
    let mut marks = vec![false; n];
    let mut i = 0;
    while i < n {
        let raised = |k: usize| {
            glyphs.get(k).is_some_and(|g| {
                script_position(g, baseline, body) == Some(true) && is_footnote_mark(g)
            })
        };
        if !raised(i) {
            i += 1;
            continue;
        }
        let start = i;
        let mut end = i + 1;
        while end < n && raised(end) {
            end += 1;
        }
        let Some(first) = glyphs.get(start) else {
            break;
        };
        // 直前の字形が、2 文字以上の英字の語の最後の字形（語のあとの句読点を 1 つまで許す）であること。
        let mut word_before = false;
        if start >= 1 {
            let mut k = start - 1;
            let mut prev = glyphs.get(k);
            // 句読点は、語のすぐ後ろ（隙間がフォントサイズの 0.15 倍以下）にあるものだけを挟む。
            if let Some(punct) = prev
                && matches!(punct.ch, Some('.' | ',' | ';' | ':'))
                && k >= 1
                && glyphs
                    .get(k - 1)
                    .is_some_and(|w| gap(w, punct) <= thresholds::SPACE_GAP.of(w.size))
            {
                k -= 1;
                prev = glyphs.get(k);
            }
            let adjacent = glyphs.get(start - 1);
            if let (Some(p), Some(before), Some(adj)) =
                (prev, k.checked_sub(1).and_then(|j| glyphs.get(j)), adjacent)
            {
                // 語のすぐ後ろ（句読点をはさまない）の数字だけの記号なら、空白ほどの空きも許す（`gradients ⁴.`）。
                // 後ろが行末か句読点か空きのときだけにし、`exp ∗(…)` のような数式の続きを記号にしない。
                let digits = glyphs
                    .get(start..end)
                    .is_some_and(|r| r.iter().all(is_digit));
                let after_ok = match glyphs.get(end) {
                    None => true,
                    Some(next) => {
                        matches!(next.ch, Some('.' | ',' | ';' | ':' | ')'))
                            || glyphs.get(end - 1).is_some_and(|last| {
                                gap(last, next) > thresholds::SPACE_GAP.of(next.size)
                            })
                    }
                };
                let spaced = k == start - 1
                    && digits
                    && after_ok
                    && thresholds::FOOTNOTE_MARK_SPACE.le(gap(adj, first), i64::from(body));
                let near =
                    gap(adj, first) <= thresholds::SPACE_GAP.of(first.size.max(adj.size)) || spaced;
                let pair = gap(before, p) <= thresholds::SPACE_GAP.of(p.size);
                // 句読点をはさんだ閉じ括弧の後ろ（`[Macrini et al. 2011].²`）。句読点の後ろの上付きは数式としては読めない。
                let closing = k + 2 == start && matches!(p.ch, Some(')' | ']'));
                word_before = near
                    && ((p.is_letter() && before.is_letter() && pair && !p.kind.is_math())
                        || closing);
            }
        }
        // 行の先頭にあり、すぐ後ろに英字が続くもの（脚注の本文の先頭の記号）。
        let line_start = start == 0
            && glyphs.get(end).is_some_and(|next| {
                next.is_letter()
                    && glyphs
                        .get(end - 1)
                        .is_some_and(|last| gap(last, next) <= thresholds::SPACE_GAP.of(next.size))
            });
        if word_before || line_start {
            for m in marks.iter_mut().take(end).skip(start) {
                *m = true;
            }
        }
        i = end;
    }
    marks
}

/// 行の中で対になる閉じ括弧の位置。
/// 対の括弧を探す範囲の上限（字形の数）。細工した長い行で、括弧ごとに行の終わりまで探さないため。
const PAREN_SEARCH: usize = 64;

fn matching_close(glyphs: &[G<'_>], open: usize) -> Option<usize> {
    let mut depth = 0usize;
    for (k, g) in glyphs.iter().enumerate().skip(open).take(PAREN_SEARCH) {
        if is_open(g) {
            depth += 1;
        } else if is_close(g) {
            depth = depth.saturating_sub(1);
            if depth == 0 {
                return Some(k);
            }
        }
    }
    None
}

/// 行の字形ごとの、数式の字形の判定（範囲を広げた後）。
pub(crate) struct LineMath {
    /// 範囲を広げた後の、数式の字形か。
    pub math: Vec<bool>,
}

/// 本文が CMR でない立体のフォント（Times など）で組まれ、CMR の字形が数式の中だけに現れるか。
/// 渡した字形のうち、CMR でない本文の立体の英字が CMR の字形より多ければ真にする（設計書 7 章「数式の字形の見分け方」）。
pub(crate) fn cmr_is_math<'a, 'b: 'a>(glyphs: impl Iterator<Item = &'a G<'b>>) -> bool {
    let mut cmr = 0usize;
    let mut other = 0usize;
    for g in glyphs {
        match g.kind {
            FontKind::BodyUpright { cmr: true } => cmr += 1,
            FontKind::BodyUpright { cmr: false } if g.is_letter() => other += 1,
            _ => {}
        }
    }
    other > cmr
}

/// 1 本の行の字形から数式の字形を決め、範囲を広げる（設計書 7 章「数式の字形の見分け方」）。
/// `cmr_math` が真なら（[`cmr_is_math`]）、CMR の字形も数式の字形にする。
pub(crate) fn line_math(glyphs: &[G<'_>], body: Coord, cmr_math: bool) -> LineMath {
    let n = glyphs.len();
    let baseline = reference_baseline(glyphs).map_or(0, |(y, _)| y);
    let footnote = footnote_marks(glyphs, baseline, body);
    let mut script = vec![false; n];
    let mut math = vec![false; n];
    for (k, g) in glyphs.iter().enumerate() {
        if footnote.get(k).copied().unwrap_or(false) {
            continue;
        }
        let is_script = script_position(g, baseline, body).is_some();
        script[k] = is_script;
        // 本文が Times などで組まれた論文では、CMR の英字（`\mathrm{MultiHead}`）と数字は数式の中だけに現れる。
        // 数式の字形にしないと、`\mathrm` の語の多い別行数式が本文の行とみなされた（Attention の 3.2.2 節の式、2026-12-07）。
        let cmr_glyph = cmr_math && g.kind == (FontKind::BodyUpright { cmr: true });
        math[k] = g.kind.is_math()
            || cmr_glyph
            || g.ch.is_some_and(symbols::is_math_unicode)
            || is_script;
    }
    let near = thresholds::MATH_NEIGHBOR_GAP.of(body);
    // 演算子の名前に合う立体の英字の続き（`\log x` の log）に属する位置。
    // 細工した長い行でも 1 回で引けるように、位置ごとの表にする。
    let run_at = operator_run_table(glyphs);
    let in_op = |j: usize| run_at.get(j).copied().flatten().is_some();
    // 本文の斜体の 1 文字の英字（2 回当てて、隣の判定で増えた数式の字形も見る）。
    for _ in 0..2 {
        for k in 0..n {
            let Some(g) = glyphs.get(k) else { continue };
            if math[k]
                || footnote.get(k).copied().unwrap_or(false)
                || g.kind != FontKind::BodyItalic
                || !g.ch.is_some_and(|c| c.is_ascii_alphabetic())
            {
                continue;
            }
            let prev = k.checked_sub(1).and_then(|j| glyphs.get(j));
            let next = glyphs.get(k + 1);
            let word_gap = thresholds::SPACE_GAP.of(g.size);
            // 添字（`x_{ij}` の i）と演算子の名前（`\log x` の log）は、語の続きに数えない。
            let joined_prev = prev.is_some_and(|p| {
                p.is_letter() && gap(p, g) <= word_gap && !script[k - 1] && !in_op(k - 1)
            });
            let joined_next = next.is_some_and(|q| {
                q.is_letter() && gap(g, q) <= word_gap && !script[k + 1] && !in_op(k + 1)
            });
            if joined_prev || joined_next {
                continue;
            }
            let neighbor = |j: usize| {
                math.get(j).copied().unwrap_or(false)
                    || script.get(j).copied().unwrap_or(false)
                    || in_op(j)
            };
            let mut hit = false;
            if let Some(p) = prev
                && gap(p, g) <= near
                && (neighbor(k - 1) || is_rel_op(p))
            {
                hit = true;
            }
            if let Some(q) = next {
                if gap(g, q) <= near && (neighbor(k + 1) || is_rel_op(q)) {
                    hit = true;
                }
                // `f(x)`：直後の `(` から対になる `)` までが、本文の斜体の 1 文字の英字、数字、`,`、数式の字形だけのとき。
                if !hit
                    && gap(g, q) <= near
                    && q.ch == Some('(')
                    && let Some(close) = matching_close(glyphs, k + 1)
                {
                    // 括弧の中の斜体の英字も 1 文字に限る（`f(word)` の斜体の語を数式にしないため）。
                    let single_letter = |j: usize| {
                        let Some(c) = glyphs.get(j) else { return false };
                        let word_gap = thresholds::SPACE_GAP.of(c.size);
                        let apart = |o: Option<&G<'_>>, left: bool| {
                            o.is_none_or(|o| {
                                !o.is_letter()
                                    || if left {
                                        gap(o, c) > word_gap
                                    } else {
                                        gap(c, o) > word_gap
                                    }
                            })
                        };
                        apart(j.checked_sub(1).and_then(|i| glyphs.get(i)), true)
                            && apart(glyphs.get(j + 1), false)
                    };
                    let inside_ok = (k + 2..close).all(|j| {
                        glyphs.get(j).is_some_and(|c| {
                            c.kind == FontKind::BodyItalic
                                && c.ch.is_some_and(|ch| ch.is_ascii_alphabetic())
                                && single_letter(j)
                                || is_digit(c)
                                || c.ch == Some(',')
                                || math.get(j).copied().unwrap_or(false)
                        })
                    });
                    // 中身のない `f()` は数式にしない。
                    if inside_ok && close > k + 2 {
                        // 括弧の中身と括弧も同じ数式に入れる（`f(x)` を 1 つのインライン数式にするため）。
                        for m in math.iter_mut().take(close + 1).skip(k + 1) {
                            *m = true;
                        }
                        hit = true;
                    }
                }
            }
            if hit {
                math[k] = true;
            }
        }
    }
    // 数式の字形の直前に隙間なく付いた、立体の英字 1 文字（`\mathrm{d}t` の d）も数式の字形にする。
    for k in 0..n {
        let Some(g) = glyphs.get(k) else { continue };
        if math[k]
            || !matches!(g.kind, FontKind::BodyUpright { .. })
            || !g.ch.is_some_and(|c| c.is_ascii_alphabetic())
        {
            continue;
        }
        let word_gap = thresholds::SPACE_GAP.of(g.size);
        let starts_word = k
            .checked_sub(1)
            .and_then(|j| glyphs.get(j))
            .is_none_or(|p| !p.is_letter() || gap(p, g) > word_gap);
        let glued = glyphs.get(k + 1).is_some_and(|q| {
            math.get(k + 1).copied().unwrap_or(false)
                && gap(g, q) <= word_gap
                && !script.get(k + 1).copied().unwrap_or(false)
        });
        if starts_word && glued {
            math[k] = true;
        }
    }
    // 本文のフォント（太字、立体、斜体）の英字 1 文字で、右に隙間なく数式のフォントの添字が続くもの（`\mathbf{K}_k^v` の K）も
    // 数式の字形にする。太字の CMBX は数式のフォントにしないので、この規則がないと、基準の字が本文に残り、添字だけが
    // 基準のない数式（`{}_{k}^{v}`）になった（ReMemSplat、arXiv 2612.17335v1 の 3.1 節、2026-12-12）。
    // 添字を数式のフォントに限るのは、本文のフォントで組んだ化学式（CO₂）などを数式にしないためである。
    for k in 0..n {
        let Some(g) = glyphs.get(k) else { continue };
        if math[k]
            || footnote.get(k).copied().unwrap_or(false)
            || g.kind.is_math()
            || script[k]
            || !g.ch.is_some_and(|c| c.is_ascii_alphabetic())
        {
            continue;
        }
        let word_gap = thresholds::SPACE_GAP.of(g.size);
        let starts_word = k
            .checked_sub(1)
            .and_then(|j| glyphs.get(j))
            .is_none_or(|p| !p.is_letter() || gap(p, g) > word_gap || script[k - 1]);
        // 基準の字の上のアクセント（`\hat{\mathbf{O}}_k^v` の ˆ）は、x の範囲が基準の字に重なるので飛ばす。
        let accents = (k + 1..n)
            .take_while(|&j| {
                glyphs.get(j).is_some_and(|a| {
                    a.x < g.right && matches!(symbols::lookup(a.kind, a.text), Sym::Accent(_))
                })
            })
            .count();
        let k = k + accents;
        // 上付きと下付きが同じ x から始まり（`\mathbf{Z}_k^{\text{mem}}`）、本文のフォントの上付きが先に並ぶことがあるので、
        // 基準の字のすぐ右から始まる添字のどれかが数式のフォントならよい。
        let limit = i64::from(g.right) + word_gap;
        let scripted = glyphs
            .get(k + 1)
            .is_some_and(|q| script.get(k + 1).copied().unwrap_or(false) && gap(g, q) <= word_gap)
            && (k + 1..n)
                .take_while(|&j| {
                    script.get(j).copied().unwrap_or(false)
                        && glyphs.get(j).is_some_and(|q| i64::from(q.x) <= limit)
                })
                .any(|j| glyphs.get(j).is_some_and(|q| q.kind.is_math()));
        if starts_word && scripted {
            for m in math.iter_mut().take(k + 1).skip(k - accents) {
                *m = true;
            }
        }
    }
    expand(glyphs, &mut math, &footnote, &run_at, body);
    LineMath { math }
}

/// 位置ごとの、その位置を含む演算子の名前の続きの範囲（[`operator_runs`]）。
fn operator_run_table(glyphs: &[G<'_>]) -> Vec<Option<(usize, usize)>> {
    let mut run_at: Vec<Option<(usize, usize)>> = vec![None; glyphs.len()];
    for (rs, re) in operator_runs(glyphs) {
        for slot in run_at.iter_mut().take(re).skip(rs) {
            *slot = Some((rs, re));
        }
    }
    run_at
}

/// 立体の英字の続きのうち、演算子の名前に合うものの範囲（始まり、終わり（含まない））。
fn operator_runs(glyphs: &[G<'_>]) -> Vec<(usize, usize)> {
    let mut runs = Vec::new();
    let mut i = 0;
    let n = glyphs.len();
    while i < n {
        let upright = |g: &G<'_>| {
            matches!(g.kind, FontKind::BodyUpright { .. })
                && g.ch.is_some_and(|c| c.is_ascii_alphabetic())
        };
        if !glyphs.get(i).is_some_and(upright) {
            i += 1;
            continue;
        }
        let mut end = i + 1;
        while end < n
            && glyphs.get(end).is_some_and(upright)
            && glyphs
                .get(end - 1)
                .zip(glyphs.get(end))
                .is_some_and(|(a, b)| gap(a, b) <= thresholds::SPACE_GAP.of(b.size))
        {
            end += 1;
        }
        let mut word = Vec::new();
        for g in glyphs.iter().take(end).skip(i) {
            word.extend_from_slice(g.text);
        }
        if symbols::is_operator_name(&word) {
            runs.push((i, end));
        }
        i = end;
    }
    runs
}

/// 数式の字形の続きの左右の端と、はさまれた本文の字形を、同じ数式に入れる
/// （設計書 7 章「数式の字形の見分け方」の範囲の広げ方）。
fn expand(
    glyphs: &[G<'_>],
    math: &mut [bool],
    footnote: &[bool],
    run_at: &[Option<(usize, usize)>],
    body: Coord,
) {
    let n = glyphs.len();
    let near = thresholds::MATH_EXPAND_GAP.of(body);
    let run_of = |k: usize| run_at.get(k).copied().flatten();
    let expandable = |k: usize| {
        glyphs.get(k).is_some_and(|g| {
            !footnote.get(k).copied().unwrap_or(false)
                && (is_digit(g) || is_rel_op(g) || is_open(g) || is_close(g) || run_of(k).is_some())
        })
    };
    let mut added = vec![false; n];
    // 左から右へ 1 回、右から左へ 1 回たどれば、数式の字形から外へ向かう続きはすべて入る。
    // 変わらなくなるまで繰り返す書き方にしないのは、細工した長い行で、字形の数の 2 乗の時間がかかるため。
    let mut k = 0;
    while k + 1 < n {
        let j = k + 1;
        if math[k]
            && !math[j]
            && expandable(j)
            && let (Some(a), Some(b)) = (glyphs.get(k), glyphs.get(j))
            && gap(a, b) <= near
        {
            let (s, e) = run_of(j).unwrap_or((j, j + 1));
            for m in s..e {
                math[m] = true;
                added[m] = true;
            }
            k = e.saturating_sub(1).max(j);
            continue;
        }
        k += 1;
    }
    let mut k = n;
    while k > 1 {
        k -= 1;
        let j = k - 1;
        if math[k]
            && !math[j]
            && expandable(j)
            && let (Some(a), Some(b)) = (glyphs.get(j), glyphs.get(k))
            && gap(a, b) <= near
        {
            let (s, e) = run_of(j).unwrap_or((j, j + 1));
            for m in s..e {
                math[m] = true;
                added[m] = true;
            }
            k = s + 1;
        }
    }
    // 数式の字形に、空白の隙間（フォントサイズの 0.15 倍を超える隙間）なしで左右からはさまれた英字の語も、数式に入れる。
    // `$P(\texttt{completion}|\texttt{context})$` の語が本文の字形とみなされ、数式が `P(`、`|`、`)` に切れたため
    // （LLaMA の 3 章の式、2026-12-07）。左右どちらかに空白があれば、本文の語（`$n$th` の th など）とみなして入れない。
    let mut k = 0;
    while k < n {
        if math.get(k).copied().unwrap_or(true)
            || !glyphs.get(k).is_some_and(G::is_letter)
            || footnote.get(k).copied().unwrap_or(false)
        {
            k += 1;
            continue;
        }
        let mut e = k + 1;
        while e < n
            && !math.get(e).copied().unwrap_or(true)
            && glyphs.get(e).is_some_and(G::is_letter)
            && glyphs
                .get(e - 1)
                .zip(glyphs.get(e))
                .is_some_and(|(a, b)| gap(a, b) <= thresholds::SPACE_GAP.of(b.size))
        {
            e += 1;
        }
        let glued = |a: Option<&G<'_>>, b: Option<&G<'_>>| {
            a.zip(b)
                .is_some_and(|(a, b)| gap(a, b) <= thresholds::SPACE_GAP.of(b.size.min(a.size)))
        };
        let left = k
            .checked_sub(1)
            .filter(|&j| math.get(j).copied().unwrap_or(false))
            .is_some_and(|j| glued(glyphs.get(j), glyphs.get(k)));
        let right =
            math.get(e).copied().unwrap_or(false) && glued(glyphs.get(e - 1), glyphs.get(e));
        if left && right {
            for m in k..e {
                if let Some(slot) = math.get_mut(m) {
                    *slot = true;
                }
            }
        }
        k = e;
    }
    // 広げて入れた括弧のうち、対になる括弧が同じ数式にないものを外す（設計書 7 章「括弧は、対になる括弧も同じ数式に入るときだけ入れる」）。
    // 数式ごとに左から 1 回たどり、開き括弧をスタックに積んで閉じ括弧と対にする。
    // 対にならない閉じ括弧は、開き括弧が 1 つも開いていないところにしか現れず、
    // 対にならない開き括弧は、それより後ろの対の外側にあるので、外しても他の対は崩れない。
    for (start, end) in spans(glyphs, math, body) {
        let mut opens: Vec<usize> = Vec::new();
        let mut unpaired: Vec<usize> = Vec::new();
        for k in start..end {
            let Some(g) = glyphs.get(k) else { continue };
            if is_open(g) {
                opens.push(k);
            } else if is_close(g) && opens.pop().is_none() {
                unpaired.push(k);
            }
        }
        unpaired.extend(opens);
        for k in unpaired {
            if added.get(k).copied().unwrap_or(false)
                && let Some(m) = math.get_mut(k)
            {
                *m = false;
            }
        }
    }
    // 括弧を外して分かれた数式のうち、広げて入れた字形しかないもの（数式の字形から切り離された数字など）も外す。
    for (start, end) in spans(glyphs, math, body) {
        let only_added = (start..end).all(|k| added.get(k).copied().unwrap_or(false));
        if only_added {
            for m in math.iter_mut().take(end).skip(start) {
                *m = false;
            }
        }
    }
}

/// 数式の字形の続き（始まり、終わり（含まない））。隙間が本文のフォントサイズの 0.6 倍を超えたら分ける。
fn spans(glyphs: &[G<'_>], math: &[bool], body: Coord) -> Vec<(usize, usize)> {
    let near = thresholds::MATH_EXPAND_GAP.of(body);
    let mut out = Vec::new();
    let mut k = 0;
    let n = glyphs.len();
    while k < n {
        if !math.get(k).copied().unwrap_or(false) {
            k += 1;
            continue;
        }
        let start = k;
        let mut end = k + 1;
        let mut right = glyphs.get(k).map_or(0, |g| g.right);
        while end < n && math.get(end).copied().unwrap_or(false) {
            let Some(g) = glyphs.get(end) else { break };
            if i64::from(g.x) - i64::from(right) > near {
                break;
            }
            right = right.max(g.right);
            end += 1;
        }
        out.push((start, end));
        k = end;
    }
    out
}

/// ページの Rule のうち、矩形を本文のフォントサイズの 0.2 倍ずつ広げた範囲に入る横長のもの（設計書 7 章「別行数式とインライン数式」）。
fn rules_in(input: &Input, page: usize, rect: &Rect, body: Coord) -> Vec<usize> {
    let pad = clamp(thresholds::MATH_RULE_PAD.of(body));
    let area = Rect {
        x: rect.x.saturating_sub(pad),
        y: rect.y.saturating_sub(pad),
        w: rect.w.saturating_add(pad.saturating_mul(2)),
        h: rect.h.saturating_add(pad.saturating_mul(2)),
    };
    let Some(info) = input.pages.get(page) else {
        return Vec::new();
    };
    info.rules
        .range()
        .filter(|&r| {
            input.rules.get(r).is_some_and(|rule| {
                let rr = rule.rect;
                rr.w > rr.h
                    && rr.x >= area.x
                    && rr.right() <= area.right()
                    && rr.y >= area.y
                    && rr.bottom() <= area.bottom()
            })
        })
        .collect()
}

fn clamp(v: i64) -> Coord {
    Coord::try_from(v.clamp(i64::from(i32::MIN), i64::from(i32::MAX))).unwrap_or(0)
}

/// 字形の列の外接矩形。
fn bbox(glyphs: &[&G<'_>]) -> Option<Rect> {
    let mut r: Option<Rect> = None;
    for g in glyphs {
        let gr = g.rect();
        r = Some(match r {
            Some(b) => b.union(&gr),
            None => gr,
        });
    }
    r
}

/// 段落の行から、右肩の記号（脚注か所属の記号）の字形の続きを見つける（設計書 7 章「右肩の記号とリンク」）。
pub(crate) fn find_marks(input: &Input, group: &LineGroup, body: Coord) -> Vec<Vec<usize>> {
    let mut out = Vec::new();
    for line in &group.lines {
        let glyphs = line_glyphs(input, line);
        let baseline = reference_baseline(&glyphs).map_or(0, |(y, _)| y);
        let marks = footnote_marks(&glyphs, baseline, body);
        let mut run: Vec<usize> = Vec::new();
        for (g, &m) in glyphs.iter().zip(&marks) {
            if m {
                run.push(g.id);
            } else if !run.is_empty() {
                out.push(core::mem::take(&mut run));
            }
        }
        if !run.is_empty() {
            out.push(run);
        }
    }
    out
}

/// 段落の行から、インライン数式の字形の続きを見つける（設計書 7 章「数式の字形の見分け方」「別行数式とインライン数式」）。
pub(crate) fn find_inline(input: &Input, group: &LineGroup, body: Coord) -> Vec<MathSpan> {
    let mut out = Vec::new();
    let all: Vec<Vec<G<'_>>> = group.lines.iter().map(|l| line_glyphs(input, l)).collect();
    let cmr_math = cmr_is_math(all.iter().flatten());
    for (line, glyphs) in group.lines.iter().zip(all.iter()) {
        let lm = line_math(glyphs, body, cmr_math);
        let baseline = reference_baseline(glyphs).map_or(line.baseline, |(y, _)| y);
        for (s, e) in spans(glyphs, &lm.math, body) {
            let members: Vec<&G<'_>> = glyphs.iter().take(e).skip(s).collect();
            let Some(rect) = bbox(&members) else { continue };
            let rules = rules_in(input, line.page, &rect, body);
            let mut full = rect;
            for &r in &rules {
                if let Some(rule) = input.rules.get(r) {
                    full = full.union(&rule.rect);
                }
            }
            out.push(MathSpan {
                page: line.page,
                glyphs: members.iter().map(|g| g.id).collect(),
                rules,
                rect: full,
                baseline_from_bottom: full.bottom().saturating_sub(baseline).max(0),
                number: None,
            });
        }
    }
    out
}

/// 行の右端の式の番号の候補（`(3)`、`(3a)`、`(A.1)`）。前の字形から `min_gap` を超えて離れたもの。
/// 戻り値は `(` の位置と、括弧の中の文字列。
fn equation_number(glyphs: &[G<'_>], min_gap: i64) -> Option<(usize, Vec<u8>)> {
    let n = glyphs.len();
    let last = glyphs.last()?;
    if last.ch != Some(')') || n < 4 {
        return None;
    }
    let mut k = n - 1;
    let mut found = None;
    while k > 0 && n - k <= 10 {
        k -= 1;
        let g = glyphs.get(k)?;
        if g.ch == Some('(') {
            found = Some(k);
            break;
        }
        if !g.ch.is_some_and(|c| c.is_ascii_alphanumeric() || c == '.') {
            return None;
        }
    }
    let open = found?;
    if open == 0 || open + 2 > n - 1 {
        return None;
    }
    let before = glyphs.get(open - 1)?;
    let paren = glyphs.get(open)?;
    if gap(before, paren) <= min_gap {
        return None;
    }
    let mut number = Vec::new();
    for g in glyphs.iter().take(n - 1).skip(open + 1) {
        number.extend_from_slice(g.text);
    }
    if !number.first().is_some_and(u8::is_ascii_alphanumeric) {
        return None;
    }
    Some((open, number))
}

/// 式の番号だけの行の外接矩形 `number` が、別行数式の候補 `rect` の式の番号の位置にあるか。
///
/// 次のどちらかに当たれば真にする。
///
/// - 行の縦の中央が候補の縦の範囲の中にあり、行の左端が候補の右端から `gap`（本文のフォントサイズの 1.0 倍）を超えて離れている。
/// - 行の左端と候補の右端の間が `gap` 以下（候補の右に番号を置く空きがない）で、行の縦の中央が候補の下端から
///   本文のフォントサイズの 1.0 倍以内の下にあり、行の左端が候補の横の中央より右にあり、行の右端が段の右端から
///   本文のフォントサイズ以内にある。
///
/// `aligned` の式の番号は行と行の間の高さに置かれる（`large.tex`、2026-12-04）。
/// 段の幅いっぱいで右に番号を置く空きのない式では、TeX は式の番号を次の行の右端に置く
/// （ReMemSplat、arXiv 2612.17335v1 の式 (11)、2026-12-12）。空きがあるのに下にある番号の行は、番号にしない。
fn number_beside(number: &Rect, rect: &Rect, col_right: Coord, gap: i64, body: Coord) -> bool {
    let (_, cy) = crate::lines::center(number);
    let beside = i64::from(number.x) - i64::from(rect.right()) > gap;
    let within = cy >= rect.y && cy <= rect.bottom();
    let below = !beside
        && cy > rect.bottom()
        && i64::from(cy) - i64::from(rect.bottom()) <= i64::from(body)
        && i64::from(number.x) > i64::from(crate::lines::center(rect).0)
        && (i64::from(col_right) - i64::from(number.right())).abs() <= i64::from(body);
    beside && within || below
}

/// 行が式の番号だけ（`(3)`、`(3a)`、`(A.1)`）なら、括弧の中の文字列を返す。
fn standalone_number(info: &LineInfo<'_>) -> Option<Vec<u8>> {
    let g = &info.glyphs;
    if g.len() < 3 || g.len() > 12 {
        return None;
    }
    if g.first()?.ch != Some('(') || g.last()?.ch != Some(')') {
        return None;
    }
    let inner = g.get(1..g.len() - 1)?;
    if !inner.first()?.ch.is_some_and(|c| c.is_ascii_alphanumeric())
        || !inner
            .iter()
            .all(|x| x.ch.is_some_and(|c| c.is_ascii_alphanumeric() || c == '.'))
    {
        return None;
    }
    Some(inner.iter().flat_map(|x| x.text.iter().copied()).collect())
}

/// 1 本の行の判定の結果。
struct LineInfo<'a> {
    glyphs: Vec<G<'a>>,
    math: Vec<bool>,
    /// 式の番号の候補の、`(` の位置と文字列。
    number: Option<(usize, Vec<u8>)>,
    bbox: Option<Rect>,
}

impl LineInfo<'_> {
    /// 式の番号の候補を除いた字形の数。
    fn body_len(&self) -> usize {
        self.number.as_ref().map_or(self.glyphs.len(), |(p, _)| *p)
    }

    fn math_count(&self) -> usize {
        self.math
            .iter()
            .take(self.body_len())
            .filter(|&&m| m)
            .count()
    }

    fn math_dominant(&self) -> bool {
        let total = self.body_len();
        total > 0 && self.math_count() * 2 >= total
    }

    /// 数式の字形でない、フォントサイズが本文の 0.85 倍以上の英字を含むか（本文の行）。
    fn body_text(&self, body: Coord) -> bool {
        self.glyphs
            .iter()
            .zip(&self.math)
            .take(self.body_len())
            .any(|(g, &m)| {
                !m && g.is_letter()
                    && thresholds::SCRIPT_SIZE.ge(i64::from(g.size), i64::from(body))
            })
    }

    /// 段の左端から、本文の語（数式の字形でない、フォントサイズが本文の 0.85 倍以上の英字 2 文字以上の続き）で始まるか
    /// （別行数式の直後の段落の行 `where S_q = \{…\}.`）。
    /// 左端を問うのは、別行数式の中で字下げした `\text{where } …` の行（Attention の 3.2.2 節の式）を除くためである。
    fn starts_paragraph_line(&self, col_left: Coord, body: Coord) -> bool {
        let at_left = self
            .bbox
            .is_some_and(|b| (i64::from(b.x) - i64::from(col_left)).abs() <= i64::from(body));
        at_left && self.starts_with_word(body)
    }

    /// 本文の語で始まるか。
    fn starts_with_word(&self, body: Coord) -> bool {
        let word = |k: usize| {
            self.glyphs.get(k).is_some_and(|g| {
                !self.math.get(k).copied().unwrap_or(true)
                    && g.is_letter()
                    && thresholds::SCRIPT_SIZE.ge(i64::from(g.size), i64::from(body))
            })
        };
        word(0)
            && word(1)
            && match (self.glyphs.first(), self.glyphs.get(1)) {
                (Some(a), Some(b)) => gap(a, b) <= thresholds::SPACE_GAP.of(b.size),
                _ => false,
            }
    }

    /// 数式の字形が半分以上か、英字を含まない行の断片（別行数式の ∫ の右下の `0` など）。
    fn mathish(&self) -> bool {
        self.math_dominant()
            || (self.body_len() > 0
                && self
                    .glyphs
                    .iter()
                    .take(self.body_len())
                    .all(|g| !g.is_letter()))
    }
}

/// cases の波括弧の部品の上の端（⎧）か。
pub(crate) fn is_brace_top(g: &G<'_>) -> bool {
    g.kind == FontKind::LargeSymbol && g.text == "⎧".as_bytes()
}

/// `g` が、上の端が `top` の波括弧の部品（⎧、⎪、⎨、⎩）と同じ列にあるか。
pub(crate) fn in_brace_stack(g: &G<'_>, top: &G<'_>, body: Coord) -> bool {
    g.kind == FontKind::LargeSymbol
        && ["⎧", "⎪", "⎨", "⎩"].iter().any(|t| t.as_bytes() == g.text)
        && (i64::from(g.x) - i64::from(top.x)).abs() <= thresholds::DELIM_STACK_DX.of(body)
}

/// 上の端が `top` の、部品を積んだ波括弧の縦の範囲（上端、下端）。すぐ下の ⎩ までとし、⎩ がなければ `None`。
/// ⎩ の前に別の ⎧ があるときは、別の波括弧の ⎩ なので `None` にする。
pub(crate) fn brace_stack<'g, 'a: 'g>(
    glyphs: impl Iterator<Item = &'g G<'a>>,
    top: &G<'_>,
    body: Coord,
) -> Option<(Coord, Coord)> {
    let first = glyphs
        .filter(|g| g.y > top.y && in_brace_stack(g, top, body))
        .filter(|g| is_brace_top(g) || g.text == "⎩".as_bytes())
        .min_by_key(|g| g.y)?;
    (!is_brace_top(first)).then_some((top.top.min(top.y), first.bottom.max(first.y)))
}

fn find(parent: &mut [usize], mut a: usize) -> usize {
    while let Some(&p) = parent.get(a) {
        if p == a {
            break;
        }
        let gp = parent.get(p).copied().unwrap_or(p);
        if let Some(slot) = parent.get_mut(a) {
            *slot = gp;
        }
        a = p;
    }
    a
}

fn union(parent: &mut [usize], a: usize, b: usize) {
    let ra = find(parent, a);
    let rb = find(parent, b);
    if ra != rb {
        let (lo, hi) = if ra < rb { (ra, rb) } else { (rb, ra) };
        if let Some(slot) = parent.get_mut(hi) {
            *slot = lo;
        }
    }
}

fn vertical_gap(a: &Rect, b: &Rect) -> i64 {
    if a.bottom() <= b.y {
        i64::from(b.y) - i64::from(a.bottom())
    } else if b.bottom() <= a.y {
        i64::from(a.y) - i64::from(b.bottom())
    } else {
        0
    }
}

/// 行の字形のどれかの横の中央が `[x0, x1]` に入るか。
fn any_center_within(info: &LineInfo<'_>, x0: Coord, x1: Coord) -> bool {
    info.glyphs
        .iter()
        .take(info.body_len())
        .any(|g| g.center_x() >= x0 && g.center_x() <= x1)
}

/// 行の字形の横の中央がすべて `[x0, x1]` に入るか。
fn centers_within(info: &LineInfo<'_>, x0: Coord, x1: Coord) -> bool {
    !info.glyphs.is_empty()
        && info
            .glyphs
            .iter()
            .take(info.body_len())
            .all(|g| g.center_x() >= x0 && g.center_x() <= x1)
}

/// 行の字形がどれも本文のフォントサイズの 0.85 倍より小さく、横の隙間が本文のフォントサイズの 0.5 倍を超えるところで固まりに分け、どの固まりも、
/// 外接矩形の横の中央が大きな演算子か演算子の名前の横の範囲（`ops`、左右に `pad` の余裕）に入るか。
/// 2 つの ∑ の真下の添字は 1 本の行の断片になり、添字は演算子より幅が広いことがあるので、
/// 字形ごとではなく固まりごとに中央で比べる（Kim18a の式 (1) と `math-limits.tex`、2026-12-05）。
fn clusters_under(info: &LineInfo<'_>, ops: &[(Coord, Coord)], pad: Coord, body: Coord) -> bool {
    let gap_max = thresholds::MATH_NEIGHBOR_GAP.of(body);
    let glyphs: Vec<&G<'_>> = info.glyphs.iter().take(info.body_len()).collect();
    // 添字は本文より小さいフォントで組まれる。本文の大きさの字形を含む行（別行数式の上下の本文の行）は、
    // 行の中央がたまたま演算子の下にあってもまとめない（`large.tex` の ∫ の上の本文の行で起きた、2026-12-05）。
    if glyphs.is_empty() || glyphs.iter().any(|g| !smaller(g.size, body)) {
        return false;
    }
    let inside = |l: Coord, r: Coord| {
        let c = mid(l, r);
        ops.iter()
            .any(|&(x0, x1)| c >= x0.saturating_sub(pad) && c <= x1.saturating_add(pad))
    };
    let mut ok = true;
    let mut start: Option<(Coord, Coord)> = None;
    for g in &glyphs {
        start = match start {
            Some((l, r)) if i64::from(g.x) - i64::from(r) <= gap_max => Some((l, r.max(g.right))),
            Some((l, r)) => {
                ok &= inside(l, r);
                Some((g.x, g.right))
            }
            None => Some((g.x, g.right)),
        };
    }
    if let Some((l, r)) = start {
        ok &= inside(l, r);
    }
    ok
}

/// 縦の範囲（上端、下端）。
type Extent = (Coord, Coord);

/// 横に置いた波括弧（`\underbrace` と `\overbrace`）の部品の並び：cmex10 の 0x7A〜0x7D の字形。
/// plain TeX の `\upbracefill` は `|`（0x7C）、`{`（0x7B）、`z`（0x7A）、`}`（0x7D）の順に、
/// `\downbracefill` は `z`、`}`、`|`、`{` の順に並べ、部品の間を線で埋める（plain.tex）。
/// pdf.js は文字コードをそのまま文字にして返し、間の線は Rule ではなく塗りの図形（`paths`）になる（DPO の PDF で実測、2026-12-07）。
const UNDERBRACE_PIECES: [char; 4] = ['|', '{', 'z', '}'];
const OVERBRACE_PIECES: [char; 4] = ['z', '}', '|', '{'];

/// 横に置いた波括弧の範囲。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct BraceSpan {
    /// 左端。
    pub x0: Coord,
    /// 右端。
    pub x1: Coord,
    /// 部品のベースライン。
    pub y: Coord,
    /// `\underbrace` なら真、`\overbrace` なら偽。
    pub under: bool,
    /// 部品の字形の、渡した列の中の位置（左から）。
    pub pieces: [usize; 4],
}

/// 字形の列から、横に置いた波括弧の部品の並びを探す（設計書 7 章「TeX の組み立て」の 3 の前）。
/// 部品は CMEX の字形で、ベースラインが本文のフォントサイズの 0.1 倍以内でそろい、x の順に [`UNDERBRACE_PIECES`] か
/// [`OVERBRACE_PIECES`] の順に並ぶもの。
pub(crate) fn brace_spans(glyphs: &[G<'_>], body: Coord) -> Vec<BraceSpan> {
    let tol = thresholds::DELIM_STACK_DX.of(body);
    let mut pieces: Vec<usize> = (0..glyphs.len())
        .filter(|&k| {
            glyphs.get(k).is_some_and(|g| {
                g.kind == FontKind::LargeSymbol
                    && g.ch.is_some_and(|c| UNDERBRACE_PIECES.contains(&c))
            })
        })
        .collect();
    pieces.sort_by_key(|&k| glyphs.get(k).map_or((0, 0), |g| (g.x, g.y)));
    let mut out = Vec::new();
    let mut used = vec![false; pieces.len()];
    for start in 0..pieces.len() {
        if used.get(start).copied().unwrap_or(true) {
            continue;
        }
        let Some(first) = pieces.get(start).and_then(|&k| glyphs.get(k)) else {
            continue;
        };
        // 同じベースラインの部品を、左から 4 つ取る。
        let row: Vec<usize> = (start..pieces.len())
            .filter(|&j| !used.get(j).copied().unwrap_or(true))
            .filter(|&j| {
                pieces
                    .get(j)
                    .and_then(|&k| glyphs.get(k))
                    .is_some_and(|g| (i64::from(g.y) - i64::from(first.y)).abs() <= tol)
            })
            .take(4)
            .collect();
        if row.len() < 4 {
            continue;
        }
        let ids: Vec<usize> = row.iter().filter_map(|&j| pieces.get(j).copied()).collect();
        let chars: Vec<char> = ids
            .iter()
            .filter_map(|&k| glyphs.get(k).and_then(|g| g.ch))
            .collect();
        let under = if chars == UNDERBRACE_PIECES {
            true
        } else if chars == OVERBRACE_PIECES {
            false
        } else {
            continue;
        };
        let (Some(ga), Some(gd)) = (
            ids.first().and_then(|&k| glyphs.get(k)),
            ids.last().and_then(|&k| glyphs.get(k)),
        ) else {
            continue;
        };
        for &j in &row {
            if let Some(u) = used.get_mut(j) {
                *u = true;
            }
        }
        let mut arr = [0usize; 4];
        for (slot, id) in arr.iter_mut().zip(ids.iter()) {
            *slot = *id;
        }
        out.push(BraceSpan {
            x0: ga.x,
            x1: gd.right,
            y: ga.y,
            under,
            pieces: arr,
        });
    }
    out
}

/// 1 つの段の行から、別行数式を切り出す（設計書 7 章「別行数式とインライン数式」）。
/// 段の左右の端（`column`）が `None` なら、行の外接矩形の左右の端を使う。
pub(crate) fn find_display(
    input: &Input,
    lines: &[Line],
    column: Option<(Coord, Coord)>,
    body: Coord,
) -> Vec<DisplayMath> {
    if lines.is_empty() {
        return Vec::new();
    }
    let all: Vec<Vec<G<'_>>> = lines.iter().map(|l| line_glyphs(input, l)).collect();
    let cmr_math = cmr_is_math(all.iter().flatten());
    let mut infos: Vec<LineInfo<'_>> = all
        .into_iter()
        .map(|glyphs| {
            let math = line_math(&glyphs, body, cmr_math).math;
            let number = equation_number(&glyphs, thresholds::EQUATION_NUMBER_GAP.of(body));
            let body_len = number.as_ref().map_or(glyphs.len(), |(p, _)| *p);
            let members: Vec<&G<'_>> = glyphs.iter().take(body_len).collect();
            let bbox = bbox(&members);
            LineInfo {
                glyphs,
                math,
                number,
                bbox,
            }
        })
        .collect();
    let (col_left, col_right) = match column {
        Some((l, r)) if r > l => (l, r),
        _ => (
            infos
                .iter()
                .filter_map(|i| i.bbox)
                .map(|b| b.x)
                .min()
                .unwrap_or(0),
            infos
                .iter()
                .filter_map(|i| i.bbox)
                .map(|b| b.right())
                .max()
                .unwrap_or(0),
        ),
    };
    let n = lines.len();
    let mut parent: Vec<usize> = (0..n).collect();
    let mut fraction = vec![false; n];
    let pad = clamp(thresholds::FRACTION_RULE_PAD.of(body));
    let near = thresholds::LARGE_OPERATOR_GAP.of(body);
    let page = lines.first().map_or(0, |l| l.page);

    // 横長の Rule の真上と真下の行と、Rule の高さにある行の断片を、1 つの候補にまとめる（分数）。
    if let Some(info) = input.pages.get(page) {
        for r in info.rules.range() {
            let Some(rule) = input.rules.get(r) else {
                continue;
            };
            let rr = rule.rect;
            if rr.w <= rr.h {
                continue;
            }
            let mut above = Vec::new();
            let mut below = Vec::new();
            let mut side = Vec::new();
            for (li, info) in infos.iter().enumerate() {
                let Some(b) = info.bbox else { continue };
                let line_y = lines.get(li).map_or(0, |l| l.baseline);
                let base = reference_baseline(&info.glyphs).map_or(line_y, |(y, _)| y);
                // 真上と真下の行は、字形のどれかが Rule の横の範囲にあればよい。
                // `e^{\frac{a}{b}}` の分母の b は、e と同じ行に入るため（実測、2026-12-04）。
                let within = any_center_within(
                    info,
                    rr.x.saturating_sub(pad),
                    rr.right().saturating_add(pad),
                );
                if within && base < rr.y && i64::from(rr.y) - i64::from(b.bottom()) <= near {
                    above.push(li);
                } else if within
                    && base > rr.bottom()
                    && i64::from(b.y) - i64::from(rr.bottom()) <= near
                {
                    below.push(li);
                } else if b.y <= rr.y
                    && b.bottom() >= rr.y
                    && i64::from(b.right()) >= i64::from(rr.x) - i64::from(body)
                    && i64::from(b.x) <= i64::from(rr.right()) + i64::from(body)
                {
                    side.push(li);
                }
            }
            if above.is_empty() {
                // 根号の Rule と上線：Rule の真下の行と、Rule の高さにある行の断片（根号の字形を含む）をまとめる。
                if let Some(&first) = below.first() {
                    for &li in below.iter().chain(side.iter()) {
                        union(&mut parent, first, li);
                    }
                }
                continue;
            }
            if below.is_empty() {
                continue;
            }
            // 分子か分母の、Rule の横の範囲にある字形の広がりが、Rule の幅の 8 割以上であること。
            let x0 = rr.x.saturating_sub(pad);
            let x1 = rr.right().saturating_add(pad);
            let spread = |ls: &[usize]| -> i64 {
                let inside: Vec<&G<'_>> = ls
                    .iter()
                    .filter_map(|&li| infos.get(li))
                    .flat_map(|i| i.glyphs.iter().take(i.body_len()))
                    .filter(|g| g.center_x() >= x0 && g.center_x() <= x1)
                    .collect();
                let l = inside.iter().map(|g| g.x).min();
                let r = inside.iter().map(|g| g.right).max();
                match (l, r) {
                    (Some(l), Some(r)) => i64::from(r) - i64::from(l),
                    _ => 0,
                }
            };
            let fill = spread(&above).max(spread(&below));
            if !thresholds::FRACTION_RULE_FILL.ge(fill, i64::from(rr.w)) {
                continue;
            }
            let first = above.first().copied().unwrap_or(0);
            for &li in above.iter().chain(below.iter()).chain(side.iter()) {
                union(&mut parent, first, li);
                if let Some(f) = fraction.get_mut(li) {
                    *f = true;
                }
            }
        }
    }

    // 大きな演算子か演算子の名前の真上か真下にあって、その x の範囲に収まる行を、同じ候補にまとめる。
    for (li, info) in infos.iter().enumerate() {
        let Some(lb) = info.bbox else { continue };
        let mut ops: Vec<(Coord, Coord)> = Vec::new();
        for g in info.glyphs.iter().take(info.body_len()) {
            if matches!(symbols::lookup(g.kind, g.text), Sym::LargeOp(_)) {
                ops.push((g.x, g.right));
            }
        }
        for (s, e) in operator_runs(&info.glyphs) {
            if let (Some(a), Some(b)) = (info.glyphs.get(s), info.glyphs.get(e.saturating_sub(1))) {
                ops.push((a.x, b.right));
            }
        }
        // 横に置いた波括弧の下（上）の説明の文字も、大きな演算子の真下の添字と同じく、小さい字形の固まりの中央が
        // 波括弧の横の範囲にある行をまとめる（DPO の式 (10) の「KL」、2026-12-07）。
        for b in brace_spans(&info.glyphs, body) {
            ops.push((b.x0, b.x1));
        }
        // 背の高い左の区切り（CMEX）の右から、対になる右の区切りまでの範囲。
        // 行列と cases の各行は、区切りの内側に縦に並ぶ別々の行になるため、区切りの行と同じ候補にまとめる。
        // (区切りの右端, 対になる右の区切りの左端, 区切りの縦の範囲の上端と下端（分からなければ None）)
        let mut paired: Vec<(Coord, Coord, Option<Extent>)> = Vec::new();
        // 部品を積んだ cases の波括弧（⎧⎪⎨⎩）は、部品がいくつもの行に分かれるので、部品のある行をどれもまとめ、
        // 波括弧の縦の範囲に中央のある、波括弧より右の行もまとめる。
        // 4 行の cases が行ごとに別の式と段落に分かれたため（Nemotron-Cascade、arXiv 2512.13607v2 の式 (2)、2026-12-26）。
        for g in info.glyphs.iter().filter(|g| is_brace_top(g)) {
            let all = infos.iter().flat_map(|i| i.glyphs.iter());
            let Some((top, bottom)) = brace_stack(all, g, body) else {
                continue;
            };
            for (mi, other) in infos.iter().enumerate() {
                let Some(ob) = other.bbox else { continue };
                let piece = other
                    .glyphs
                    .iter()
                    .any(|h| in_brace_stack(h, g, body) && h.y >= top && h.y <= bottom);
                let cy = mid(ob.y, ob.bottom());
                let row = ob.x >= g.x
                    && cy >= top
                    && cy <= bottom
                    && any_center_within(other, g.right, col_right);
                if mi != li && (piece || row) {
                    union(&mut parent, li, mi);
                }
            }
        }
        // 対になる右の区切りが同じ行にない左の区切り：(区切りの右端, 区切りの左端, 縦の範囲)
        let mut unpaired: Vec<(Coord, Coord, Rect)> = Vec::new();
        for (k, g) in info.glyphs.iter().enumerate().take(info.body_len()) {
            if let Sym::Delim(_, true, _) = symbols::lookup(g.kind, g.text) {
                if g.kind != FontKind::LargeSymbol {
                    continue;
                }
                let partner = info.glyphs.iter().skip(k + 1).find(|h| {
                    h.kind == FontKind::LargeSymbol
                        && matches!(symbols::lookup(h.kind, h.text), Sym::Delim(_, false, _))
                });
                match partner {
                    // 本文の行の中で対になった区切り（インライン数式の `\bigl\{…\bigr\}`）も、ほかの行をまとめない。
                    // 上の別行数式が本文の行にまとまり、数式の字形の割合を満たさなくなるため（DPO の論文の PDF、2026-12-07）。
                    // 本文の行は、数式の字形でない本文の大きさの英字を含む行とする。下の括弧の説明の文字（`\text` の小さい字）の行は
                    // 本文の行にしない。
                    Some(h) if info.mathish() || !info.body_text(body) => {
                        let extent = symbols::cmex_delim_depth_tenths(g.text).map(|t| {
                            let depth = i64::from(g.size) * t / 10;
                            let top = g.y.saturating_sub(g.size / 10);
                            let bottom =
                                Coord::try_from(i64::from(g.y) + depth).unwrap_or(Coord::MAX);
                            (top, bottom)
                        });
                        paired.push((g.right, h.x, extent));
                    }
                    Some(_) => {}
                    // 本文の行の区切り（行末で分かれたインライン数式の `\bigl\{`）は cases にしない。
                    // 下の別行数式が本文の行にまとまり、数式の字形の割合を満たさなくなるため（レビューの指摘、2026-12-05）。
                    None if info.mathish() => {
                        // cases の `\{`。区切りの字形だけの行の断片になり、
                        // 行の右端では内側の範囲が空になるので、段の右端までを内側にする。
                        // 縦の範囲は、区切りの上端から、ベースラインの下へフォントサイズの 3 倍まで（cmex10 の最も大きい区切り）とする。
                        // pdf.js の CMEX の字形の縦の範囲は実際よりずっと小さく、cases の 2 行目まで届かないため
                        // （確認用の PDF の `math-limits.tex` と Kim18a の式 (5) で実測、2026-12-05）。
                        let reach = thresholds::DELIM_REACH.of(g.size);
                        let bottom = i64::from(g.y).saturating_add(reach);
                        let bottom = Coord::try_from(bottom).unwrap_or(Coord::MAX);
                        let rect = Rect {
                            x: g.x,
                            y: g.top,
                            w: g.right.saturating_sub(g.x),
                            h: bottom.saturating_sub(g.top).max(0),
                        };
                        unpaired.push((g.right, g.x, rect.union(&lb)));
                    }
                    None => {}
                }
            }
        }
        for (x0, x1, extent) in paired {
            for (mi, other) in infos.iter().enumerate() {
                if mi == li {
                    continue;
                }
                let Some(ob) = other.bbox else { continue };
                // 区切りの内側の行は、数式の行で、縦の中央が区切りの縦の範囲にあるものに限る。
                // 文字コードから大きさの分かる区切り（`\Bigl(` など）は、cmex10 の字形の深さから縦の範囲を決める。
                // 本文のインライン数式の `\left(` の行の断片が、すぐ上の別行数式の行と、下の本文の行をまとめていたため
                // （DPO の式 (4) と、その下の「where Z(x) = …」の段落、2026-12-07）。
                if !other.mathish() {
                    continue;
                }
                if let Some((top, bottom)) = extent {
                    let cy = mid(ob.y, ob.bottom());
                    if cy < top || cy > bottom {
                        continue;
                    }
                }
                if any_center_within(other, x0, x1) && vertical_gap(&lb, &ob) <= near {
                    union(&mut parent, li, mi);
                }
            }
        }
        for (x0, left_edge, reach) in unpaired {
            // 区切りより左から始まる行（別行数式の後ろの本文の行）は入れない。
            let mut rows: Vec<(usize, Rect)> = infos
                .iter()
                .enumerate()
                .filter(|&(mi, _)| mi != li)
                .filter_map(|(mi, other)| {
                    let ob = other.bbox?;
                    (any_center_within(other, x0, col_right)
                        && ob.x >= left_edge
                        && vertical_gap(&reach, &ob) <= near)
                        .then_some((mi, ob))
                })
                .collect();
            // 区切りの行から上から順に、縦の隙間が 1.0 倍以内で連なる行だけを入れる。
            // 縦の範囲は最も大きい区切りの高さで、cases の下端より下まで届くので、
            // すぐ下の別の別行数式を cases の行にしないため（レビューの指摘、2026-12-05）。
            rows.sort_by_key(|&(_, ob)| (ob.y, ob.x));
            let mut acc = lb;
            for (mi, ob) in rows {
                if vertical_gap(&acc, &ob) > near {
                    break;
                }
                acc = acc.union(&ob);
                union(&mut parent, li, mi);
            }
        }
        if !ops.is_empty() {
            for (mi, other) in infos.iter().enumerate() {
                if mi == li {
                    continue;
                }
                let Some(ob) = other.bbox else { continue };
                // 縦の隙間は、演算子の字形ではなく演算子のある行の外接矩形から測る。
                // pdf.js の CMEX の字形の縦の範囲はフォント全体の値で、別行数式の ∑ の実際の高さを表さないため（実測、2026-12-04）。
                if vertical_gap(&lb, &ob) > near {
                    continue;
                }
                let one = ops.iter().any(|&(x0, x1)| {
                    centers_within(other, x0.saturating_sub(pad), x1.saturating_add(pad))
                });
                if one || clusters_under(other, &ops, pad, body) {
                    union(&mut parent, li, mi);
                }
            }
        }
    }

    // 数式の字形が半分以上の行の断片どうしで、縦の隙間が本文のフォントサイズの 0.5 倍以内、
    // 横の隙間が 1.5 倍以内のものを、同じ候補にまとめる。
    // pdf.js の CMEX の字形の縦の範囲は実際より小さく、別行数式の ∑ や ∫ と、行列の各行は、別々の行の断片になるため（実測、2026-12-04）。
    let merge_gap = thresholds::DISPLAY_MERGE_GAP.of(body);
    let fragment_gap = thresholds::DISPLAY_FRAGMENT_GAP.of(body);
    for a in 0..n {
        let Some(ia) = infos.get(a) else { continue };
        let Some(ra) = ia.bbox else { continue };
        if !ia.mathish() {
            continue;
        }
        for b in a + 1..n {
            let Some(ib) = infos.get(b) else { continue };
            let Some(rb) = ib.bbox else { continue };
            if !ib.mathish() {
                continue;
            }
            let hgap = (i64::from(rb.x) - i64::from(ra.right()))
                .max(i64::from(ra.x) - i64::from(rb.right()));
            // 段の左端から本文の語で始まる行（`where S_q = \{…\}.`）は、上の行の続きの断片にしない（下の別行数式の行のまとめ方と同じ）。
            let lower_is_word = if rb.y >= ra.y {
                ib.starts_paragraph_line(col_left, body)
            } else {
                ia.starts_paragraph_line(col_left, body)
            };
            if vertical_gap(&ra, &rb) <= merge_gap && hgap <= fragment_gap && !lower_is_word {
                union(&mut parent, a, b);
            }
        }
    }

    // 候補ごとに、中央揃えと数式の字形の割合を確かめる。
    let width = i64::from(col_right) - i64::from(col_left);
    let mut groups: Vec<Vec<usize>> = Vec::new();
    for li in 0..n {
        let root = find(&mut parent, li);
        match groups
            .iter_mut()
            .find(|g| g.first().is_some_and(|&f| find_root(&parent, f) == root))
        {
            Some(g) => g.push(li),
            None => groups.push(vec![li]),
        }
    }
    // 本文の行の間隔：数式の行でなく、段の幅の半分以上ある行どうしの、ベースラインの間隔の中央値。
    let pitch = {
        let wide = |li: usize| {
            infos.get(li).is_some_and(|i| {
                !i.mathish()
                    && i.bbox
                        .is_some_and(|b| thresholds::DISPLAY_WIDE_LINE.ge(i64::from(b.w), width))
            })
        };
        let mut diffs: Vec<i64> = (1..n)
            .filter(|&li| wide(li) && wide(li - 1))
            .filter_map(|li| {
                let a = lines.get(li - 1)?.baseline;
                let b = lines.get(li)?.baseline;
                (b > a).then(|| i64::from(b) - i64::from(a))
            })
            .collect();
        diffs.sort_unstable();
        diffs.get(diffs.len() / 2).copied()
    };
    // 1 本の行の候補が、前後の行から本文の行の間隔の 1.5 倍以上離れているか（段の下端の行は、後ろを問わない）。
    let isolated = |li: usize| {
        let Some(p) = pitch else { return false };
        let base = |k: usize| lines.get(k).map(|l| i64::from(l.baseline));
        let (Some(y), Some(above)) = (base(li), li.checked_sub(1).and_then(base)) else {
            return false;
        };
        let below = base(li + 1);
        thresholds::DISPLAY_ISOLATION.ge(y - above, p)
            && below.is_none_or(|b| thresholds::DISPLAY_ISOLATION.ge(b - y, p))
    };
    // 候補の上下に、本文の行の間より広い空きがあるか（段の上端と下端では、行のある側だけを見る。どちらにも行がなければ偽）。
    let set_apart = |g: &[usize], rect: &Rect| {
        let mut above = None;
        let mut below = None;
        for (li, info) in infos.iter().enumerate() {
            let Some(b) = info.bbox.filter(|_| !g.contains(&li)) else {
                continue;
            };
            if i64::from(b.y) + i64::from(b.bottom()) < i64::from(rect.y) + i64::from(rect.bottom())
            {
                let d = i64::from(rect.y) - i64::from(b.bottom());
                above = Some(above.map_or(d, |a: i64| a.min(d)));
            } else {
                let d = i64::from(b.y) - i64::from(rect.bottom());
                below = Some(below.map_or(d, |a: i64| a.min(d)));
            }
        }
        let wide = |d: i64| thresholds::DISPLAY_SKIP.ge(d, i64::from(body));
        (above.is_some() || below.is_some()) && above.is_none_or(wide) && below.is_none_or(wide)
    };
    // 候補の右に、式の番号だけの行（`(3)`）があるか（[`number_beside`]）。
    let number_gap = thresholds::EQUATION_NUMBER_GAP.of(body);
    let beside_number = |rect: &Rect| {
        (0..n).any(|li| {
            lines.get(li).is_some_and(|line| {
                infos
                    .get(li)
                    .is_some_and(|i| standalone_number(i).is_some())
                    && number_beside(&line.bbox, rect, col_right, number_gap, body)
            })
        })
    };
    let mut displays: Vec<Vec<usize>> = Vec::new();
    for g in &groups {
        let mut rect: Option<Rect> = None;
        let mut total = 0usize;
        let mut math = 0usize;
        let mut has_number = false;
        let mut has_fraction = false;
        let mut has_brace = false;
        // 式の番号だけの行（`(3)`）は、数式の字形の多い行として候補にまとまることがあるが、外接矩形には入れない。
        // 入れると候補が段の右端まで広がり、番号を候補の右の行として見つけられないため（ReMemSplat の式 (11)、2026-12-12）。
        let number_only = |li: usize| {
            g.len() > 1
                && infos
                    .get(li)
                    .is_some_and(|i| standalone_number(i).is_some())
        };
        for &li in g {
            let Some(info) = infos.get(li) else { continue };
            if let Some(b) = info.bbox
                && !number_only(li)
            {
                rect = Some(rect.map_or(b, |r| r.union(&b)));
            }
            total += info.body_len();
            math += info.math_count();
            has_number |= info.number.is_some();
            has_fraction |= fraction.get(li).copied().unwrap_or(false);
            // 部品を積んだ cases の波括弧も、別行数式にしか現れず、条件の語（`if …`、`otherwise`）は本文の英字になる。
            has_brace |=
                !brace_spans(&info.glyphs, body).is_empty() || info.glyphs.iter().any(is_brace_top);
        }
        let Some(rect) = rect else { continue };
        let left = i64::from(rect.x) - i64::from(col_left);
        let right = i64::from(col_right) - i64::from(rect.right());
        // 段の幅が 0 なら、余白の割合は決められないので中央揃えとみなさない。
        let centered = width > 0
            && thresholds::DISPLAY_MARGIN.ge(left, width)
            && thresholds::DISPLAY_MARGIN.ge(right, width)
            && (left - right).abs() <= i64::from(body);
        // 横に置いた波括弧（`\underbrace`）は別行数式にしか現れず、説明の文字は本文の英字なので、
        // 中央揃えと数式の字形の割合を問わない。段の幅いっぱいの番号のない式が本文の段落に混ざったため（DPO の 4 章の勾配の式、2026-12-07）。
        let enough_math = math > 0 && (has_fraction || has_brace || math * 2 >= total);
        // 語の多い別行数式（`\text{Wh} = \text{GPU-h} \times …`）は、段の幅いっぱいで中央揃えにならず、数式の字形も半分に満たない。
        // 数式のフォントの関係の記号を含む段の幅の半分以上の 1 本の行が、前後の行から本文の行の間隔の 1.5 倍以上離れていれば、
        // 別行数式とする（LLaMA の 6 章の Wh の式、2026-12-07）。
        let spaced_relation =
            match g.as_slice() {
                [li] => {
                    isolated(*li)
                        && thresholds::DISPLAY_WIDE_LINE.ge(i64::from(rect.w), width)
                        && infos.get(*li).is_some_and(|i| {
                            let rel = i.glyphs.iter().zip(&i.math).take(i.body_len()).position(
                                |(g, &m)| {
                                    m && g.ch.is_some_and(symbols::is_relation)
                                        && !smaller(g.size, body)
                                },
                            );
                            // 関係の記号の左は、空白の隙間のない 1 つの続き（`Wh`、`f(x)`）に限る。
                            // ACM の CCS Concepts の行（`Computing methodologies → Shape analysis`）のように、
                            // 語の並びの途中に矢印のある本文の行を、別行数式にしないため（acm-front.tex、2026-12-07）。
                            rel.is_some_and(|r| {
                                r > 0
                                    && i.glyphs.get(..r).is_some_and(|left| {
                                        left.windows(2).all(|w| match w {
                                            [a, b] => gap(a, b) <= thresholds::SPACE_GAP.of(b.size),
                                            _ => true,
                                        })
                                    })
                            })
                        })
                }
                _ => false,
            };
        // 式の番号が行と同じ行にならない別行数式（2 行の式の行の間の番号と、段の幅いっぱいの式の下の行の番号）も、
        // 番号のある候補として中央揃えを問わない（ReMemSplat、arXiv 2612.17335v1 の式 (11) と (12)、2026-12-12）。
        has_number |= beside_number(&rect);
        // 段の幅いっぱいに組んだ、番号も余白もない別行数式（語で 2 つの式をつないだものなど）。
        let wide_isolated = g.len() > 1
            && math * 2 >= total
            && thresholds::DISPLAY_WIDE_LINE.ge(i64::from(rect.w), width)
            && set_apart(g, &rect);
        if (has_number || centered || has_brace) && enough_math || spaced_relation || wide_isolated
        {
            displays.push(g.clone());
        }
    }

    // 別行数式の行と x の範囲が重なり、縦の隙間が本文のフォントサイズの 0.5 倍以内の、数式の字形が半分以上の行もまとめる。
    let mut used = vec![false; n];
    for d in &displays {
        for &li in d {
            if let Some(u) = used.get_mut(li) {
                *u = true;
            }
        }
    }
    for d in displays.iter_mut() {
        let mut changed = true;
        while changed {
            changed = false;
            let rect = d
                .iter()
                .filter_map(|&li| infos.get(li).and_then(|i| i.bbox))
                .reduce(|a, b| a.union(&b));
            let Some(rect) = rect else { break };
            for li in 0..n {
                if used.get(li).copied().unwrap_or(true) {
                    continue;
                }
                let Some(info) = infos.get(li) else { continue };
                let Some(b) = info.bbox else { continue };
                let overlap_x = b.x <= rect.right() && b.right() >= rect.x;
                // 段の左端から本文の語で始まる行（`where S_q = \{…\}.`）は、数式の字形が半分以上でもまとめない。段の幅いっぱいの別行数式の
                // すぐ下にあり、縦の隙間が 0.5 倍以内になったため（ReMemSplat、arXiv 2612.17335v1 の式 (16)、2026-12-12）。
                if overlap_x
                    && vertical_gap(&rect, &b) <= merge_gap
                    && info.math_dominant()
                    && !info.starts_paragraph_line(col_left, body)
                {
                    d.push(li);
                    used[li] = true;
                    changed = true;
                }
            }
        }
        d.sort_unstable();
    }

    // 式の番号だけの行（`(3)`）が、番号のない別行数式の右にあり、その縦の範囲の中にあれば、その別行数式の番号にする。
    // `aligned` のように 2 行以上の別行数式では、式の番号が行と行の間の高さに置かれ、どの行とも同じ行にならないため
    // （`large.tex` で起きた、2026-12-04）。
    for d in displays.iter_mut() {
        if d.iter()
            .any(|&li| infos.get(li).is_some_and(|i| i.number.is_some()))
        {
            continue;
        }
        // 段の幅いっぱいの式では、同じ行の番号の前の空きが 1.0 倍に足りないことがある。別行数式と決まった後なので、
        // 番号の右端が段の右端にそろえば、空きが 0.5 倍を超えるだけで番号にする（Nemotron-Cascade の式 (1)、2026-12-26）。
        let tight = d.iter().find_map(|&li| {
            let glyphs = &infos.get(li)?.glyphs;
            let flush =
                (i64::from(col_right) - i64::from(glyphs.last()?.right)).abs() <= i64::from(body);
            let min_gap = thresholds::EQUATION_NUMBER_TIGHT_GAP.of(body);
            equation_number(glyphs, min_gap)
                .filter(|_| flush)
                .map(|number| (li, number))
        });
        if let Some((li, number)) = tight {
            if let Some(info) = infos.get_mut(li) {
                info.number = Some(number);
            }
            continue;
        }
        let rect = d
            .iter()
            .filter(|&&li| {
                d.len() == 1 || infos.get(li).is_none_or(|i| standalone_number(i).is_none())
            })
            .filter_map(|&li| infos.get(li).and_then(|i| i.bbox))
            .reduce(|a, b| a.union(&b));
        let Some(rect) = rect else { continue };
        // 候補にまとまった式の番号だけの行も、番号にする。
        let found = (0..n).find_map(|li| {
            if used.get(li).copied().unwrap_or(true) && !d.contains(&li) {
                return None;
            }
            let line = lines.get(li)?;
            let number = standalone_number(infos.get(li)?)?;
            number_beside(&line.bbox, &rect, col_right, number_gap, body).then_some((li, number))
        });
        if let Some((li, number)) = found {
            if let Some(info) = infos.get_mut(li) {
                info.number = Some((0, number));
            }
            if let Some(u) = used.get_mut(li) {
                *u = true;
            }
            if !d.contains(&li) {
                d.push(li);
            }
            d.sort_unstable();
        }
    }

    // 続く 2 つの別行数式の、最初の関係の記号の x がそろっていれば、1 つの別行数式（aligned）にまとめる。
    // `align*` の各行は、行の間が本文のフォントサイズの 0.5 倍より広く、上のまとめ方では別の別行数式になるため。
    displays.sort_by_key(|d| d.first().copied().unwrap_or(0));
    let mut merged: Vec<Vec<usize>> = Vec::new();
    for d in displays {
        let joinable = merged
            .last()
            .is_some_and(|prev| aligned_with(lines, &infos, prev, &d, &used, body));
        match merged.last_mut() {
            Some(prev) if joinable => {
                prev.extend(d);
                prev.sort_unstable();
            }
            _ => merged.push(d),
        }
    }
    let displays = merged;

    // 式の番号の候補が 2 本以上の行にあれば、番号のある行ごとに分ける。
    let mut split: Vec<Vec<usize>> = Vec::new();
    for d in displays {
        let numbered: Vec<usize> = d
            .iter()
            .copied()
            .filter(|&li| infos.get(li).is_some_and(|i| i.number.is_some()))
            .collect();
        if numbered.len() < 2 {
            split.push(d);
            continue;
        }
        let mut parts: Vec<Vec<usize>> = vec![Vec::new(); numbered.len()];
        for &li in &d {
            let y = lines.get(li).map_or(0, |l| l.baseline);
            let mut best = 0usize;
            let mut best_d = i64::MAX;
            for (k, &nl) in numbered.iter().enumerate() {
                let ny = lines.get(nl).map_or(0, |l| l.baseline);
                let dist = (i64::from(y) - i64::from(ny)).abs();
                if dist < best_d {
                    best_d = dist;
                    best = k;
                }
            }
            if let Some(p) = parts.get_mut(best) {
                p.push(li);
            }
        }
        split.extend(parts.into_iter().filter(|p| !p.is_empty()));
    }

    let mut out: Vec<DisplayMath> = split
        .into_iter()
        .filter_map(|d| make_display(input, lines, &infos, d, body))
        .collect();
    out.sort_by_key(|d| d.lines.first().copied().unwrap_or(0));
    out
}

/// 別行数式の、最初の関係の記号の x（基準のフォントサイズの字形で、基準のベースラインにあるもの）。
fn relation_x(infos: &[LineInfo<'_>], d: &[usize], body: Coord) -> Option<Coord> {
    let glyphs: Vec<G<'_>> = d
        .iter()
        .filter_map(|&li| infos.get(li))
        .flat_map(|i| i.glyphs.iter().take(i.body_len()).copied())
        .collect();
    let (y, size) = reference_baseline(&glyphs)?;
    let tol = thresholds::MATH_ROW_SEPARATION.of(body) / 5;
    glyphs
        .iter()
        .filter(|g| {
            g.kind != FontKind::LargeSymbol
                && g.ch.is_some_and(symbols::is_relation)
                && !smaller(g.size, size)
                && (i64::from(g.y) - i64::from(y)).abs() <= tol
        })
        .map(|g| g.x)
        .min()
}

/// 2 つの別行数式を 1 つの aligned にまとめてよいか：式の番号がなく、間に別の行がなく、縦の隙間が狭く、
/// 最初の関係の記号の x がそろう。
fn aligned_with(
    lines: &[Line],
    infos: &[LineInfo<'_>],
    a: &[usize],
    b: &[usize],
    used: &[bool],
    body: Coord,
) -> bool {
    let numbered = |d: &[usize]| {
        d.iter()
            .any(|&li| infos.get(li).is_some_and(|i| i.number.is_some()))
    };
    if numbered(a) || numbered(b) {
        return false;
    }
    let (Some(&a_last), Some(&b_first)) = (a.iter().max(), b.iter().min()) else {
        return false;
    };
    if (a_last + 1..b_first)
        .any(|li| !used.get(li).copied().unwrap_or(false) || lines.get(li).is_none())
    {
        return false;
    }
    let rect = |d: &[usize]| {
        d.iter()
            .filter_map(|&li| infos.get(li).and_then(|i| i.bbox))
            .reduce(|x, y| x.union(&y))
    };
    let (Some(ra), Some(rb)) = (rect(a), rect(b)) else {
        return false;
    };
    if vertical_gap(&ra, &rb) > thresholds::ALIGNED_ROW_GAP.of(body) {
        return false;
    }
    match (relation_x(infos, a, body), relation_x(infos, b, body)) {
        (Some(xa), Some(xb)) => {
            (i64::from(xa) - i64::from(xb)).abs() <= thresholds::ALIGNED_REL_DX.of(body)
        }
        _ => false,
    }
}

fn find_root(parent: &[usize], mut a: usize) -> usize {
    let mut guard = 0usize;
    while let Some(&p) = parent.get(a) {
        if p == a || guard > parent.len() {
            break;
        }
        a = p;
        guard += 1;
    }
    a
}

fn make_display(
    input: &Input,
    lines: &[Line],
    infos: &[LineInfo<'_>],
    d: Vec<usize>,
    body: Coord,
) -> Option<DisplayMath> {
    let page = lines.get(*d.first()?)?.page;
    let mut members: Vec<&G<'_>> = Vec::new();
    let mut number = None;
    for &li in &d {
        let info = infos.get(li)?;
        members.extend(info.glyphs.iter().take(info.body_len()));
        if number.is_none() {
            number = info.number.as_ref().map(|(_, s)| s.clone());
        }
    }
    let rect = bbox(&members)?;
    let rules = rules_in(input, page, &rect, body);
    let mut full = rect;
    for &r in &rules {
        if let Some(rule) = input.rules.get(r) {
            full = full.union(&rule.rect);
        }
    }
    let owned: Vec<G<'_>> = members.iter().map(|g| **g).collect();
    let baseline = reference_baseline(&owned).map_or(full.bottom(), |(y, _)| y);
    let mut glyphs: Vec<usize> = members.iter().map(|g| g.id).collect();
    // 行の空白だけの字形も別行数式の字形に入れる（範囲と TeX には使わない。TeX の組み立てが空白を除く）。
    // 行は別行数式に移るので、ここで入れないと、その字形がどのブロックにも入らずに落ちるため
    // （設計書 7 章「別行数式とインライン数式」、14 章「読み順と段落」）。
    for &li in &d {
        let Some(line) = lines.get(li) else { continue };
        glyphs.extend(
            line.glyphs
                .iter()
                .copied()
                .filter(|&id| glyph(input, id).is_some_and(|g| g.is_space())),
        );
    }
    Some(DisplayMath {
        lines: d,
        span: MathSpan {
            page,
            glyphs,
            rules,
            rect: full,
            baseline_from_bottom: full.bottom().saturating_sub(baseline).max(0),
            number,
        },
    })
}
