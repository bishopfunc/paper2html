//! 変換の出力（設計書 5 章「変換の出力」の ConvertOutput）。
//!
//! 文字列はすべて UTF-8 の `Vec<u8>` で持ち、`pdf2html-wasm` が JavaScript の文字列に直す。
//! `title`、`authors`、`author_rows` の部分、`toc`、`alt` はエスケープしない生の文字列で、取り除く文字（[`crate::html::is_stripped`]）だけを除く。

use crate::html;
use crate::limits;
use crate::types::{AuthorCell, AuthorLine, AuthorPart, AuthorRow, Document, FigureKind, Rect};
use crate::{ConvertError, LimitItem};

/// 数式ごとの出力（設計書 5 章「変換の出力」の `math`）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MathOut {
    /// TeX。組み立てに失敗したら `None`。
    pub tex: Option<Vec<u8>>,
    /// 別行数式か。
    pub display: bool,
    /// ページの番号。
    pub page: u32,
    /// 範囲（1/64 pt）。
    pub rect: Rect,
    /// 範囲の幅（本文のフォントサイズを 1000 とした整数）。
    pub width: i32,
    /// 範囲の高さ（同上）。
    pub height: i32,
    /// 範囲の下端からベースラインまでの高さ（同上）。
    pub depth: i32,
}

/// 本文、キャプション、HTML の表のフォントサイズ（設計書 5 章「変換の出力」の `fontSizes`、ADR-0013）。単位は 1/64 pt。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FontSizes {
    /// 本文のフォントサイズ（最も多い字形のフォントサイズ）。
    pub body: i32,
    /// キャプションの行のフォントサイズ。キャプションの行がなければ `None`。
    pub caption: Option<i32>,
    /// HTML の表のセルの行のフォントサイズ。HTML の表のセルの行がなければ `None`。
    pub table: Option<i32>,
}

/// 図と、画像にする表ごとの出力（設計書 5 章「変換の出力」の `figures`）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FigureOut {
    /// 種類。
    pub kind: FigureKind,
    /// ページの番号。
    pub page: u32,
    /// 範囲（1/64 pt）。
    pub rect: Rect,
    /// 描く画素数を頭打ちにするときの元の画素数（幅、高さ）。
    pub pixel_cap: Option<(i32, i32)>,
    /// キャプションの生の文字列。
    pub alt: Vec<u8>,
}

/// 目次の項目（設計書 5 章「変換の出力」の `toc`）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TocEntry {
    /// 節の ID（`sec-` で始まる）。
    pub id: Vec<u8>,
    /// 見出しの深さ（1 か 2）。
    pub level: u8,
    /// 見出しの番号（生の文字列。なければ空）。
    pub number: Vec<u8>,
    /// 見出しの文字列（生の文字列）。
    pub text: Vec<u8>,
}

/// 変換の統計（設計書 5 章「変換の出力」の `stats`）。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Stats {
    /// 字形の数。
    pub glyphs: u64,
    /// 除いた字形の数（抽出 Worker が Glyph にしなかったものを含む）。
    pub excluded: u64,
    /// 段落の数（概要の段落を含む）。
    pub paragraphs: u64,
    /// 見出しの数。
    pub headings: u64,
    /// 別行数式の数。
    pub display_math: u64,
    /// インライン数式の数。
    pub inline_math: u64,
    /// 図と、画像にする表の数。
    pub figures: u64,
    /// HTML の表の数。
    pub tables: u64,
    /// 参考文献の項目の数。
    pub references: u64,
    /// TeX にできなかった数式の数。
    pub math_failed: u64,
}

/// コアの出力。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ConvertOutput {
    /// 本文の HTML（[`html::render_document`] の出力）。
    pub html: Vec<u8>,
    /// 題名（生の文字列）。
    pub title: Vec<u8>,
    /// 著者（生の文字列）。上部のバーに使う。
    pub authors: Vec<u8>,
    /// 著者の欄の格子（部分の文字列は生の文字列）。題名の見出しに使う。
    pub author_rows: Vec<AuthorRow>,
    /// 数式（`data-math` の番号の順）。
    pub math: Vec<MathOut>,
    /// 図と、画像にする表（`data-figure` の番号の順）。
    pub figures: Vec<FigureOut>,
    /// 目次。
    pub toc: Vec<TocEntry>,
    /// 本文、キャプション、HTML の表のフォントサイズ。
    pub font_sizes: FontSizes,
    /// 統計。
    pub stats: Stats,
}

fn em1000(v: i32, body_size: i32) -> i32 {
    let body = i64::from(body_size.max(1));
    let r = i64::from(v).saturating_mul(1000) / body;
    // 負の値を正の上限に化けさせないよう、i32 の範囲に収める。
    i32::try_from(r.clamp(i64::from(i32::MIN), i64::from(i32::MAX))).unwrap_or(0)
}

fn count(n: usize) -> u64 {
    n as u64
}

/// Document と HTML から ConvertOutput を作る。文字列の合計が上限を超えたら [`LimitItem::Output`] のエラーを返す。
pub fn build(
    doc: &Document,
    html: Vec<u8>,
    font_sizes: FontSizes,
) -> Result<ConvertOutput, ConvertError> {
    let body_size = font_sizes.body;
    let mut stats = Stats {
        glyphs: doc.glyph_count,
        excluded: doc.excluded.total(),
        figures: count(doc.figures.len()),
        tables: count(doc.tables.len()),
        references: count(doc.references.len()),
        ..Stats::default()
    };
    let mut math = Vec::with_capacity(doc.math.len());
    for m in &doc.math {
        if m.display {
            stats.display_math = stats.display_math.saturating_add(1);
        } else {
            stats.inline_math = stats.inline_math.saturating_add(1);
        }
        if m.tex.is_none() {
            stats.math_failed = stats.math_failed.saturating_add(1);
        }
        math.push(MathOut {
            tex: m.tex.clone(),
            display: m.display,
            page: u32::try_from(m.span.page).unwrap_or(u32::MAX),
            rect: m.span.rect,
            width: em1000(m.span.rect.w, body_size),
            height: em1000(m.span.rect.h, body_size),
            depth: em1000(m.span.baseline_from_bottom, body_size),
        });
    }
    let figures = doc
        .figures
        .iter()
        .map(|f| FigureOut {
            kind: f.kind,
            page: u32::try_from(f.region.page).unwrap_or(u32::MAX),
            rect: f.region.rect,
            pixel_cap: f.region.pixel_cap,
            alt: html::sanitize(&f.alt),
        })
        .collect::<Vec<_>>();
    let mut toc = Vec::new();
    for b in &doc.abstract_blocks {
        if matches!(b, crate::types::Block::Paragraph(_)) {
            stats.paragraphs = stats.paragraphs.saturating_add(1);
        }
    }
    for s in &doc.sections {
        for b in &s.blocks {
            if matches!(b, crate::types::Block::Paragraph(_)) {
                stats.paragraphs = stats.paragraphs.saturating_add(1);
            }
        }
        if let Some(h) = &s.heading {
            stats.headings = stats.headings.saturating_add(1);
            if h.level <= 2 {
                toc.push(TocEntry {
                    id: h.id.as_bytes().to_vec(),
                    level: h.level.max(1),
                    number: html::sanitize(h.number.as_deref().unwrap_or(&[])),
                    text: html::sanitize(&h.text),
                });
            }
        }
    }
    let out = ConvertOutput {
        html,
        title: html::sanitize(&doc.title),
        authors: html::sanitize(&doc.authors),
        author_rows: sanitize_rows(&doc.author_rows),
        math,
        figures,
        toc,
        font_sizes,
        stats,
    };
    if total_bytes(&out) > limits::MAX_OUTPUT_BYTES {
        return Err(ConvertError::LimitExceeded {
            item: LimitItem::Output,
            limit: limits::MAX_OUTPUT_BYTES as u64,
        });
    }
    Ok(out)
}

/// 著者の欄の格子の部分の文字列から、取り除く文字を除く。
fn sanitize_rows(rows: &[AuthorRow]) -> Vec<AuthorRow> {
    rows.iter()
        .map(|row| AuthorRow {
            cells: row
                .cells
                .iter()
                .map(|cell| AuthorCell {
                    lines: cell
                        .lines
                        .iter()
                        .map(|line| AuthorLine {
                            parts: line
                                .parts
                                .iter()
                                .map(|p| AuthorPart {
                                    text: html::sanitize(&p.text),
                                    mark: p.mark,
                                })
                                .collect(),
                            ..*line
                        })
                        .collect(),
                })
                .collect(),
        })
        .collect()
}

/// 文字列の合計のバイト数。
pub fn total_bytes(out: &ConvertOutput) -> usize {
    let mut n = out
        .html
        .len()
        .saturating_add(out.title.len())
        .saturating_add(out.authors.len());
    for row in &out.author_rows {
        for cell in &row.cells {
            for line in &cell.lines {
                for part in &line.parts {
                    n = n.saturating_add(part.text.len());
                }
            }
        }
    }
    for m in &out.math {
        n = n.saturating_add(m.tex.as_ref().map_or(0, Vec::len));
    }
    for f in &out.figures {
        n = n.saturating_add(f.alt.len());
    }
    for t in &out.toc {
        n = n
            .saturating_add(t.id.len())
            .saturating_add(t.number.len())
            .saturating_add(t.text.len());
    }
    n
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn 概要の段落も段落の数に数える() {
        use crate::types::{Block, ExcludedCounts, Inline, Section};
        let para = || {
            Block::Paragraph(vec![Inline::Text {
                text: b"a".to_vec(),
                bold: false,
                italic: false,
            }])
        };
        let doc = Document {
            title: Vec::new(),
            authors: Vec::new(),
            author_rows: Vec::new(),
            title_notes: Vec::new(),
            abstract_blocks: vec![para()],
            sections: vec![Section {
                heading: None,
                blocks: vec![para(), para()],
            }],
            math: Vec::new(),
            figures: Vec::new(),
            tables: Vec::new(),
            references: Vec::new(),
            footnotes: Vec::new(),
            glyph_count: 0,
            excluded: ExcludedCounts::default(),
        };
        assert_eq!(
            build(
                &doc,
                Vec::new(),
                FontSizes {
                    body: 640,
                    caption: None,
                    table: None
                }
            )
            .map(|o| o.stats.paragraphs),
            Ok(3)
        );
    }

    #[test]
    fn 負の値は_i32_の下限に収め正の上限にしない() {
        assert_eq!(em1000(i32::MIN, 1), i32::MIN);
        assert_eq!(em1000(-640, 640), -1000);
        assert_eq!(em1000(i32::MAX, 1), i32::MAX);
    }
}
