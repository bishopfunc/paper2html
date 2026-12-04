//! 見出しと節の番号、題名、著者、概要、節の ID（設計書 7 章「目次と見出し」）。
//!
//! 担当：コアの文字の流れ。
//! 今は仮の実装で、見出しも題名も見つけない。

use crate::types::{DraftBlock, FrontMatter, HeadingInfo, Id, IdKind, Input};

/// ブロックのうち、見出しになるものを決める。
///
/// - 入力：検査済みの `input`、[`crate::paragraph::group_blocks`] の出力 `blocks`、本文のフォントサイズ。
/// - 出力：`blocks` と同じ長さの列。見出しになる [`DraftBlock::Lines`] の位置に [`HeadingInfo`] を入れ、
///   ほかは `None` にする。見出しの深さは 1〜3。
///
/// 設計書 7 章「見出しの候補」「見出しの深さ」で実装する（今は仮の実装）。
pub fn detect(_input: &Input, blocks: &[DraftBlock], _body_size: i32) -> Vec<Option<HeadingInfo>> {
    vec![None; blocks.len()]
}

/// 題名、著者、概要のブロックを決める。
///
/// - 入力：検査済みの `input`、`blocks`、[`detect`] の出力 `headings`、本文のフォントサイズ。
/// - 出力：`blocks` の中の位置。題名、著者、概要に選んだブロックは、本文の節には出さない。
///
/// 設計書 7 章「題名、著者、概要」で実装する（今は仮の実装）。
pub fn front_matter(
    _input: &Input,
    _blocks: &[DraftBlock],
    _headings: &[Option<HeadingInfo>],
    _body_size: i32,
) -> FrontMatter {
    FrontMatter::default()
}

/// 節の ID を作る。PDF の文字列から ID を作らないため、ID の文字は `[a-z0-9-]` に限られる。
///
/// - 入力：見出しの番号（`3.2` など）か、名前の一覧の見出しの名前（`references` など。英小文字）、
///   番号も名前もない見出しの出てきた順の番号 `ordinal`（1 から）。
/// - 出力：`sec-3-2`、`sec-references`、`sec-u-1` の形の ID。番号の英大文字は小文字にし、`.` は `-` にする。
///   作れない番号（`[A-Za-z0-9.]` の外の文字を含む）なら `sec-u-<ordinal>` にする。
///
/// 同じ ID が先に出たときの `--2` の付け方（設計書 7 章「節の ID と目次」）は呼び出し側で行う。
pub fn section_id(number: Option<&[u8]>, name: Option<&[u8]>, ordinal: usize) -> Id {
    if let Some(n) = number {
        let mut rest = Vec::with_capacity(n.len());
        for &b in n {
            if b == b'.' {
                rest.push(b'-');
            } else {
                rest.push(b.to_ascii_lowercase());
            }
        }
        if let Some(id) = Id::new(IdKind::Section, &rest) {
            return id;
        }
    }
    if let Some(id) = name.and_then(|n| Id::new(IdKind::Section, n)) {
        return id;
    }
    Id::numbered(IdKind::Section, b"u-", ordinal)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn 番号のある見出しの_id_は番号の点をハイフンにする() {
        assert_eq!(section_id(Some(b"3.2"), None, 1).as_bytes(), b"sec-3-2");
        assert_eq!(section_id(Some(b"A.1"), None, 1).as_bytes(), b"sec-a-1");
    }

    #[test]
    fn 番号も名前もない見出しの_id_は出てきた順の番号にする() {
        assert_eq!(section_id(None, None, 2).as_bytes(), b"sec-u-2");
        assert_eq!(section_id(Some(b"<x>"), None, 3).as_bytes(), b"sec-u-3");
    }
}
