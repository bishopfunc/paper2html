//! コアが確かめ直す上限（設計書 6 章「上限」。値はすべて提案で、U10 で見直す）。
//!
//! 同じ値を TypeScript の `extension/src/shared/limits.ts` にも書く。
//! 値を変えるときは両方を同じ PR で直す（結合テスト `extension/test/integration/` が食い違いを見つける）。

use crate::types::Coord;

/// ページ数。
pub const MAX_PAGES: usize = 500;
/// 字形の数（全ページ）。
pub const MAX_GLYPHS: usize = 3_000_000;
/// Rule の数（全ページ）。
pub const MAX_RULES: usize = 1_000_000;
/// PathBox の数（まとめた後、全ページ）。
pub const MAX_PATHS: usize = 1_000_000;
/// 1 ページの画像の数。
pub const MAX_IMAGES_PER_PAGE: usize = 500;
/// 画像の数（全ページ）。
pub const MAX_IMAGES: usize = 5000;
/// Font の数。
pub const MAX_FONTS: usize = 1000;
/// Glyph の `text` のコードポイントの数。
pub const MAX_GLYPH_TEXT_CODEPOINTS: usize = 8;
/// Glyph の `text` のバイト数（UTF-8）。
pub const MAX_GLYPH_TEXT_BYTES: usize = 32;
/// フォント名のバイト数（UTF-8）。
pub const MAX_FONT_NAME_BYTES: usize = 128;
/// 数式の入れ子の深さ。
pub const MAX_MATH_DEPTH: usize = 16;
/// 1 つの数式の字形の数。
pub const MAX_MATH_GLYPHS: usize = 2000;
/// 1 つの数式の TeX のバイト数（UTF-8）。
pub const MAX_MATH_TEX_BYTES: usize = 64 * 1024;
/// ConvertOutput の文字列の合計のバイト数（UTF-8）。
pub const MAX_OUTPUT_BYTES: usize = 64 * 1024 * 1024;
/// 座標の絶対値の上限（1/64 pt。±2^24、約 ±26 万 pt。設計書 5 章「座標の決まり」）。
pub const MAX_COORD_ABS: Coord = 1 << 24;
