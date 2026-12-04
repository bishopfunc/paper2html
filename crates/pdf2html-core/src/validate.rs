//! コアの入力を確かめ直す（設計書 6 章「viewer とコア」）。
//!
//! viewer と抽出 Worker と `pdf2html-wasm` の検査を通った値でも、コアは自分の前提を確かめる。
//! コアを単体でテストし証明するとき、呼び出し側の検査を前提にできないため。
//! ここを通った [`Input`] では、ほかのモジュールは次を前提にしてよい。
//!
//! - ページ、字形、Rule、PathBox、画像、Font の数が上限（[`crate::limits`]）以下。
//! - `PageInfo::index` は列の中の位置と同じで、幅と高さは 0 より大きい。
//! - 各ページの `glyphs`、`rules`、`paths`、`images` は、それぞれの列をページの順に隙間なく分ける。
//! - 座標と寸法の絶対値は [`crate::limits::MAX_COORD_ABS`] 以下で、`w`、`h`、`depth` は 0 以上、
//!   字形の `h + depth` と `size` は 0 より大きい。
//! - `Glyph::font_id` は `Input::fonts` の中の位置。
//! - 字形の文字列は空でなく、正しい UTF-8 で、上限の長さ以下。フォント名も正しい UTF-8 で上限以下。

use crate::limits;
use crate::types::{Coord, Input, Rect, Span};
use crate::{ConvertError, InvalidInput, LimitItem};

/// 入力を確かめる。外れたら最初に見つけた理由を返す。
///
/// 字形が 1 つもなければ、ほかの検査を通ったあとで [`ConvertError::NoText`] を返す（設計書 13 章、U7）。
pub fn validate(input: &Input) -> Result<(), ConvertError> {
    check_counts(input)?;
    check_pages(input)?;
    check_glyphs(input)?;
    check_rects(input)?;
    check_fonts(input)?;
    if input.glyphs.is_empty() {
        return Err(ConvertError::NoText);
    }
    Ok(())
}

fn limit(item: LimitItem, max: usize) -> ConvertError {
    ConvertError::LimitExceeded {
        item,
        limit: max as u64,
    }
}

fn check_counts(input: &Input) -> Result<(), ConvertError> {
    if input.pages.len() > limits::MAX_PAGES {
        return Err(limit(LimitItem::Pages, limits::MAX_PAGES));
    }
    if input.glyphs.len() > limits::MAX_GLYPHS {
        return Err(limit(LimitItem::Glyphs, limits::MAX_GLYPHS));
    }
    if input.rules.len() > limits::MAX_RULES {
        return Err(limit(LimitItem::Rules, limits::MAX_RULES));
    }
    if input.paths.len() > limits::MAX_PATHS {
        return Err(limit(LimitItem::Paths, limits::MAX_PATHS));
    }
    if input.images.len() > limits::MAX_IMAGES {
        return Err(limit(LimitItem::Images, limits::MAX_IMAGES));
    }
    if input.fonts.len() > limits::MAX_FONTS {
        return Err(limit(LimitItem::Fonts, limits::MAX_FONTS));
    }
    Ok(())
}

fn coord_ok(v: Coord) -> bool {
    (-limits::MAX_COORD_ABS..=limits::MAX_COORD_ABS).contains(&v)
}

fn size_ok(v: Coord) -> bool {
    (0..=limits::MAX_COORD_ABS).contains(&v)
}

/// `spans` が長さ `total` の列を、順に隙間なく分けるか。
fn tiles(spans: &mut dyn Iterator<Item = Span>, total: usize) -> bool {
    let mut next = 0usize;
    let mut ok = true;
    for s in spans {
        if s.start != next {
            ok = false;
        }
        next = match s.start.checked_add(s.len) {
            Some(e) => e,
            None => {
                ok = false;
                next
            }
        };
    }
    ok && next == total
}

fn check_pages(input: &Input) -> Result<(), ConvertError> {
    for (i, p) in input.pages.iter().enumerate() {
        if p.index != i {
            return Err(ConvertError::InvalidInput(InvalidInput::PageIndex));
        }
        if p.width <= 0 || p.height <= 0 || !coord_ok(p.width) || !coord_ok(p.height) {
            return Err(ConvertError::InvalidInput(InvalidInput::PageSize));
        }
        if p.images.len > limits::MAX_IMAGES_PER_PAGE {
            return Err(limit(LimitItem::ImagesPerPage, limits::MAX_IMAGES_PER_PAGE));
        }
    }
    let ok = tiles(
        &mut input.pages.iter().map(|p| p.glyphs),
        input.glyphs.len(),
    ) && tiles(&mut input.pages.iter().map(|p| p.rules), input.rules.len())
        && tiles(&mut input.pages.iter().map(|p| p.paths), input.paths.len())
        && tiles(
            &mut input.pages.iter().map(|p| p.images),
            input.images.len(),
        );
    if !ok {
        return Err(ConvertError::InvalidInput(InvalidInput::PageSpan));
    }
    Ok(())
}

/// UTF-8 のコードポイントの数。正しくない UTF-8 なら `None`。
fn codepoints(bytes: &[u8]) -> Option<usize> {
    match core::str::from_utf8(bytes) {
        Ok(s) => Some(s.chars().count()),
        Err(_) => None,
    }
}

fn check_glyphs(input: &Input) -> Result<(), ConvertError> {
    for g in &input.glyphs {
        if !coord_ok(g.x) || !coord_ok(g.y) {
            return Err(ConvertError::InvalidInput(InvalidInput::Coordinate));
        }
        if !size_ok(g.w) || !size_ok(g.h) || !size_ok(g.depth) || !size_ok(g.size) {
            return Err(ConvertError::InvalidInput(InvalidInput::GlyphGeometry));
        }
        if g.size == 0 || g.h.saturating_add(g.depth) == 0 {
            return Err(ConvertError::InvalidInput(InvalidInput::GlyphGeometry));
        }
        if g.font_id >= input.fonts.len() {
            return Err(ConvertError::InvalidInput(InvalidInput::FontId));
        }
        let bytes = match input.text.get(g.text.range()) {
            Some(b) => b,
            None => return Err(ConvertError::InvalidInput(InvalidInput::TextSpan)),
        };
        if bytes.is_empty() {
            return Err(ConvertError::InvalidInput(InvalidInput::TextSpan));
        }
        // 長さの上限を先に確かめ、長い文字列を UTF-8 として読み通さない。
        // 上限の項目は「1 文字の長さ」で、利用者にはコードポイントの数（8 個）を示す。
        let too_long = bytes.len() > limits::MAX_GLYPH_TEXT_BYTES
            || match codepoints(bytes) {
                Some(c) => c > limits::MAX_GLYPH_TEXT_CODEPOINTS,
                None => return Err(ConvertError::InvalidInput(InvalidInput::TextUtf8)),
            };
        if too_long {
            return Err(limit(
                LimitItem::GlyphText,
                limits::MAX_GLYPH_TEXT_CODEPOINTS,
            ));
        }
    }
    Ok(())
}

fn rect_ok(r: &Rect) -> bool {
    coord_ok(r.x) && coord_ok(r.y) && size_ok(r.w) && size_ok(r.h)
}

fn check_rects(input: &Input) -> Result<(), ConvertError> {
    let rules_ok = input.rules.iter().all(|r| rect_ok(&r.rect));
    let paths_ok = input.paths.iter().all(|p| rect_ok(&p.rect));
    let images_ok = input
        .images
        .iter()
        .all(|i| rect_ok(&i.rect) && i.pixel_width >= 0 && i.pixel_height >= 0);
    if rules_ok && paths_ok && images_ok {
        Ok(())
    } else {
        Err(ConvertError::InvalidInput(InvalidInput::Coordinate))
    }
}

fn check_fonts(input: &Input) -> Result<(), ConvertError> {
    for f in &input.fonts {
        if f.name.len() > limits::MAX_FONT_NAME_BYTES {
            return Err(limit(LimitItem::FontName, limits::MAX_FONT_NAME_BYTES));
        }
        if core::str::from_utf8(&f.name).is_err() {
            return Err(ConvertError::InvalidInput(InvalidInput::TextUtf8));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::{one_page_input, push_glyph};

    #[test]
    fn 字形のない入力は_no_text_にする() {
        let mut input = one_page_input();
        input.glyphs.clear();
        input.text.clear();
        input.pages[0].glyphs = Span { start: 0, len: 0 };
        assert_eq!(validate(&input), Err(ConvertError::NoText));
    }

    #[test]
    fn 正しい入力は通す() {
        assert_eq!(validate(&one_page_input()), Ok(()));
    }

    #[test]
    fn 範囲外の座標を拒む() {
        let mut input = one_page_input();
        input.glyphs[0].x = limits::MAX_COORD_ABS + 1;
        assert_eq!(
            validate(&input),
            Err(ConvertError::InvalidInput(InvalidInput::Coordinate))
        );
    }

    #[test]
    fn 存在しない_font_id_を拒む() {
        let mut input = one_page_input();
        input.glyphs[0].font_id = 99;
        assert_eq!(
            validate(&input),
            Err(ConvertError::InvalidInput(InvalidInput::FontId))
        );
    }

    #[test]
    fn 高さと深さの和が_0_の字形を拒む() {
        let mut input = one_page_input();
        input.glyphs[0].h = 0;
        input.glyphs[0].depth = 0;
        assert_eq!(
            validate(&input),
            Err(ConvertError::InvalidInput(InvalidInput::GlyphGeometry))
        );
    }

    #[test]
    fn ページの字形の範囲が列を隙間なく分けなければ拒む() {
        let mut input = one_page_input();
        input.pages[0].glyphs.len = input.glyphs.len() + 1;
        assert_eq!(
            validate(&input),
            Err(ConvertError::InvalidInput(InvalidInput::PageSpan))
        );
    }

    #[test]
    fn コードポイントが_8_個を超える字形の文字列を拒む() {
        let mut input = one_page_input();
        push_glyph(&mut input, "abcdefghi", 0, 0);
        input.pages[0].glyphs.len = input.glyphs.len();
        assert_eq!(
            validate(&input),
            Err(ConvertError::LimitExceeded {
                item: LimitItem::GlyphText,
                limit: 8
            })
        );
    }

    #[test]
    fn 正しくない_utf8_の字形の文字列を拒む() {
        let mut input = one_page_input();
        let start = input.text.len();
        input.text.extend_from_slice(&[0xff, 0xfe]);
        input.glyphs[0].text = Span { start, len: 2 };
        assert_eq!(
            validate(&input),
            Err(ConvertError::InvalidInput(InvalidInput::TextUtf8))
        );
    }

    #[test]
    fn ページ数が上限を超えたら拒む() {
        let mut input = one_page_input();
        let page = input.pages[0].clone();
        for i in 1..=limits::MAX_PAGES {
            let mut p = page.clone();
            p.index = i;
            p.glyphs = Span {
                start: input.glyphs.len(),
                len: 0,
            };
            p.rules = Span { start: 0, len: 0 };
            p.paths = Span { start: 0, len: 0 };
            p.images = Span { start: 0, len: 0 };
            input.pages.push(p);
        }
        assert_eq!(
            validate(&input),
            Err(ConvertError::LimitExceeded {
                item: LimitItem::Pages,
                limit: 500
            })
        );
    }
}
