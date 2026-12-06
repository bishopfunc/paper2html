//! 脚注を題名の脚注と本文の脚注に分け、ID を付け、右肩の記号から脚注へのリンクを決める（設計書 7 章「脚注」）。
//!
//! 担当：コアの文字の流れ。

use crate::types::{Block, Document, Id, IdKind, Inline};
use std::collections::BTreeSet;

/// 脚注を仕上げる。
///
/// - 入力：見出しと段落まで組み立て、本文の脚注を [`Block::Footnotes`] にした `doc`（書き換える）、題名が決まったか `has_title`。
/// - 出力：なし。次のように `doc` を書き換える。
///   - 題名が決まった文書で、1 ページ目の脚注のうち、記号が 1 ページ目の本文と概要の段落の右肩の記号のどれとも同じでないものを、
///     本文の節から外して `doc.title_notes` の後ろに出てきた順で足す（設計書 7 章「題名の脚注と本文の脚注」）。
///     `doc.title_notes` には、題名より上のブロックの記号のない脚注が先に入っていることがある。
///     空になった [`Block::Footnotes`] は除く。
///   - 脚注の ID を、題名の脚注、本文の脚注の順（本文の脚注は概要、節のブロックの順）に `fn-1` から付け直す。
///   - 本文と概要の段落の [`Inline::FootnoteRef`] の `target` を、同じ記号の本文の脚注（同じページ、なければ次のページ）にする
///     （設計書 7 章「右肩の記号とリンク」）。
pub fn link(doc: &mut Document, has_title: bool) {
    if has_title {
        split_title_notes(doc);
    }
    assign_ids(doc);
    resolve_refs(doc);
}

/// 本文と概要の段落（[`Block::Paragraph`]）の列。
fn paragraphs(doc: &Document) -> impl Iterator<Item = &Vec<Inline>> {
    doc.abstract_blocks
        .iter()
        .chain(doc.sections.iter().flat_map(|s| s.blocks.iter()))
        .filter_map(|b| match b {
            Block::Paragraph(v) => Some(v),
            _ => None,
        })
}

fn split_title_notes(doc: &mut Document) {
    // 1 ページ目の本文と概要の段落の右肩の記号。
    let body_marks: BTreeSet<Vec<u8>> = paragraphs(doc)
        .flat_map(|v| v.iter())
        .filter_map(|i| match i {
            Inline::FootnoteRef { label, page: 0, .. } => Some(label.clone()),
            _ => None,
        })
        .collect();
    let is_title = |k: usize| {
        doc.footnotes
            .get(k)
            .is_some_and(|f| f.page == 0 && !body_marks.contains(&f.label))
    };
    let title: Vec<usize> = doc
        .sections
        .iter()
        .flat_map(|s| s.blocks.iter())
        .filter_map(|b| match b {
            Block::Footnotes(v) => Some(v),
            _ => None,
        })
        .flatten()
        .copied()
        .filter(|&k| is_title(k))
        .collect();
    if title.is_empty() {
        return;
    }
    for section in &mut doc.sections {
        for block in &mut section.blocks {
            if let Block::Footnotes(v) = block {
                v.retain(|k| !title.contains(k));
            }
        }
        section
            .blocks
            .retain(|b| !matches!(b, Block::Footnotes(v) if v.is_empty()));
    }
    // 題名の脚注だけを持っていた見出しのない節は除く（見出しのある節は、本文が空でも見出しを残す）。
    doc.sections
        .retain(|s| s.heading.is_some() || !s.blocks.is_empty());
    // 題名より上のブロックの脚注（lib.rs の convert が先に入れたもの）の後ろに足す。
    doc.title_notes.extend(title);
}

fn assign_ids(doc: &mut Document) {
    let mut order: Vec<usize> = doc.title_notes.clone();
    for block in doc.sections.iter().flat_map(|s| s.blocks.iter()) {
        if let Block::Footnotes(v) = block {
            order.extend(v.iter().copied());
        }
    }
    for (n, k) in order.into_iter().enumerate() {
        if let Some(f) = doc.footnotes.get_mut(k) {
            f.id = Id::numbered(IdKind::Footnote, b"", n + 1);
        }
    }
}

fn resolve_refs(doc: &mut Document) {
    let title: BTreeSet<usize> = doc.title_notes.iter().copied().collect();
    // （記号、ページ、ID）。本文の脚注だけ。
    let notes: Vec<(Vec<u8>, usize, Id)> = doc
        .footnotes
        .iter()
        .enumerate()
        .filter(|(k, f)| !title.contains(k) && !f.label.is_empty())
        .map(|(_, f)| (f.label.clone(), f.page, f.id.clone()))
        .collect();
    let find = |label: &[u8], page: usize| {
        let on = |p: usize| {
            notes
                .iter()
                .find(|(l, np, _)| l.as_slice() == label && *np == p)
                .map(|(_, _, id)| id.clone())
        };
        on(page).or_else(|| on(page.saturating_add(1)))
    };
    let blocks = doc
        .abstract_blocks
        .iter_mut()
        .chain(doc.sections.iter_mut().flat_map(|s| s.blocks.iter_mut()));
    for block in blocks {
        let Block::Paragraph(v) = block else {
            continue;
        };
        for inline in v {
            if let Inline::FootnoteRef {
                label,
                page,
                target,
            } = inline
            {
                *target = find(label, *page);
            }
        }
    }
}

#[cfg(test)]
mod tests;
