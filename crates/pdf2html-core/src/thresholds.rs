//! ヒューリスティックのしきい値を、分子と分母の整数の組として 1 か所に集める（設計書 4 章「コアの書き方」、7 章）。
//!
//! 値はどれも fixtures で調整する前の初期値である。
//! テストはここの定数を参照し、値を変えたら設計書 7 章の該当する文も直す。
//! 7 章のしきい値を足すときは、このファイルに足し、モジュールの中に数値を直接書かない。

use crate::types::{Coord, PT};

/// 分子と分母の組で表した比。分母は 0 より大きい。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Ratio {
    /// 分子。
    pub num: i64,
    /// 分母（0 より大きい）。
    pub den: i64,
}

impl Ratio {
    /// 比を作る。分母が 0 以下なら、定数の評価のときにコンパイルが止まる。
    pub const fn new(num: i64, den: i64) -> Ratio {
        assert!(den > 0, "分母は 0 より大きくする");
        Ratio { num, den }
    }

    /// `value × 比` を `i64` で求める（切り捨て）。座標の差に掛けても `i32` からあふれないように `i64` にする
    /// （設計書 4 章「コアの書き方」）。
    pub fn of(self, value: Coord) -> i64 {
        (i64::from(value).saturating_mul(self.num)) / self.den
    }

    /// `a ≤ b × 比` か。割り算の丸めを避けて、`a × den ≤ b × num` で比べる。
    pub fn le(self, a: i64, b: i64) -> bool {
        a.saturating_mul(self.den) <= b.saturating_mul(self.num)
    }

    /// `a ≥ b × 比` か。
    pub fn ge(self, a: i64, b: i64) -> bool {
        a.saturating_mul(self.den) >= b.saturating_mul(self.num)
    }
}

// --- 7 章「段組みと読み順の復元」 ---

/// 行を作るときの縦の重なり：背の低いほうの高さの 1/2 以上（手順 2 の 1 つめの条件）。
pub const LINE_VERTICAL_OVERLAP: Ratio = Ratio::new(1, 2);
/// 行の断片に足す横の隙間の上限：断片の基準の字形と足す字形の、フォントサイズの小さいほうの 0.8 倍（手順 2 の 2 つめの条件）。
pub const LINE_FRAGMENT_GAP: Ratio = Ratio::new(4, 5);
/// 空白を入れる字形の隙間：フォントサイズの 0.15 倍を超えたら（手順 2）。
pub const SPACE_GAP: Ratio = Ratio::new(15, 100);
/// 段の境の候補を探す範囲：ページの横幅の中央 1/3（手順 3）。
pub const COLUMN_SEARCH_CENTER: Ratio = Ratio::new(1, 3);
/// x のヒストグラムの区間の幅：1 pt（手順 3）。
pub const COLUMN_HISTOGRAM_BIN: Coord = PT;
/// 段の境の候補の最小の幅：8 pt（手順 3）。
pub const COLUMN_GAP_MIN: Coord = 8 * PT;
/// 2 段組みの左の段の本文とみなす、縦に並ぶ行の数：5 行（手順 3、提案）。
pub const LEFT_COLUMN_MIN_LINES: usize = 5;
/// 全幅の帯に入れる、続く短い行の数の上限：2 行（手順 4、提案）。
pub const FULL_WIDTH_ABSORB_LINES: usize = 2;
/// 全幅の帯に入れる行間：ページの行間の中央値の 1.5 倍以下（手順 4、提案）。
pub const FULL_WIDTH_ABSORB_SPACING: Ratio = Ratio::new(3, 2);
/// 段の境をまたいで中央に寄せた行の断片と、段の境の候補との間の空き：本文のフォントサイズの 1.5 倍以上（手順 4）。
pub const STRADDLE_GAP_CLEARANCE: Ratio = Ratio::new(3, 2);
/// 段の境をまたいで中央に寄せた行の断片と、段の外側の端との間の空き：本文のフォントサイズの 2 倍以上（手順 4）。
pub const STRADDLE_EDGE_CLEARANCE: Ratio = Ratio::new(2, 1);
/// 段の中で断片をつなぎ直すベースラインの差：本文のフォントサイズの 0.2 倍以下（手順 5、提案）。
pub const FRAGMENT_BASELINE_JOIN: Ratio = Ratio::new(2, 10);
/// ヘッダーとフッターの範囲：ページの高さの 6%（手順 4、6）。
pub const HEADER_FOOTER_BAND: Ratio = Ratio::new(6, 100);
/// 段落にまとめる行間：段の行間の中央値の 1.5 倍以下（手順 8）。
pub const PARAGRAPH_LINE_SPACING: Ratio = Ratio::new(3, 2);
/// 字下げとみなす左端のずれ：フォントサイズの 0.5 倍以上（手順 8）。
pub const PARAGRAPH_INDENT: Ratio = Ratio::new(1, 2);
/// 本文の段落とみなす行の幅：段の幅の 90% 以上（7 章「図の範囲」「表の範囲」、提案）。
pub const BODY_LINE_WIDTH: Ratio = Ratio::new(90, 100);
/// 本文の段落とみなす、幅の広い行の続く数：2 行以上（同上、提案）。
pub const BODY_LINE_MIN_RUN: usize = 2;

// --- 7 章「目次と見出し」 ---

/// 見出しの候補にするフォントサイズの差：本文より 1 pt 以上大きい。
pub const HEADING_SIZE_DIFF: Coord = PT;

// --- 7 章「数式の TeX 化」 ---

/// 上付きとみなすベースラインの高さ：本文のフォントサイズの 0.2 倍以上高い。
pub const SUPERSCRIPT_RAISE: Ratio = Ratio::new(2, 10);
/// 下付きとみなすベースラインの低さ：本文のフォントサイズの 0.1 倍以上低い。
pub const SUBSCRIPT_DROP: Ratio = Ratio::new(1, 10);
/// 上付きと下付きのフォントサイズ：本文のフォントサイズの 0.85 倍より小さい。
pub const SCRIPT_SIZE: Ratio = Ratio::new(85, 100);
/// 数式の字形と隣り合うとみなす隙間：本文のフォントサイズの 0.5 倍以内。
pub const MATH_NEIGHBOR_GAP: Ratio = Ratio::new(1, 2);
/// 別行数式の左右の余白：段の幅の 10% 以上。
pub const DISPLAY_MARGIN: Ratio = Ratio::new(10, 100);
/// 式の番号の前の隙間：本文のフォントサイズの 1.0 倍を超える。
pub const EQUATION_NUMBER_GAP: Ratio = Ratio::new(1, 1);
/// 別行数式にまとめる行の縦の隙間：本文のフォントサイズの 0.5 倍以内（提案）。
pub const DISPLAY_MERGE_GAP: Ratio = Ratio::new(1, 2);
/// 大きな演算子の上下の添字の縦の隙間：本文のフォントサイズの 1.0 倍以内（提案）。
pub const LARGE_OPERATOR_GAP: Ratio = Ratio::new(1, 1);
/// 数式の Rule を探す範囲の広げ幅：本文のフォントサイズの 0.2 倍（提案）。
pub const MATH_RULE_PAD: Ratio = Ratio::new(2, 10);

// --- 7 章「図と画像の最適化」「表」 ---

/// 図の外接矩形に足す行の断片の隙間：本文のフォントサイズの 1.0 倍以内（提案）。
pub const FIGURE_LABEL_GAP: Ratio = Ratio::new(1, 1);
/// 図の外接矩形に行の断片を足す回数：2 回まで（2 回目は 1 回目に足した断片まで含めた矩形から測る）。
pub const FIGURE_LABEL_PASSES: usize = 2;
/// キャプションのない図にする画像の大きさ：本文のフォントサイズの 3 倍以上（提案）。
pub const UNCAPTIONED_IMAGE_MIN: Ratio = Ratio::new(3, 1);
/// 図の範囲と画像の矩形の差：本文のフォントサイズの 0.5 倍以内（設計書 7 章「描く画素数」）。
pub const IMAGE_FIT_TOLERANCE: Ratio = Ratio::new(1, 2);
/// 表の範囲に使う横長の Rule：表の範囲の幅の 80% 以上（提案）。
pub const TABLE_WIDE_RULE: Ratio = Ratio::new(80, 100);
/// 表の列の境とみなす隙間：フォントサイズの 1.0 倍を超える。
pub const TABLE_COLUMN_GAP: Ratio = Ratio::new(1, 1);
/// 表の列の境とみなす行の割合：8 割以上。
pub const TABLE_COLUMN_ROW_SHARE: Ratio = Ratio::new(8, 10);
