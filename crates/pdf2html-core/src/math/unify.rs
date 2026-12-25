//! 数式のフォントの字形の文字列を、対応表（ToUnicode）の種類によらない 1 つの書き方にそろえる
//! （設計書 7 章「数式の字形の見分け方」の「文字のそろえ方」）。
//!
//! 担当：数式。

use crate::types::{Input, MathClass, Span};
use std::borrow::Cow;

/// 数式のフォントの字形の文字列をそろえた入力を返す。変える字形がなければ、元の入力をそのまま返す。
///
/// LaTeX の cmap パッケージの対応表（CMap の名前が `TeX-MI`、`TeX-OMS`、`TeX-MEX`）は、数式の英字を数学用の英字
/// （`𝐺`、`𝜃`、`𝒟`）に、CMEX の大きな記号の異体字セレクターを U+FE00 からの番号にする。
/// pdfTeX の組み込みの対応表（`TeX-cmmi10-builtin` など）は、ふつうの英字と、U+FE01 からの番号にする。
/// 同じ `(` と U+FE01 の組が、前者では `\Bigl(`、後者では `\bigl(` を指すので、字形ごとの表引きでは区別できない。
/// そこで、文書に前者の印（数学用の英字か U+FE00）があるかを先に見て、後者の書き方にそろえる
/// （Nemotron-Cascade、arXiv 2512.13607v2 と、ReMemSplat、arXiv 2612.17335v1 の ToUnicode を読んで確かめた、2026-12-26）。
pub fn unify(input: &Input) -> Cow<'_, Input> {
    let class = |k: usize| {
        input
            .glyph_font(k)
            .map_or(MathClass::None, |f| f.math_class)
    };
    let chars = |k: usize| core::str::from_utf8(input.glyph_text(k)).unwrap_or("");
    let zero_based = (0..input.glyphs.len()).any(|k| match class(k) {
        MathClass::MathItalic | MathClass::Symbol => chars(k).chars().any(is_math_alphanumeric),
        MathClass::LargeSymbol => chars(k).chars().nth(1) == Some('\u{FE00}'),
        _ => false,
    });
    if !zero_based {
        return Cow::Borrowed(input);
    }
    let mut out = input.clone();
    for k in 0..input.glyphs.len() {
        let class = class(k);
        let old = chars(k);
        let new: String = old
            .chars()
            .map(|c| match class {
                MathClass::MathItalic => plain_italic(c),
                MathClass::Symbol => plain_symbol(c),
                MathClass::LargeSymbol => plain_large(c),
                _ => c,
            })
            .collect();
        if new == old {
            continue;
        }
        let start = out.text.len();
        out.text.extend_from_slice(new.as_bytes());
        if let Some(g) = out.glyphs.get_mut(k) {
            g.text = Span {
                start,
                len: new.len(),
            };
        }
    }
    Cow::Owned(out)
}

/// 数学用の英数字（U+1D400〜U+1D7FF）か。
fn is_math_alphanumeric(c: char) -> bool {
    ('\u{1D400}'..='\u{1D7FF}').contains(&c)
}

/// `c` が `first` から始まる 26 文字の英字の並びにあれば、`base`（`A` か `a`）から数えた ASCII の英字。
fn letter(c: char, first: u32, base: u8) -> Option<char> {
    let i = u32::from(c).checked_sub(first)?;
    let i = u8::try_from(i).ok().filter(|i| *i < 26)?;
    Some(char::from(base + i))
}

/// 数学用の斜体の英字とギリシャ文字（CMMI）を、ふつうの文字にする。
fn plain_italic(c: char) -> char {
    /// U+1D6E2 からの大文字と ∇、U+1D6FC からの小文字と異体字。
    const GREEK: &str = "ΑΒΓΔΕΖΗΘΙΚΛΜΝΞΟΠΡΘΣΤΥΦΧΨΩ∇αβγδεζηθικλμνξοπρςστυφχψω∂ϵϑϰϕϱϖ";
    if c == 'ℎ' {
        // 数学用の斜体の h は、並びの中が欠番で、U+210E にある。
        return 'h';
    }
    letter(c, 0x1D434, b'A')
        .or_else(|| letter(c, 0x1D44E, b'a'))
        .or_else(|| {
            let i = usize::try_from(u32::from(c).checked_sub(0x1D6E2)?).ok()?;
            GREEK.chars().nth(i)
        })
        .unwrap_or(c)
}

/// 数学用の筆記体の英字（CMSY）を ASCII の大文字に、`*` を U+2217 にする。
/// CMSY の ASCII の大文字は `\mathcal` として引く（[`crate::math::symbols::lookup`]）。
fn plain_symbol(c: char) -> char {
    match c {
        'ℬ' => 'B',
        'ℰ' => 'E',
        'ℱ' => 'F',
        'ℋ' => 'H',
        'ℐ' => 'I',
        'ℒ' => 'L',
        'ℳ' => 'M',
        'ℛ' => 'R',
        '*' => '∗',
        _ => letter(c, 0x1D49C, b'A').unwrap_or(c),
    }
}

/// CMEX の異体字セレクターの番号を 1 つ進め（U+FE00〜U+FE03 を U+FE01〜U+FE04 に）、`|` の部品を U+20D3 にする。
fn plain_large(c: char) -> char {
    match c {
        '\u{FE00}' => '\u{FE01}',
        '\u{FE01}' => '\u{FE02}',
        '\u{FE02}' => '\u{FE03}',
        '\u{FE03}' => '\u{FE04}',
        '\u{20D2}' => '\u{20D3}',
        _ => c,
    }
}
