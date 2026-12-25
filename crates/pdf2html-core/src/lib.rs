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
//! | 1a | [`math::unify::unify`]（数式のフォントの字形の文字列をそろえる） | 7 章「数式の字形の見分け方」 | 数式 |
//! | 2 | [`lines::body_font_size`] | 7 章「本文のフォントサイズ」 | コアの文字の流れ |
//! | 3 | [`lines::build_page_lines`]（ページごと） | 7 章「段組みと読み順の復元」の 1、2 | コアの文字の流れ |
//! | 4 | [`layout::layout_page`]（ページごと） | 同 3〜5 | コアの文字の流れ |
//! | 5 | [`order::reading_order`] | 同 5、6 | コアの文字の流れ |
//! | 6 | [`figures::find_figures`]、[`tables::find_tables`] | 同 7、7 章「図の範囲」「表の範囲」 | 図・表・参考文献 |
//! | 7 | [`figures::remove_region_glyphs`] | 同 7 | 図・表・参考文献 |
//! | 8 | [`tables::build_table`]（図と表は段落より先に Document に入れる。キャプションと表のセルのインライン数式も、ここで 11 の関数で組み立てる） | 7 章「HTML の表にする条件」 | 図・表・参考文献 |
//! | 9 | [`paragraph::group_blocks`]（中で [`math::find_display`]） | 同 8、9、7 章「別行数式とインライン数式」 | コアの文字の流れ、数式 |
//! | 9a | [`contents::remove`]（刷られた目次を除く） | 7 章「刷られた目次」 | コアの文字の流れ |
//! | 10 | [`headings::join_wrapped`]、[`headings::detect`]、[`headings::front_matter`]、[`headings::assign_ids`] | 7 章「目次と見出し」 | コアの文字の流れ |
//! | 10a | [`refs::find_references`]（参考文献の節の行を項目に分ける。項目の本文も 11 の関数で組み立てる。見出しと最後の項目の間の図と表は、見出しの直前の節の末尾に移す） | 7 章「参考文献の一覧」 | 図・表・参考文献 |
//! | 11 | [`math::find_inline`]、[`math::assemble`]、[`paragraph::inlines`]（段落ごと） | 7 章「数式の TeX 化」、「段組みと読み順の復元」の 10 | 数式、コアの文字の流れ |
//! | 11a | [`math::find_marks`]（段落ごと。右肩の記号を [`paragraph::inlines`] に渡す） | 7 章「右肩の記号とリンク」 | コアの文字の流れ |
//! | 11b | [`qed::ends_with_proof_box`]（段落ごと。線で描いた証明の終わりの □ を、段落の終わりの文字にする） | 7 章「段組みと読み順の復元」の 11 | コアの文字の流れ |
//! | 12 | [`notes::link`]、[`refs::link`] | 7 章「脚注」「参考文献と相互参照のリンク」 | コアの文字の流れ、図・表・参考文献 |
//! | 13 | [`authors::grid`]、[`html::render_authors`]、[`html::render_document`]、[`output::build`] | 5 章「変換の出力」「HTML のエスケープと許可するタグ」 | 土台 |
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

pub mod authors;
pub mod contents;
pub mod figures;
pub mod headings;
pub mod html;
pub mod layout;
pub mod limits;
pub mod lines;
pub mod math;
pub mod notes;
pub mod order;
pub mod output;
pub mod paragraph;
pub mod qed;
pub mod refs;
pub mod tables;
pub mod thresholds;
pub mod types;
pub mod validate;

#[cfg(test)]
pub(crate) mod test_flow;
#[cfg(test)]
pub(crate) mod test_support;

pub use output::ConvertOutput;
pub use types::Input;

use types::{
    Block, Document, DraftBlock, ExcludedCounts, FigureItem, FigureKind, Footnote, Heading, IdKind,
    Inline, MathItem, Reference, Region, Section, TableCell, TableContent, TableItem, TableRow,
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
    let input = &*math::unify::unify(input);
    let body_size = lines::body_font_size(input);

    let mut pages = Vec::with_capacity(input.pages.len());
    for page in 0..input.pages.len() {
        let (page_lines, outside) = lines::build_page_lines(input, page);
        pages.push(layout::layout_page(
            input, page, page_lines, outside, body_size,
        ));
    }
    let mut order = order::reading_order(input, pages);

    let figure_regions = figures::find_figures(input, &order, body_size);
    let table_regions = tables::find_tables(input, &order, &figure_regions, body_size);
    let mut all_regions: Vec<Region> = figure_regions.clone();
    all_regions.extend(table_regions.iter().cloned());
    let removed = figures::remove_region_glyphs(input, &mut order, &all_regions);
    let (removed_figures, removed_tables) =
        removed.split_at(figure_regions.len().min(removed.len()));

    // 行末のハイフンを残すかを決めるため、図と表の字形を外したあとの本文から、行の途中のハイフンを含む語を集める。
    let words = paragraph::hyphenated_words(input, &order);
    let mut b = Builder {
        input,
        body_size,
        words,
        doc: Document {
            title: Vec::new(),
            authors: Vec::new(),
            title_notes: Vec::new(),
            abstract_blocks: Vec::new(),
            sections: Vec::new(),
            math: Vec::new(),
            figures: Vec::new(),
            tables: Vec::new(),
            references: Vec::new(),
            footnotes: Vec::new(),
            glyph_count: input.glyphs.len() as u64,
            excluded: ExcludedCounts {
                skipped_by_extractor: input
                    .pages
                    .iter()
                    .map(|p| u64::from(p.skipped))
                    .fold(0u64, u64::saturating_add),
                outside_page: order.outside.len() as u64,
                furniture: order.furniture.len() as u64,
                contents: 0,
                in_regions: removed_figures
                    .iter()
                    .copied()
                    .fold(0u64, u64::saturating_add),
            },
        },
    };

    // 図と表を Document に入れ、DraftBlock の位置から Block に写す表を作る。
    let mut figure_block = Vec::with_capacity(figure_regions.len());
    for region in &figure_regions {
        figure_block.push(b.push_figure(FigureKind::Figure, IdKind::Figure, region));
    }
    let mut table_block = Vec::with_capacity(table_regions.len());
    // HTML の表ごとの、セルの行のフォントサイズ。字の大きさ（ConvertOutput の font_sizes）を決めるのに使う。
    let mut table_sizes: Vec<i32> = Vec::new();
    for (k, region) in table_regions.iter().enumerate() {
        let block = match tables::build_table(input, region, body_size) {
            TableContent::Cells {
                columns,
                compact,
                thin_frame,
                rows,
            } => {
                let cell_lines: Vec<&types::Line> = rows
                    .iter()
                    .flat_map(|row| row.cells.iter())
                    .flat_map(|cell| cell.group.lines.iter())
                    .collect();
                table_sizes.extend(lines::dominant_line_size(&cell_lines));
                b.push_table(region, columns, (compact, thin_frame), rows)
            }
            TableContent::Image => {
                // 画像にする表の範囲の字形だけを、除いた字形として数える（設計書 5 章「コアの型」）。
                let n = removed_tables.get(k).copied().unwrap_or(0);
                b.doc.excluded.in_regions = b.doc.excluded.in_regions.saturating_add(n);
                b.push_figure(FigureKind::TableImage, IdKind::Table, region)
            }
        };
        table_block.push(block);
    }

    let drafts = paragraph::group_blocks(input, &order, &figure_regions, &table_regions, body_size);
    let (drafts, contents_glyphs) = contents::remove(input, drafts, body_size);
    b.doc.excluded.contents = contents_glyphs;
    let drafts = headings::join_wrapped(input, drafts, body_size);
    let headings_found = headings::detect(input, &drafts, body_size);
    let front = headings::front_matter(input, &drafts, &headings_found, body_size);

    // 題名、著者、概要に選んだブロックは、見出しにも本文の節にも出さない（FrontMatter の約束）。
    let in_front = |i: usize| {
        front.title.contains(&i)
            || front.abstract_heading == Some(i)
            || front.authors.contains(&i)
            || front.abstract_blocks.contains(&i)
            || front.above_title.contains(&i)
    };
    let body_headings: Vec<(usize, &types::HeadingInfo)> = headings_found
        .iter()
        .enumerate()
        .filter(|(i, _)| !in_front(*i) && matches!(drafts.get(*i), Some(DraftBlock::Lines(_))))
        .filter_map(|(i, h)| h.as_ref().map(|h| (i, h)))
        .collect();
    let refs: Vec<&types::HeadingInfo> = body_headings.iter().map(|(_, h)| *h).collect();
    let ids = headings::assign_ids(&refs);
    // 参考文献の節の段落の候補は、行の位置で項目に分けるので、段落にせずに項目にする。
    let references = refs::find_references(input, &drafts, &body_headings);

    // 題名より上のブロックは、行をつないで記号のない 1 つの題名の脚注にする（設計書 7 章「題名、著者、概要」）。
    // 中央にそろえた複数行の注は、最後の行が字下げの条件で別のブロックに分かれるため、ブロックごとの注にしない。
    let above_lines: Vec<types::Line> = front
        .above_title
        .iter()
        .filter_map(|&i| match drafts.get(i) {
            Some(DraftBlock::Lines(g)) => Some(g.lines.iter().cloned()),
            _ => None,
        })
        .flatten()
        .collect();
    if !above_lines.is_empty() {
        let k = b.push_footnote(&types::FootnoteDraft {
            label: Vec::new(),
            group: types::LineGroup {
                page: 0,
                lines: above_lines,
            },
        });
        b.doc.title_notes.push(k);
    }

    let mut current = Section {
        heading: None,
        blocks: Vec::new(),
    };
    // 題名と著者の、直前に足した行。ブロックをまたいでも、行末で分けた語のハイフンをつなぐため（設計書 7 章「題名、著者、概要」）。
    let mut title_last: Option<&types::Line> = None;
    let mut authors_last: Option<&types::Line> = None;
    for (i, draft) in drafts.iter().enumerate() {
        if front.title.contains(&i) || front.authors.contains(&i) {
            if let DraftBlock::Lines(g) = draft {
                let (text, last, block_sep) = if front.title.contains(&i) {
                    (&mut b.doc.title, &mut title_last, &b" "[..])
                } else {
                    (&mut b.doc.authors, &mut authors_last, &b", "[..])
                };
                for (k, line) in g.lines.iter().enumerate() {
                    let sep = if k == 0 { block_sep } else { &b" "[..] };
                    paragraph::push_line_text(input, text, *last, line, &b.words, sep);
                    *last = Some(line);
                }
            }
            continue;
        }
        if front.abstract_heading == Some(i) || front.above_title.contains(&i) {
            continue;
        }
        let is_abstract = front.abstract_blocks.contains(&i);
        // body_headings は FrontMatter のブロックを含まないので、概要のブロックは見出しにならない。
        if let Some(k) = body_headings.iter().position(|(j, _)| *j == i) {
            let (Some((_, h)), Some(id)) = (body_headings.get(k), ids.get(k)) else {
                continue;
            };
            // 参考文献の項目の間に来た図と表は、参考文献の見出しの直前の節の末尾に置く（設計書 7 章「参考文献の一覧」）。
            if let Some(rs) = &references
                && rs.heading == i
            {
                for &f in &rs.floats {
                    let block = match drafts.get(f) {
                        Some(DraftBlock::Figure(k)) => figure_block.get(*k),
                        Some(DraftBlock::Table(k)) => table_block.get(*k),
                        _ => None,
                    };
                    if let Some(block) = block {
                        current.blocks.push(block.clone());
                    }
                }
            }
            let finished = core::mem::replace(
                &mut current,
                Section {
                    heading: Some(Heading {
                        level: h.level,
                        number: h.number.clone(),
                        text: h.text.clone(),
                        id: id.clone(),
                    }),
                    blocks: Vec::new(),
                },
            );
            if finished.heading.is_some() || !finished.blocks.is_empty() {
                b.doc.sections.push(finished);
            }
            continue;
        }
        if let Some(rs) = &references
            && (rs.blocks.binary_search(&i).is_ok() || rs.floats.binary_search(&i).is_ok())
        {
            if rs.blocks.first() == Some(&i) {
                let block = b.push_references(&rs.items);
                current.blocks.push(block);
            }
            continue;
        }
        // 続く脚注は 1 つの囲みにまとめる（設計書 7 章「題名の脚注と本文の脚注」）。題名の脚注は notes::link が外す。
        if let DraftBlock::Footnote(f) = draft {
            let k = b.push_footnote(f);
            let follows = i > 0 && matches!(drafts.get(i - 1), Some(DraftBlock::Footnote(_)));
            match current.blocks.last_mut() {
                Some(Block::Footnotes(v)) if follows => v.push(k),
                _ => current.blocks.push(Block::Footnotes(vec![k])),
            }
            continue;
        }
        let block = match draft {
            DraftBlock::Lines(g) => {
                let mut content = b.inline_content(g);
                // 線で描いた証明の終わりの □ は字形がないので、段落の終わりに文字として足す（設計書 7 章「段組みと読み順の復元」の 11）。
                if qed::ends_with_proof_box(input, g) {
                    content.push(Inline::Text {
                        text: " □".as_bytes().to_vec(),
                        bold: false,
                        italic: false,
                        mono: false,
                    });
                }
                Block::Paragraph(content)
            }
            DraftBlock::Footnote(_) => continue,
            DraftBlock::DisplayMath(span) => b.push_display_math(span),
            DraftBlock::Figure(k) => match figure_block.get(*k) {
                Some(block) => block.clone(),
                None => continue,
            },
            DraftBlock::Table(k) => match table_block.get(*k) {
                Some(block) => block.clone(),
                None => continue,
            },
        };
        if is_abstract {
            b.doc.abstract_blocks.push(block);
        } else {
            current.blocks.push(block);
        }
    }
    if current.heading.is_some() || !current.blocks.is_empty() {
        b.doc.sections.push(current);
    }

    let mut doc = b.doc;
    notes::link(&mut doc, !front.title.is_empty());
    refs::link(&mut doc);

    // 著者の欄の格子を本文の HTML の先頭に置く（設計書 7 章「題名、著者、概要」の著者の格子）。
    let author_lines: Vec<&types::Line> = front
        .authors
        .iter()
        .filter_map(|&i| match drafts.get(i) {
            Some(DraftBlock::Lines(g)) => Some(g.lines.iter()),
            _ => None,
        })
        .flatten()
        .collect();
    let mut html = html::render_authors(&authors::grid(input, &author_lines));
    html.extend(html::render_document(&doc));
    let caption_lines: Vec<&types::Line> =
        all_regions.iter().flat_map(|r| r.caption.iter()).collect();
    let font_sizes = output::FontSizes {
        body: body_size,
        caption: lines::dominant_line_size(&caption_lines),
        table: tables::common_size(&table_sizes),
    };
    output::build(&doc, html, font_sizes)
}

/// [`convert`] が Document を組み立てる途中の状態。数式を足すたびに `doc.math` と除いた字形の数を一緒に直す。
struct Builder<'a> {
    input: &'a Input,
    body_size: i32,
    /// 行の途中にハイフンを含んで現れた語（[`paragraph::hyphenated_words`]）。
    words: paragraph::HyphenWords,
    doc: Document,
}

impl Builder<'_> {
    /// 行の列のインライン数式を TeX にし、[`Inline`] の列にする（段落、表のセル、キャプションで使う）。
    fn inline_content(&mut self, group: &types::LineGroup) -> Vec<Inline> {
        let spans = math::find_inline(self.input, group, self.body_size);
        let mut placed = Vec::with_capacity(spans.len());
        for span in spans {
            placed.push(self.push_math(span, false));
        }
        let refs: Vec<(usize, &types::MathSpan)> = placed
            .iter()
            .filter_map(|&k| self.doc.math.get(k).map(|m| (k, &m.span)))
            .collect();
        let marks = math::find_marks(self.input, group, self.body_size);
        paragraph::inlines(self.input, group, &refs, &marks, &self.words)
    }

    /// 表のセルの中身。2 行以上のセル（折り返した見出しをまとめたセル）は、行ごとに組み立てて改行（`\n`）でつなぐ。
    /// viewer はセルの改行をそのまま改行として表示する（設計書 7 章「HTML の表にする条件」の 5）。
    fn cell_content(&mut self, group: &types::LineGroup) -> Vec<Inline> {
        if group.lines.len() < 2 {
            return self.inline_content(group);
        }
        let mut out = Vec::new();
        for (k, line) in group.lines.iter().enumerate() {
            if k > 0 {
                out.push(Inline::Text {
                    text: b"\n".to_vec(),
                    bold: false,
                    italic: false,
                    mono: false,
                });
            }
            let one = types::LineGroup {
                page: group.page,
                lines: vec![line.clone()],
            };
            out.extend(self.inline_content(&one));
        }
        out
    }

    /// 脚注を `doc.footnotes` に足し、その位置を返す。ID は [`notes::link`] が付け直す。
    fn push_footnote(&mut self, draft: &types::FootnoteDraft) -> usize {
        let body = self.inline_content(&draft.group);
        let index = self.doc.footnotes.len();
        self.doc.footnotes.push(Footnote {
            id: types::Id::numbered(IdKind::Footnote, b"", index + 1),
            label: draft.label.clone(),
            page: draft.group.page,
            body,
        });
        index
    }

    /// 数式を組み立てて `doc.math` に足し、その位置を返す。組み立てに失敗した数式の字形は除いた字形に数える。
    fn push_math(&mut self, span: types::MathSpan, display: bool) -> usize {
        let index = self.doc.math.len();
        let tex = math::assemble(self.input, &span, display, self.body_size).ok();
        if tex.is_none() {
            self.doc.excluded.in_regions = self
                .doc
                .excluded
                .in_regions
                .saturating_add(span.glyphs.len() as u64);
        }
        let id = if display {
            span.number
                .as_ref()
                .and_then(|n| number_id(IdKind::Equation, n))
        } else {
            None
        };
        self.doc.math.push(MathItem {
            display,
            tex,
            span,
            id,
        });
        index
    }

    fn push_display_math(&mut self, span: &types::MathSpan) -> Block {
        Block::DisplayMath(self.push_math(span.clone(), true))
    }

    fn caption(&mut self, region: &Region) -> (Vec<Inline>, Vec<u8>) {
        let group = types::LineGroup {
            page: region.page,
            lines: region.caption.clone(),
        };
        let text = paragraph::group_text_joined(self.input, &group, &self.words);
        (self.inline_content(&group), text)
    }

    fn push_figure(&mut self, kind: FigureKind, id_kind: IdKind, region: &Region) -> Block {
        let (caption, alt) = self.caption(region);
        let index = self.doc.figures.len();
        self.doc.figures.push(FigureItem {
            kind,
            id: region.number.as_ref().and_then(|n| number_id(id_kind, n)),
            caption,
            alt,
            region: region.clone(),
        });
        Block::Figure(index)
    }

    fn push_references(&mut self, items: &[refs::RefDraft]) -> Block {
        let mut indices = Vec::with_capacity(items.len());
        for item in items {
            let body = self.inline_content(&item.group);
            indices.push(self.doc.references.len());
            self.doc.references.push(Reference {
                id: item.id.clone(),
                label: item.label.clone(),
                label_generated: false,
                body,
            });
        }
        // ラベルのない形式の一覧には、項目の文からそろった形のラベルを付ける（設計書 7 章「参考文献の一覧」）。
        // 項目の文が要るので、本文を組み立てた後に付ける。
        if let Some(added) = indices
            .first()
            .and_then(|&start| self.doc.references.get_mut(start..))
        {
            refs::label_unlabeled(added);
        }
        Block::References(indices)
    }

    fn push_table(
        &mut self,
        region: &Region,
        columns: u32,
        (compact, thin_frame): (bool, bool),
        rows: Vec<types::DraftTableRow>,
    ) -> Block {
        let (caption, _) = self.caption(region);
        let mut out_rows = Vec::with_capacity(rows.len());
        for row in rows {
            let mut cells = Vec::with_capacity(row.cells.len());
            for cell in row.cells {
                cells.push(TableCell {
                    colspan: cell.colspan,
                    rowspan: cell.rowspan,
                    align: cell.align,
                    rules: cell.rules,
                    content: self.cell_content(&cell.group),
                });
            }
            out_rows.push(TableRow {
                header: row.header,
                rule_above: row.rule_above,
                heavy_rule_above: row.heavy_rule_above,
                cells,
            });
        }
        let index = self.doc.tables.len();
        self.doc.tables.push(TableItem {
            id: region
                .number
                .as_ref()
                .and_then(|n| number_id(IdKind::Table, n)),
            caption,
            caption_below: tables::caption_below(region),
            columns,
            compact,
            thin_frame,
            rows: out_rows,
        });
        Block::Table(index)
    }
}

/// 図、表、数式の番号から ID を作る（設計書 7 章「図、表、数式、節への参照」）。
/// 英小文字にし、`.` を `-` にする。英数字と `.` の外の文字を含めば `None`。
/// 重なったときの `--2` の付け方（[`types::Id::with_suffix`]）は、[`refs::link`] が文書の中のブロックの順で決める。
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::{arbitrary_input, one_page_input, push_glyph};
    use crate::types::PT;
    use proptest::prelude::*;

    #[test]
    fn 見出しも題名もない_1_行の文書は段落_1_つの節にする() {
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

    /// 1 ページ目に序論と参考文献の始め（[1]、[2]）、2 ページ目の上に図、その下に参考文献の続き（[3]〜[8]）を置く。
    /// `appendix` なら、[8] の後ろにもう 1 つの図と付録の見出しと段落を置く。
    fn float_after_references_input(appendix: bool) -> Input {
        use crate::test_flow::{BOLD, Doc, REGULAR};
        let mut d = Doc::new();
        d.page(595, 842);
        d.styled("A Made Up Paper Title", 72 * PT, 130 * PT, 20 * PT, REGULAR);
        d.styled("1 Introduction", 72 * PT, 170 * PT, 14 * PT, BOLD);
        for k in 0..12 {
            d.text(
                "Body words written for this test fill the line here.",
                72,
                190 + k * 12,
            );
        }
        d.styled("References", 72 * PT, 600 * PT, 14 * PT, BOLD);
        d.text("[1] A. Author. A made-up title. 2018.", 72, 614);
        d.text("[2] B. Writer. Another made-up title. 2019.", 72, 628);
        d.page(595, 842);
        d.image(72, 120, 300, 150);
        d.text("Figure 1. A caption placed below the image.", 72, 285);
        for k in 3..=8 {
            d.text(
                &format!("[{k}] C. Writer{k}. A made-up title number {k}. 2020."),
                72,
                340 + (k - 3) * 14,
            );
        }
        if appendix {
            d.image(72, 460, 300, 100);
            d.text("Figure 2. A caption for the appendix image.", 72, 575);
            d.styled("A Appendix", 72 * PT, 680 * PT, 14 * PT, BOLD);
            d.text(
                "Appendix words written for this test fill the line.",
                72,
                700,
            );
        }
        d.build()
    }

    #[test]
    fn 参考文献の項目の間に来た図は参考文献の見出しの前に出す() {
        let out = convert(&float_after_references_input(false)).expect("変換できる");
        let html = String::from_utf8(out.html).expect("UTF-8");
        let figure = html.find("<figure").expect("図");
        let references = html.find("References").expect("参考文献の見出し");
        assert!(figure < references, "{html}");
        assert_eq!(html.matches("<li").count(), 8, "{html}");
    }

    #[test]
    fn 参考文献の最後の項目より後ろの図は参考文献の一覧の後ろに残す() {
        let out = convert(&float_after_references_input(true)).expect("変換できる");
        let html = String::from_utf8(out.html).expect("UTF-8");
        let references = html.find("References").expect("参考文献の見出し");
        let list_end = html.find("</ol>").expect("参考文献の一覧");
        let figures: Vec<usize> = html.match_indices("<figure").map(|(i, _)| i).collect();
        assert_eq!(figures.len(), 2, "{html}");
        assert!(figures[0] < references, "{html}");
        assert!(list_end < figures[1], "{html}");
        let appendix = html.find("Appendix</h").expect("付録の見出し");
        assert!(figures[1] < appendix, "{html}");
    }

    #[test]
    fn 題名より上の注は見出しにも目次にもせず記号のない_1_つの題名の脚注にする() {
        use crate::test_flow::{BOLD, Doc, REGULAR};
        let mut d = Doc::new();
        d.page(595, 842);
        // Attention Is All You Need の許諾の文のように、本文より大きい 12 pt の 3 行を題名の上に置く。
        for (r, (x, s)) in [
            (120, "Permission is hereby granted to reproduce the tables"),
            (120, "and figures in this paper for use in journalistic or"),
            (260, "scholarly works."),
        ]
        .into_iter()
        .enumerate()
        {
            d.styled(s, x * PT, (80 + 14 * r as i32) * PT, 12 * PT, REGULAR);
        }
        d.styled(
            "A Made Up Paper Title",
            150 * PT,
            160 * PT,
            17 * PT,
            REGULAR,
        );
        d.text("Alice Example", 250, 190);
        d.styled("1 Introduction", 72 * PT, 240 * PT, 12 * PT, BOLD);
        for k in 0..6 {
            d.text(
                "Body words written for this test fill the line here.",
                72,
                260 + k * 12,
            );
        }
        let out = convert(&d.build()).expect("変換できる");
        let html = String::from_utf8(out.html).expect("UTF-8");
        assert_eq!(
            out.toc.first().map(|t| t.text.as_slice()),
            Some(&b"Introduction"[..]),
            "{html}"
        );
        assert_eq!(html.matches("<h").count(), 1, "{html}");
        let notes_end = html.find("</div>").expect("題名の脚注の欄");
        assert!(html.starts_with("<div class=\"title-notes\">"), "{html}");
        assert_eq!(
            html[..notes_end].matches("<p class=\"footnote\"").count(),
            1,
            "{html}"
        );
        assert!(
            html[..notes_end].contains(
                "Permission is hereby granted to reproduce the tables and figures in this paper for use in journalistic or scholarly works.</p>"
            ),
            "{html}"
        );
        assert!(!html[..notes_end].contains("footnote-mark"), "{html}");
    }

    proptest! {
        // 設計書 14 章「安全性」：どんな入力でも panic しない。
        #[test]
        fn どんな入力でも_panic_しない(input in arbitrary_input()) {
            let _ = convert(&input);
        }

        // 設計書 14 章「安全性」：Rule、PathBox、画像を含むどんな入力でも panic しない。
        #[test]
        fn rule_と_pathbox_と画像を含むどんな入力でも_panic_しない(input in crate::test_flow::arbitrary_input_with_rects()) {
            let _ = convert(&input);
        }
    }
}
