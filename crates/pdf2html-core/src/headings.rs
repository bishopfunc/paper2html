//! 見出しと節の番号、題名、著者、概要、節の ID（設計書 7 章「目次と見出し」）。
//!
//! 担当：コアの文字の流れ。
//! 今は仮の実装で、見出しも題名も見つけない。[`assign_ids`] は本実装である。

use crate::types::{DraftBlock, FrontMatter, HeadingInfo, Id, IdKind, Input};
use std::collections::BTreeSet;

/// ブロックのうち、見出しになるものを決める。
///
/// - 入力：検査済みの `input`、[`crate::paragraph::group_blocks`] の出力 `blocks`、本文のフォントサイズ。
/// - 出力：`blocks` と同じ長さの列。見出しになる [`DraftBlock::Lines`] の位置に [`HeadingInfo`] を入れ、
///   ほかは `None` にする。見出しの深さは 1〜3。`HeadingInfo::text` には番号を除いた見出しの文字列を入れる。
///
/// 設計書 7 章「見出しの候補」「見出しの深さ」で実装する（今は仮の実装）。
pub fn detect(_input: &Input, blocks: &[DraftBlock], _body_size: i32) -> Vec<Option<HeadingInfo>> {
    vec![None; blocks.len()]
}

/// 題名、著者、概要のブロックを決める。
///
/// - 入力：検査済みの `input`、`blocks`、[`detect`] の出力 `headings`、本文のフォントサイズ。
/// - 出力：`blocks` の中の位置。ここに入れたブロックは、本文の節にも見出しにも出さない（[`FrontMatter`]）。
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

/// 番号を ID の残りの部分にする。英小文字にし、`.` を `-` にする。英数字と `.` の外の文字を含めば `None`
/// （`crate::number_id` と同じ決まり）。
fn number_part(number: &[u8]) -> Option<Vec<u8>> {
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
    Some(rest)
}

/// 見出しの列に、節の ID を出てきた順に付ける（設計書 7 章「節の ID と目次」）。
///
/// - 番号のある見出しは番号から（`3.2` は `sec-3-2`）、名前の一覧の見出しは名前から（`sec-references`）作る。
/// - 番号も名前もない見出しと、番号か名前から ID を作れない見出しは、そういう見出しの出てきた順の番号から
///   `sec-u-1`、`sec-u-2` と作る。
/// - 同じ ID が先に出ていれば、後のものに `--2`、`--3` と続く番号を付ける。
///
/// PDF の文字列から ID を作らないため、ID の文字は `[a-z0-9-]` に限られる。
pub fn assign_ids(headings: &[&HeadingInfo]) -> Vec<Id> {
    let mut used: BTreeSet<Id> = BTreeSet::new();
    let mut unnamed = 0usize;
    let mut out = Vec::with_capacity(headings.len());
    for h in headings {
        let from_number = h
            .number
            .as_deref()
            .and_then(number_part)
            .and_then(|rest| Id::new(IdKind::Section, &rest));
        let from_name = || h.name.as_deref().and_then(|n| Id::new(IdKind::Section, n));
        let base = match from_number.or_else(from_name) {
            Some(id) => id,
            None => {
                unnamed += 1;
                Id::numbered(IdKind::Section, b"u-", unnamed)
            }
        };
        let mut id = base.clone();
        let mut n = 1usize;
        while used.contains(&id) {
            n += 1;
            id = base.with_suffix(n);
        }
        used.insert(id.clone());
        out.push(id);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn info(number: Option<&str>, name: Option<&str>) -> HeadingInfo {
        HeadingInfo {
            level: 1,
            number: number.map(|n| n.as_bytes().to_vec()),
            text: b"x".to_vec(),
            name: name.map(|n| n.as_bytes().to_vec()),
        }
    }

    fn ids(list: &[HeadingInfo]) -> Vec<String> {
        let refs: Vec<&HeadingInfo> = list.iter().collect();
        assign_ids(&refs)
            .iter()
            .map(|id| String::from_utf8(id.as_bytes().to_vec()).expect("UTF-8"))
            .collect()
    }

    #[test]
    fn 番号のある見出しの_id_は番号を小文字にして点をハイフンにする() {
        assert_eq!(
            ids(&[info(Some("3.2"), None), info(Some("A.1"), None)]),
            vec!["sec-3-2", "sec-a-1"]
        );
    }

    #[test]
    fn 名前の一覧の見出しの_id_は名前から作る() {
        assert_eq!(
            ids(&[info(None, Some("references"))]),
            vec!["sec-references"]
        );
    }

    #[test]
    fn 番号も名前もない見出しの_id_はそういう見出しの出てきた順の番号にする() {
        assert_eq!(
            ids(&[info(None, None), info(Some("1"), None), info(None, None)]),
            vec!["sec-u-1", "sec-1", "sec-u-2"]
        );
    }

    #[test]
    fn 作れない番号の見出しは番号のない見出しとして数える() {
        assert_eq!(ids(&[info(Some("1-2"), None)]), vec!["sec-u-1"]);
    }

    #[test]
    fn 同じ_id_が先に出ていれば後のものに続く番号を付ける() {
        assert_eq!(
            ids(&[
                info(Some("1"), None),
                info(Some("1"), None),
                info(Some("1"), None)
            ]),
            vec!["sec-1", "sec-1--2", "sec-1--3"]
        );
    }
}
