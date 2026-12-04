//! `extracted` の並べ方の定数（設計書 6 章「`extracted` の並べ方」）。
//!
//! 同じ値を `extension/src/shared/layout.ts` に書く。
//! 値を変えるときは両方を同じ PR で直す。
//! 食い違いは、結合テスト（`extension/test/integration/layout.test.ts`）が [`crate::layout_constants`] と比べて見つける。

/// PageInfo の 1 ページぶんの整数の数。
pub const PAGE_FIELDS: usize = 12;
/// PageInfo の項目の位置。
pub mod page {
    /// `index`
    pub const INDEX: usize = 0;
    /// `width`
    pub const WIDTH: usize = 1;
    /// `height`
    pub const HEIGHT: usize = 2;
    /// `skipped`
    pub const SKIPPED: usize = 3;
    /// Glyph の始まりの位置。
    pub const GLYPH_START: usize = 4;
    /// Glyph の数。
    pub const GLYPH_COUNT: usize = 5;
    /// Rule の始まりの位置。
    pub const RULE_START: usize = 6;
    /// Rule の数。
    pub const RULE_COUNT: usize = 7;
    /// PathBox の始まりの位置。
    pub const PATH_START: usize = 8;
    /// PathBox の数。
    pub const PATH_COUNT: usize = 9;
    /// ImageRef の始まりの位置。
    pub const IMAGE_START: usize = 10;
    /// ImageRef の数。
    pub const IMAGE_COUNT: usize = 11;
}

/// Glyph の 1 つぶんの整数の数（`x`、`y`、`w`、`h`、`depth`、`font_id`、`size`）。
pub const GLYPH_FIELDS: usize = 7;
/// Rule の 1 つぶんの整数の数（`x`、`y`、`w`、`h`）。
pub const RULE_FIELDS: usize = 4;
/// PathBox の 1 つぶんの整数の数（`x`、`y`、`w`、`h`）。
pub const PATH_FIELDS: usize = 4;
/// ImageRef の 1 つぶんの整数の数（`id`、`x`、`y`、`w`、`h`、`pixel_width`、`pixel_height`）。
pub const IMAGE_FIELDS: usize = 7;
/// Font の 1 つぶんの整数の数（`id`、`flags`、`math_class`）。
pub const FONT_FIELDS: usize = 3;
