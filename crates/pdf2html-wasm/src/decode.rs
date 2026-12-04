//! `extracted` の整数の列とバイト列を確かめ、コアの [`Input`] に詰め替える（設計書 6 章「viewer とコア」）。
//!
//! 確かめずに詰め替えると、コアの検査より先にここでメモリーを使い切るか panic になるため、
//! 要素の数、範囲、区切りの位置を先に確かめる。
//! ここは wasm-bindgen に依存しないので、`cargo test` で確かめられる。

use crate::layout::{self, page};
use pdf2html_core::types::{Font, Glyph, ImageRef, MathClass, PageInfo, PathBox, Rect, Rule, Span};
use pdf2html_core::{Input, LimitItem, limits};

/// 受け取った `extracted` の中身（設計書 6 章「`extracted` の並べ方」）。
#[derive(Clone, Copy, Debug, Default)]
pub struct Raw<'a> {
    /// PageInfo の列。
    pub pages: &'a [i32],
    /// Glyph の列。
    pub glyphs: &'a [i32],
    /// Rule の列。
    pub rules: &'a [i32],
    /// PathBox の列。
    pub paths: &'a [i32],
    /// ImageRef の列。
    pub images: &'a [i32],
    /// Font の列。
    pub fonts: &'a [i32],
    /// Glyph の `text` と Font の `name` をつないだ UTF-8 のバイト列。
    pub strings: &'a [u8],
    /// 区切りの位置（文字列の数 + 1 個）。
    pub offsets: &'a [i32],
}

/// 詰め替えの失敗。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DecodeError {
    /// 並べ方が仕様の外（13 章「WASM の読み込みか実行の失敗」）。値は理由の名前で、コンソールにだけ出す。
    Invalid(&'static str),
    /// 上限を超えた（13 章「6 章『上限』で『変換しない』とした項目のどれかが上限を超える」）。
    Limit(LimitItem, u64),
}

fn records(
    data: &[i32],
    fields: usize,
    max: usize,
    item: LimitItem,
    name: &'static str,
) -> Result<usize, DecodeError> {
    if !data.len().is_multiple_of(fields) {
        return Err(DecodeError::Invalid(name));
    }
    let n = data.len() / fields;
    if n > max {
        return Err(DecodeError::Limit(item, max as u64));
    }
    Ok(n)
}

fn field(data: &[i32], i: usize, fields: usize, k: usize) -> i32 {
    data.get(i.saturating_mul(fields).saturating_add(k))
        .copied()
        .unwrap_or(0)
}

fn non_negative(v: i32, name: &'static str) -> Result<usize, DecodeError> {
    usize::try_from(v).map_err(|_| DecodeError::Invalid(name))
}

fn span(start: i32, count: i32, total: usize, name: &'static str) -> Result<Span, DecodeError> {
    let start = non_negative(start, name)?;
    let len = non_negative(count, name)?;
    match start.checked_add(len) {
        Some(end) if end <= total => Ok(Span { start, len }),
        _ => Err(DecodeError::Invalid(name)),
    }
}

fn rect(data: &[i32], i: usize, fields: usize, base: usize) -> Rect {
    Rect {
        x: field(data, i, fields, base),
        y: field(data, i, fields, base + 1),
        w: field(data, i, fields, base + 2),
        h: field(data, i, fields, base + 3),
    }
}

/// 区切りの位置を確かめ、`usize` にして返す。
///
/// 位置の範囲と順と、字形と Font の 1 つずつの文字列のバイト数を、バイト列を UTF-8 として読む前に確かめる。
/// どの文字列も上限以下で末尾がバイト列の長さと合えば、合計も上限の和以下になるので、
/// 大きなバイト列を読み通さずに済む。
fn offsets(raw: &Raw<'_>, n_glyphs: usize, n_fonts: usize) -> Result<Vec<usize>, DecodeError> {
    let expected = n_glyphs
        .checked_add(n_fonts)
        .and_then(|n| n.checked_add(1))
        .ok_or(DecodeError::Invalid("offsets"))?;
    if raw.offsets.len() != expected {
        return Err(DecodeError::Invalid("offsets-length"));
    }
    let mut out = Vec::with_capacity(raw.offsets.len());
    let mut prev = 0usize;
    for (i, &o) in raw.offsets.iter().enumerate() {
        let o = non_negative(o, "offsets-range")?;
        if (i == 0 && o != 0) || o < prev || o > raw.strings.len() {
            return Err(DecodeError::Invalid("offsets-order"));
        }
        if i > 0 {
            let len = o - prev;
            // i 番目の位置は、i - 1 番目の文字列の終わり。
            if i <= n_glyphs && len > limits::MAX_GLYPH_TEXT_BYTES {
                return Err(DecodeError::Limit(
                    LimitItem::GlyphText,
                    limits::MAX_GLYPH_TEXT_CODEPOINTS as u64,
                ));
            }
            if i > n_glyphs && len > limits::MAX_FONT_NAME_BYTES {
                return Err(DecodeError::Limit(
                    LimitItem::FontName,
                    limits::MAX_FONT_NAME_BYTES as u64,
                ));
            }
        }
        prev = o;
        out.push(o);
    }
    if prev != raw.strings.len() {
        return Err(DecodeError::Invalid("offsets-end"));
    }
    let text =
        core::str::from_utf8(raw.strings).map_err(|_| DecodeError::Invalid("strings-utf8"))?;
    if out.iter().any(|&o| !text.is_char_boundary(o)) {
        return Err(DecodeError::Invalid("offsets-order"));
    }
    Ok(out)
}

/// `extracted` の中身を確かめ、コアの [`Input`] に詰め替える。
///
/// Glyph の `text` は、バイト列をそのまま `Input::text` に写し、字形ごとには確保しない。
/// Font の `id` は列の中の位置と同じでなければならない（`Glyph::font_id` を位置として使うため）。
pub fn decode(raw: Raw<'_>) -> Result<Input, DecodeError> {
    let n_pages = records(
        raw.pages,
        layout::PAGE_FIELDS,
        limits::MAX_PAGES,
        LimitItem::Pages,
        "pages-length",
    )?;
    let n_glyphs = records(
        raw.glyphs,
        layout::GLYPH_FIELDS,
        limits::MAX_GLYPHS,
        LimitItem::Glyphs,
        "glyphs-length",
    )?;
    let n_rules = records(
        raw.rules,
        layout::RULE_FIELDS,
        limits::MAX_RULES,
        LimitItem::Rules,
        "rules-length",
    )?;
    let n_paths = records(
        raw.paths,
        layout::PATH_FIELDS,
        limits::MAX_PATHS,
        LimitItem::Paths,
        "paths-length",
    )?;
    let n_images = records(
        raw.images,
        layout::IMAGE_FIELDS,
        limits::MAX_IMAGES,
        LimitItem::Images,
        "images-length",
    )?;
    let n_fonts = records(
        raw.fonts,
        layout::FONT_FIELDS,
        limits::MAX_FONTS,
        LimitItem::Fonts,
        "fonts-length",
    )?;
    let offs = offsets(&raw, n_glyphs, n_fonts)?;

    let mut pages = Vec::with_capacity(n_pages);
    for i in 0..n_pages {
        let f = |k: usize| field(raw.pages, i, layout::PAGE_FIELDS, k);
        pages.push(PageInfo {
            index: non_negative(f(page::INDEX), "page-index")?,
            width: f(page::WIDTH),
            height: f(page::HEIGHT),
            skipped: u32::try_from(f(page::SKIPPED))
                .map_err(|_| DecodeError::Invalid("page-skipped"))?,
            glyphs: span(
                f(page::GLYPH_START),
                f(page::GLYPH_COUNT),
                n_glyphs,
                "page-glyphs",
            )?,
            rules: span(
                f(page::RULE_START),
                f(page::RULE_COUNT),
                n_rules,
                "page-rules",
            )?,
            paths: span(
                f(page::PATH_START),
                f(page::PATH_COUNT),
                n_paths,
                "page-paths",
            )?,
            images: span(
                f(page::IMAGE_START),
                f(page::IMAGE_COUNT),
                n_images,
                "page-images",
            )?,
        });
    }

    let mut glyphs = Vec::with_capacity(n_glyphs);
    for i in 0..n_glyphs {
        let f = |k: usize| field(raw.glyphs, i, layout::GLYPH_FIELDS, k);
        let start = offs.get(i).copied().unwrap_or(0);
        let end = offs.get(i + 1).copied().unwrap_or(start);
        glyphs.push(Glyph {
            text: Span {
                start,
                len: end.saturating_sub(start),
            },
            x: f(0),
            y: f(1),
            w: f(2),
            h: f(3),
            depth: f(4),
            font_id: non_negative(f(5), "glyph-font")?,
            size: f(6),
        });
    }

    let rules = (0..n_rules)
        .map(|i| Rule {
            rect: rect(raw.rules, i, layout::RULE_FIELDS, 0),
        })
        .collect();
    let paths = (0..n_paths)
        .map(|i| PathBox {
            rect: rect(raw.paths, i, layout::PATH_FIELDS, 0),
        })
        .collect();
    let images = (0..n_images)
        .map(|i| {
            let f = |k: usize| field(raw.images, i, layout::IMAGE_FIELDS, k);
            ImageRef {
                id: f(0),
                rect: rect(raw.images, i, layout::IMAGE_FIELDS, 1),
                pixel_width: f(5),
                pixel_height: f(6),
            }
        })
        .collect();

    let mut fonts = Vec::with_capacity(n_fonts);
    for i in 0..n_fonts {
        let f = |k: usize| field(raw.fonts, i, layout::FONT_FIELDS, k);
        if non_negative(f(0), "font-id")? != i {
            return Err(DecodeError::Invalid("font-id"));
        }
        let flags = u32::try_from(f(1)).map_err(|_| DecodeError::Invalid("font-flags"))?;
        if flags > 3 {
            return Err(DecodeError::Invalid("font-flags"));
        }
        let math_class =
            MathClass::from_i32(f(2)).ok_or(DecodeError::Invalid("font-math-class"))?;
        let k = n_glyphs.saturating_add(i);
        let start = offs.get(k).copied().unwrap_or(0);
        let end = offs.get(k + 1).copied().unwrap_or(start);
        fonts.push(Font {
            name: raw.strings.get(start..end).unwrap_or(&[]).to_vec(),
            flags,
            math_class,
        });
    }

    let text_end = offs.get(n_glyphs).copied().unwrap_or(0);
    Ok(Input {
        pages,
        glyphs,
        rules,
        paths,
        images,
        fonts,
        text: raw.strings.get(..text_end).unwrap_or(&[]).to_vec(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 1 ページに字形 `aé` の 2 つと Font を 1 つ置いた、正しい並べ方。
    struct Fixture {
        pages: Vec<i32>,
        glyphs: Vec<i32>,
        fonts: Vec<i32>,
        strings: Vec<u8>,
        offsets: Vec<i32>,
    }

    fn fixture() -> Fixture {
        Fixture {
            pages: vec![0, 38080, 53888, 3, 0, 2, 0, 0, 0, 0, 0, 0],
            glyphs: vec![
                0, 6400, 320, 448, 128, 0, 640, //
                320, 6400, 320, 448, 128, 0, 640,
            ],
            fonts: vec![0, 1, 1],
            strings: "aéCMMI10".as_bytes().to_vec(),
            offsets: vec![0, 1, 3, 9],
        }
    }

    fn raw(f: &Fixture) -> Raw<'_> {
        Raw {
            pages: &f.pages,
            glyphs: &f.glyphs,
            fonts: &f.fonts,
            strings: &f.strings,
            offsets: &f.offsets,
            ..Raw::default()
        }
    }

    #[test]
    fn 正しい並べ方をコアの型に詰め替える() {
        let f = fixture();
        let input = decode(raw(&f)).expect("詰め替えられる");
        assert_eq!(input.pages.len(), 1);
        assert_eq!(input.pages[0].width, 38080);
        assert_eq!(input.pages[0].skipped, 3);
        assert_eq!(input.glyphs.len(), 2);
        assert_eq!(input.glyph_text(1), "é".as_bytes());
        assert_eq!(input.fonts[0].name, b"CMMI10".to_vec());
        assert_eq!(input.fonts[0].math_class, MathClass::MathItalic);
        assert!(input.fonts[0].italic());
        assert_eq!(input.text, "aé".as_bytes().to_vec());
    }

    #[test]
    fn 要素の数が項目の数の倍数でなければ拒む() {
        let mut f = fixture();
        f.glyphs.pop();
        assert_eq!(decode(raw(&f)), Err(DecodeError::Invalid("glyphs-length")));
    }

    #[test]
    fn ページの範囲が列の外を指せば拒む() {
        let mut f = fixture();
        f.pages[page::GLYPH_COUNT] = 3;
        assert_eq!(decode(raw(&f)), Err(DecodeError::Invalid("page-glyphs")));
        f.pages[page::GLYPH_COUNT] = -1;
        assert_eq!(decode(raw(&f)), Err(DecodeError::Invalid("page-glyphs")));
    }

    #[test]
    fn 区切りの位置が_utf8_の文字の境になければ拒む() {
        let mut f = fixture();
        f.offsets = vec![0, 1, 2, 9];
        assert_eq!(decode(raw(&f)), Err(DecodeError::Invalid("offsets-order")));
    }

    #[test]
    fn 区切りの位置が減れば拒む() {
        let mut f = fixture();
        f.offsets = vec![0, 3, 1, 9];
        assert_eq!(decode(raw(&f)), Err(DecodeError::Invalid("offsets-order")));
    }

    #[test]
    fn 区切りの数が文字列の数と合わなければ拒む() {
        let mut f = fixture();
        f.offsets.pop();
        assert_eq!(decode(raw(&f)), Err(DecodeError::Invalid("offsets-length")));
    }

    #[test]
    fn 字形が_1_つだけで_33_バイトの文字列でも上限のエラーにする() {
        let mut f = fixture();
        f.glyphs.truncate(layout::GLYPH_FIELDS);
        f.pages[page::GLYPH_COUNT] = 1;
        f.fonts.clear();
        f.strings = vec![b'a'; 33];
        f.offsets = vec![0, 33];
        assert_eq!(
            decode(raw(&f)),
            Err(DecodeError::Limit(LimitItem::GlyphText, 8))
        );
    }

    #[test]
    fn 区切りの末尾がバイト列の長さと合わなければ拒む() {
        let mut f = fixture();
        f.strings.extend_from_slice(&[b'x'; 10]);
        assert_eq!(decode(raw(&f)), Err(DecodeError::Invalid("offsets-end")));
    }

    #[test]
    fn 字形の文字列が_32_バイトを超えたら上限のエラーにする() {
        let mut f = fixture();
        f.strings = [vec![b'a'; 33], b"bCMMI10".to_vec()].concat();
        f.offsets = vec![0, 33, 34, 40];
        assert_eq!(
            decode(raw(&f)),
            Err(DecodeError::Limit(LimitItem::GlyphText, 8))
        );
    }

    #[test]
    fn フォント名が_128_バイトを超えたら上限のエラーにする() {
        let mut f = fixture();
        f.strings = [b"ab".to_vec(), vec![b'F'; 129]].concat();
        f.offsets = vec![0, 1, 2, 131];
        assert_eq!(
            decode(raw(&f)),
            Err(DecodeError::Limit(LimitItem::FontName, 128))
        );
    }

    #[test]
    fn ページ数が上限を超えたら上限のエラーにする() {
        let mut f = fixture();
        f.pages = vec![0; layout::PAGE_FIELDS * (limits::MAX_PAGES + 1)];
        assert_eq!(
            decode(raw(&f)),
            Err(DecodeError::Limit(LimitItem::Pages, 500))
        );
    }

    #[test]
    fn font_の_id_が位置と違えば拒む() {
        let mut f = fixture();
        f.fonts[0] = 5;
        assert_eq!(decode(raw(&f)), Err(DecodeError::Invalid("font-id")));
    }

    #[test]
    fn 範囲外の_math_class_を拒む() {
        let mut f = fixture();
        f.fonts[2] = 8;
        assert_eq!(
            decode(raw(&f)),
            Err(DecodeError::Invalid("font-math-class"))
        );
    }
}
