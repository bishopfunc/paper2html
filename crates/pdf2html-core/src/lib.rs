//! pdf2html のコア。字形の列から行、ブロック、読み順を決め、HTML と TeX を組み立てる（ADR-0002、設計書 4〜7 章）。
//!
//! 公開の入口は [`convert`] だけで、wasm-bindgen にも JavaScript にも依存しない。
//!
//! # 変換の流れとモジュールの担当
//!
//! [`convert`] が次の順に各モジュールの関数を呼ぶ。
//! 各関数の引数、戻り値、守る約束は、その関数の doc コメントに書く。
//! 担当は自分のモジュールの中身だけを書き換え、関数の形（引数と戻り値の型）を変えるときは、
//! この流れと [`types`] を同じ PR で直す。
//!
//! | 順 | 関数 | 設計書 | 担当 |
//! |---|---|---|---|
//! | 1 | [`validate::validate`] | 6 章「viewer とコア」 | 土台 |
//! | 2 | [`lines::body_font_size`] | 7 章「本文のフォントサイズ」 | コアの文字の流れ |
//! | 3 | [`lines::build_page_lines`]（ページごと） | 7 章「段組みと読み順の復元」の 1、2 | コアの文字の流れ |
//! | 4 | [`layout::layout_page`]（ページごと） | 同 3〜5 | コアの文字の流れ |
//! | 5 | [`order::reading_order`] | 同 5、6 | コアの文字の流れ |
//! | 6 | [`figures::find_figures`]、[`tables::find_tables`] | 同 7、7 章「図の範囲」「表の範囲」 | 図・表・参考文献 |
//! | 7 | [`figures::remove_region_glyphs`] | 同 7 | 図・表・参考文献 |
//! | 8 | [`paragraph::group_blocks`]（中で [`math::find_display`]） | 同 8、9、7 章「別行数式とインライン数式」 | コアの文字の流れ、数式 |
//! | 9 | [`headings::detect`]、[`headings::front_matter`] | 7 章「目次と見出し」 | コアの文字の流れ |
//! | 10 | [`math::find_inline`]、[`math::assemble`]、[`paragraph::inlines`] | 7 章「数式の TeX 化」、「段組みと読み順の復元」の 10 | 数式、コアの文字の流れ |
//! | 11 | [`tables::build_table`] | 7 章「HTML の表にする条件」 | 図・表・参考文献 |
//! | 12 | [`refs::link`] | 7 章「参考文献と相互参照のリンク」 | 図・表・参考文献 |
//! | 13 | [`html::render_document`]、[`output::build`] | 5 章「変換の出力」「HTML のエスケープと許可するタグ」 | 土台 |
//!
//! しきい値は [`thresholds`]、上限は [`limits`] に集める（設計書 4 章「コアの書き方」）。
//!
//! # 書き方
//!
//! - panic しない。上限を超えた入力と範囲外の値は [`ConvertError`] で返す（設計書 13 章）。
//! - エラーの値と panic の文言に、PDF から来た文字列を入れない（docs/dev/security.md「秘密情報」）。
//! - 証明の対象の小さなモジュール（[`html`]、[`math::check_tex`]、[`order::glyph_partition`]）は、
//!   Aeneas が扱える書き方にする（設計書 4 章「コアの書き方」、15 章 U14）。
//!   ほかのモジュールは普通の safe Rust で書いてよい。

pub mod figures;
pub mod headings;
pub mod html;
pub mod layout;
pub mod limits;
pub mod lines;
pub mod math;
pub mod order;
pub mod output;
pub mod paragraph;
pub mod refs;
pub mod tables;
pub mod thresholds;
pub mod types;
pub mod validate;

#[cfg(test)]
pub(crate) mod test_support;

pub use output::ConvertOutput;
pub use types::Input;

use types::{
    Block, Document, DraftBlock, ExcludedCounts, FigureItem, FigureKind, Heading, IdKind, Inline,
    MathItem, Region, Section, TableContent, TableItem,
};

/// 上限を超えた項目（設計書 6 章「上限」、13 章）。viewer がエラーの文言の括弧の中に出す。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LimitItem {
    /// ページ数。
    Pages,
    /// 字形の数。
    Glyphs,
    /// Rule の数。
    Rules,
    /// PathBox の数。
    Paths,
    /// 1 ページの画像の数。
    ImagesPerPage,
    /// 画像の数。
    Images,
    /// Font の数。
    Fonts,
    /// Glyph の `text` の長さ。
    GlyphText,
    /// フォント名の長さ。
    FontName,
    /// 出力の文字列のバイト数。
    Output,
}

impl LimitItem {
    /// JavaScript に渡す名前（`extension/src/shared/convert.ts` の `LimitItem` と同じ）。
    pub fn name(self) -> &'static str {
        match self {
            LimitItem::Pages => "pages",
            LimitItem::Glyphs => "glyphs",
            LimitItem::Rules => "rules",
            LimitItem::Paths => "paths",
            LimitItem::ImagesPerPage => "images-per-page",
            LimitItem::Images => "images",
            LimitItem::Fonts => "fonts",
            LimitItem::GlyphText => "glyph-text",
            LimitItem::FontName => "font-name",
            LimitItem::Output => "output",
        }
    }
}

/// 入力が仕様の外にある理由（設計書 6 章「viewer とコア」）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InvalidInput {
    /// `PageInfo::index` が列の中の位置と違う。
    PageIndex,
    /// ページの幅か高さが範囲外。
    PageSize,
    /// ページの字形、Rule、PathBox、画像の範囲が、列を順に隙間なく分けていない。
    PageSpan,
    /// 座標が範囲外。
    Coordinate,
    /// 字形の幅、高さ、深さ、フォントサイズが範囲外。
    GlyphGeometry,
    /// `font_id` が Font の列の外。
    FontId,
    /// 字形の文字列の範囲が文字列の外か、空。
    TextSpan,
    /// 文字列が正しい UTF-8 でない。
    TextUtf8,
}

impl InvalidInput {
    /// JavaScript に渡す名前（コンソールにだけ出す）。
    pub fn name(self) -> &'static str {
        match self {
            InvalidInput::PageIndex => "page-index",
            InvalidInput::PageSize => "page-size",
            InvalidInput::PageSpan => "page-span",
            InvalidInput::Coordinate => "coordinate",
            InvalidInput::GlyphGeometry => "glyph-geometry",
            InvalidInput::FontId => "font-id",
            InvalidInput::TextSpan => "text-span",
            InvalidInput::TextUtf8 => "text-utf8",
        }
    }
}

/// 変換のエラー（設計書 13 章）。PDF から来た文字列を持たない。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ConvertError {
    /// 上限を超えた（13 章「6 章『上限』で『変換しない』とした項目のどれかが上限を超える」）。
    LimitExceeded {
        /// 超えた項目。
        item: LimitItem,
        /// 上限の値。
        limit: u64,
    },
    /// 入力が仕様の外（13 章「WASM の読み込みか実行の失敗」）。
    InvalidInput(InvalidInput),
    /// 字形が 1 つもない（13 章「テキスト層がない」）。
    NoText,
}

/// 受け渡しの型を詰め替えた入力から、HTML と数式の TeX を作る（設計書 3 章、5 章「変換の出力」）。
///
/// 入力を確かめ直してから処理し、panic しない。流れはこのクレートの先頭の表のとおり。
pub fn convert(input: &Input) -> Result<ConvertOutput, ConvertError> {
    validate::validate(input)?;
    let body_size = lines::body_font_size(input);

    let mut pages = Vec::with_capacity(input.pages.len());
    for page in 0..input.pages.len() {
        let (page_lines, outside) = lines::build_page_lines(input, page);
        pages.push(layout::layout_page(input, page, page_lines, outside));
    }
    let mut order = order::reading_order(input, pages);

    let figure_regions = figures::find_figures(input, &order, body_size);
    let table_regions = tables::find_tables(input, &order, &figure_regions, body_size);
    let mut all_regions: Vec<Region> = figure_regions.clone();
    all_regions.extend(table_regions.iter().cloned());
    let in_regions = figures::remove_region_glyphs(input, &mut order, &all_regions);

    let mut excluded = ExcludedCounts {
        skipped_by_extractor: input
            .pages
            .iter()
            .map(|p| u64::from(p.skipped))
            .fold(0u64, u64::saturating_add),
        outside_page: order.outside.len() as u64,
        furniture: order.furniture.len() as u64,
        in_regions,
    };

    let drafts = paragraph::group_blocks(input, &order, &figure_regions, &table_regions, body_size);
    let headings_found = headings::detect(input, &drafts, body_size);
    let front = headings::front_matter(input, &drafts, &headings_found, body_size);

    let mut doc = Document {
        title: Vec::new(),
        authors: Vec::new(),
        abstract_blocks: Vec::new(),
        sections: Vec::new(),
        math: Vec::new(),
        figures: Vec::new(),
        tables: Vec::new(),
        references: Vec::new(),
        glyph_count: input.glyphs.len() as u64,
        excluded,
    };

    // 図と表を Document に入れ、DraftBlock の位置から Block に写す表を作る。
    let mut figure_block = Vec::with_capacity(figure_regions.len());
    for region in &figure_regions {
        let caption = caption_inlines(input, region);
        figure_block.push(Block::Figure(doc.figures.len()));
        doc.figures.push(FigureItem {
            kind: FigureKind::Figure,
            id: region
                .number
                .as_ref()
                .and_then(|n| number_id(IdKind::Figure, n)),
            alt: caption_text(input, region),
            caption,
            region: region.clone(),
        });
    }
    let mut table_block = Vec::with_capacity(table_regions.len());
    for region in &table_regions {
        let caption = caption_inlines(input, region);
        let id = region
            .number
            .as_ref()
            .and_then(|n| number_id(IdKind::Table, n));
        match tables::build_table(input, region, body_size) {
            TableContent::Cells { columns, rows } => {
                table_block.push(Block::Table(doc.tables.len()));
                doc.tables.push(TableItem {
                    id,
                    caption,
                    columns,
                    rows,
                });
            }
            TableContent::Image => {
                table_block.push(Block::Figure(doc.figures.len()));
                doc.figures.push(FigureItem {
                    kind: FigureKind::TableImage,
                    id,
                    alt: caption_text(input, region),
                    caption,
                    region: region.clone(),
                });
            }
        }
    }

    let mut ordinal = 0usize;
    let mut current = Section {
        heading: None,
        blocks: Vec::new(),
    };
    for (i, draft) in drafts.iter().enumerate() {
        if front.title == Some(i) {
            if let DraftBlock::Lines(g) = draft {
                doc.title = paragraph::group_text(input, g);
            }
            continue;
        }
        if front.authors.contains(&i) {
            if let DraftBlock::Lines(g) = draft {
                if !doc.authors.is_empty() {
                    doc.authors.extend_from_slice(b", ");
                }
                doc.authors
                    .extend_from_slice(&paragraph::group_text(input, g));
            }
            continue;
        }
        let block = match draft {
            DraftBlock::Lines(g) => {
                if let Some(Some(h)) = headings_found.get(i) {
                    ordinal += 1;
                    let text = paragraph::group_text(input, g);
                    let finished = core::mem::replace(
                        &mut current,
                        Section {
                            heading: Some(Heading {
                                level: h.level,
                                id: headings::section_id(h.number.as_deref(), None, ordinal),
                                number: h.number.clone(),
                                text,
                            }),
                            blocks: Vec::new(),
                        },
                    );
                    if finished.heading.is_some() || !finished.blocks.is_empty() {
                        doc.sections.push(finished);
                    }
                    continue;
                }
                let spans = math::find_inline(input, g, body_size);
                let mut placed = Vec::with_capacity(spans.len());
                for span in spans {
                    let index = doc.math.len();
                    let tex = math::assemble(input, &span, false, body_size).ok();
                    if tex.is_none() {
                        excluded.in_regions =
                            excluded.in_regions.saturating_add(span.glyphs.len() as u64);
                    }
                    doc.math.push(MathItem {
                        display: false,
                        tex,
                        span,
                        id: None,
                    });
                    placed.push(index);
                }
                let refs: Vec<(usize, &types::MathSpan)> = placed
                    .iter()
                    .filter_map(|&k| doc.math.get(k).map(|m| (k, &m.span)))
                    .collect();
                Block::Paragraph(paragraph::inlines(input, g, &refs))
            }
            DraftBlock::DisplayMath(span) => {
                let index = doc.math.len();
                let tex = math::assemble(input, span, true, body_size).ok();
                if tex.is_none() {
                    excluded.in_regions =
                        excluded.in_regions.saturating_add(span.glyphs.len() as u64);
                }
                doc.math.push(MathItem {
                    display: true,
                    tex,
                    id: span
                        .number
                        .as_ref()
                        .and_then(|n| number_id(IdKind::Equation, n)),
                    span: span.clone(),
                });
                Block::DisplayMath(index)
            }
            DraftBlock::Figure(k) => match figure_block.get(*k) {
                Some(b) => b.clone(),
                None => continue,
            },
            DraftBlock::Table(k) => match table_block.get(*k) {
                Some(b) => b.clone(),
                None => continue,
            },
        };
        if front.abstract_blocks.contains(&i) {
            doc.abstract_blocks.push(block);
        } else {
            current.blocks.push(block);
        }
    }
    if current.heading.is_some() || !current.blocks.is_empty() {
        doc.sections.push(current);
    }
    doc.excluded = excluded;

    refs::link(&mut doc);

    let html = html::render_document(&doc);
    output::build(&doc, html, body_size)
}

/// 図、表、数式の番号から ID を作る（設計書 7 章「図、表、数式、節への参照」）。
/// 英小文字にし、`.` を `-` にする。英数字と `.` の外の文字を含めば `None`。
/// 重なったときの `--2` の付け方は、図・表・参考文献の担当が [`refs::link`] とあわせて実装する。
pub fn number_id(kind: IdKind, number: &[u8]) -> Option<types::Id> {
    let mut rest = Vec::with_capacity(number.len());
    for &b in number {
        if b == b'.' {
            rest.push(b'-');
        } else if b.is_ascii_alphanumeric() {
            rest.push(b.to_ascii_lowercase());
        } else {
            return None;
        }
    }
    types::Id::new(kind, &rest)
}

fn caption_text(input: &Input, region: &Region) -> Vec<u8> {
    let group = types::LineGroup {
        page: region.page,
        lines: region.caption.clone(),
    };
    paragraph::group_text(input, &group)
}

fn caption_inlines(input: &Input, region: &Region) -> Vec<Inline> {
    let group = types::LineGroup {
        page: region.page,
        lines: region.caption.clone(),
    };
    paragraph::inlines(input, &group, &[])
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::{arbitrary_input, one_page_input, push_glyph};
    use crate::types::PT;
    use proptest::prelude::*;

    #[test]
    fn 仮の実装ではページごとに字形を並べた段落を出す() {
        let mut input = one_page_input();
        push_glyph(&mut input, "b", 6 * PT, 100 * PT);
        input.pages[0].glyphs.len = input.glyphs.len();
        let out = convert(&input).expect("変換できる");
        assert_eq!(
            String::from_utf8(out.html).expect("UTF-8"),
            "<section><p data-testid=\"viewer-paragraph\">ab</p></section>"
        );
        assert_eq!(out.stats.glyphs, 2);
        assert_eq!(out.stats.paragraphs, 1);
    }

    #[test]
    fn 字形のない入力は_no_text_のエラーにする() {
        let mut input = one_page_input();
        input.glyphs.clear();
        input.text.clear();
        input.pages[0].glyphs.len = 0;
        assert_eq!(convert(&input), Err(ConvertError::NoText));
    }

    #[test]
    fn 番号から_id_を作るときは小文字にして点をハイフンにする() {
        assert_eq!(
            number_id(IdKind::Figure, b"A.1").map(|i| i.as_bytes().to_vec()),
            Some(b"fig-a-1".to_vec())
        );
        assert_eq!(number_id(IdKind::Equation, b"2<"), None);
    }

    proptest! {
        // 設計書 14 章「安全性」：どんな入力でも panic しない。
        #[test]
        fn どんな入力でも_panic_しない(input in arbitrary_input()) {
            let _ = convert(&input);
        }
    }
}
