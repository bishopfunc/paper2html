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
/// ヘッダーとフッターの範囲：ページの高さの 6%（手順 3、4 で、段の境の候補と罫線の組に数えない範囲）。
pub const HEADER_FOOTER_BAND: Ratio = Ratio::new(6, 100);
/// ヘッダー、フッター、ページ番号を除く範囲：ページの高さの 12%（手順 6）。6% より内側では、ページの最も上か最も下の行に限る。
/// acmart の journal 形式のフッターの中心は下端から 9〜10% にあり、10% では境に近すぎるため。
pub const FURNITURE_BAND: Ratio = Ratio::new(12, 100);
/// ページ番号を除く範囲：ページの高さの 20%（手順 6）。ページの最も上か最も下の、数字だけで、半分以上のページに現れる行に限る。
/// 標準の `article` の 1 段組みのページ番号の中心は、下端から約 16.5% にあるため（`tables.tex`、`math-cm.tex` で測った、2026-12-04）。
pub const PAGE_NUMBER_BAND: Ratio = Ratio::new(20, 100);
/// 版面の左右の外にある数字だけの行を除くときの、版面の幅の下限：ページの横幅の 1/3（手順 6）。
/// 標準の `article` の 1 段組みの版面は US Letter の横幅の約 56%（345 pt / 612 pt）なので、1/2 では境に近すぎる。
/// 文字を含む行が短い列見出しだけの文書（罫線のない数字の表など）では、版面がその見出しの幅に縮み、
/// 表の数字の列が版面の外になって消えるため（Codex のレビュー、PR #25、2026-12-05）。
pub const MARGIN_DIGITS_BLOCK_MIN: Ratio = Ratio::new(1, 3);
/// 版面の左右の外にある数字だけの行と、版面の端との隙間の下限：本文のフォントサイズの 1 倍（手順 6）。
/// 右寄せした数字の列が、版面の端のすぐ外に少しはみ出しただけで消えないようにするため。
pub const MARGIN_DIGITS_GAP: Ratio = Ratio::new(1, 1);
/// ページの上端と下端の行の重なりに続けるベースラインの差：2 行のフォントサイズの大きいほうの 1.5 倍以内（手順 6）。
/// Computer Graphics Forum の論文（Kim18a）の著作権の行は 6 pt で、重なった行のベースラインの差が 7〜8 pt だったため（2026-12-04）。
pub const FURNITURE_STACK_SPACING: Ratio = Ratio::new(3, 2);
/// 全幅の要素にする ImageRef と PathBox の、左右の段への入り込み：それぞれの段の幅の 1/4 以上（手順 4、提案）。
pub const FULL_WIDTH_ELEMENT_REACH: Ratio = Ratio::new(1, 4);
/// 段落にまとめる行間：段の行間の中央値の 1.5 倍以下（手順 8）。
pub const PARAGRAPH_LINE_SPACING: Ratio = Ratio::new(3, 2);
/// 段落の間の空きとみなす行間：段の行間の中央値の 1.25 倍を超える（手順 8、[`PARAGRAPH_SKIP_BLANK`] と組で使う）。
pub const PARAGRAPH_SKIP: Ratio = Ratio::new(5, 4);
/// 段落の間の空きとみなす、前の行の外接矩形の下端と次の行の上端の間：段の行間の中央値の 0.2 倍以上（手順 8）。
pub const PARAGRAPH_SKIP_BLANK: Ratio = Ratio::new(1, 5);
/// 字下げとみなす左端のずれ：フォントサイズの 0.5 倍以上（手順 8）。
pub const PARAGRAPH_INDENT: Ratio = Ratio::new(1, 2);
/// 回り込みの範囲にする、要素の横の本文の側の幅：帯の幅の 4 分の 1 以上（7 章「段組みと読み順の復元」の 4、初期値）。
pub const WRAP_TEXT_MIN_WIDTH: Ratio = Ratio::new(1, 4);
/// 回り込みの範囲を、要素の側の断片（キャプション、表のセル）へ広げるときの縦の空き：本文のフォントサイズの 2 倍以内（同上、初期値）。
pub const WRAP_CAPTION_GAP: Ratio = Ratio::new(2, 1);
/// 本文の段落とみなす行の幅：段の幅の 90% 以上（7 章「図の範囲」「表の範囲」、提案）。
pub const BODY_LINE_WIDTH: Ratio = Ratio::new(90, 100);
/// 本文の段落とみなす、幅の広い行の続く数：2 行以上（同上、提案）。
pub const BODY_LINE_MIN_RUN: usize = 2;
/// 証明の終わりの □ の辺の端をそろえる誤差：0.5 pt 以内（手順 11）。
pub const PROOF_BOX_ALIGN: Coord = PT / 2;
/// 証明の終わりの □ の外寸の下限：行のフォントサイズの 0.4 倍（手順 11）。
pub const PROOF_BOX_MIN: Ratio = Ratio::new(4, 10);
/// 証明の終わりの □ の外寸の上限：行のフォントサイズの 1 倍（手順 11）。amsthm の `\openbox` は 0.675〜0.68 em。
pub const PROOF_BOX_MAX: Ratio = Ratio::new(1, 1);
/// 証明の終わりの □ の下端と行のベースラインの差：行のフォントサイズの 0.2 倍以内（手順 11）。
pub const PROOF_BOX_BASELINE: Ratio = Ratio::new(2, 10);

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
/// 語の後ろに空白ほどの空きを置いた右肩の数字を、脚注の記号とみなす隙間：本文のフォントサイズの 0.75 倍以下
/// （設計書 7 章「数式の字形の見分け方」の上付きの但し書き）。
/// Attention Is All You Need（arXiv 1706.03762v7）の `gradients⁴.` の隙間は本文 9.97 pt の 0.25 倍、
/// 両端揃えで語間の伸びた `footnotes.tex` の `space⁴.` では 0.43 倍だった（2026-12-07）。
pub const FOOTNOTE_MARK_SPACE: Ratio = Ratio::new(3, 4);
/// 数式の字形と隣り合うとみなす隙間：本文のフォントサイズの 0.5 倍以内。
pub const MATH_NEIGHBOR_GAP: Ratio = Ratio::new(1, 2);
/// 数式の範囲を広げるとき（端と、はさまれた本文の字形）と、数式の字形の続きを分けるときの隙間：本文のフォントサイズの 0.6 倍以内。
/// 0.5 倍では、確認用の PDF（CM のフォント）の `$x = 1$` の `=` と `1` の隙間（5.24 pt、本文の 0.53 倍）を越えられなかった。
/// TextItem の幅を文字数で割った字形の幅が、`=` の実際の幅より 2.5 pt 狭く出たため（実測、2026-12-04）。
pub const MATH_EXPAND_GAP: Ratio = Ratio::new(6, 10);
/// 別行数式の左右の余白：段の幅の 10% 以上。
pub const DISPLAY_MARGIN: Ratio = Ratio::new(10, 100);
/// 中央揃えでない 1 本の行を別行数式とみなす、前後の行とのベースラインの間隔：本文の行の間隔の 1.5 倍以上。
pub const DISPLAY_ISOLATION: Ratio = Ratio::new(3, 2);
/// 中央揃えでない 1 本の行を別行数式とみなす、行の幅：段の幅の半分以上。
pub const DISPLAY_WIDE_LINE: Ratio = Ratio::new(1, 2);
/// 段の幅いっぱいの別行数式の上下の空き：本文のフォントサイズの 0.75 倍以上（7 章「別行数式とインライン数式」）。
pub const DISPLAY_SKIP: Ratio = Ratio::new(3, 4);
/// 式の番号の前の隙間：本文のフォントサイズの 1.0 倍を超える。
pub const EQUATION_NUMBER_GAP: Ratio = Ratio::new(1, 1);
/// 別行数式と決まった後の、段の右端にそろう式の番号の前の空き：本文のフォントサイズの 0.5 倍を超える。
pub const EQUATION_NUMBER_TIGHT_GAP: Ratio = Ratio::new(1, 2);
/// 別行数式にまとめる行の縦の隙間：本文のフォントサイズの 0.5 倍以内（提案）。
pub const DISPLAY_MERGE_GAP: Ratio = Ratio::new(1, 2);
/// 大きな演算子の上下の添字の縦の隙間：本文のフォントサイズの 1.0 倍以内（提案）。
pub const LARGE_OPERATOR_GAP: Ratio = Ratio::new(1, 1);
/// 対になる右の区切りのない CMEX の左の区切り（cases の `\{`）の縦の範囲：ベースラインの下へフォントサイズの 3 倍まで
/// （cmex10 の最も大きい区切りの高さ。設計書 7 章「別行数式とインライン数式」）。
pub const DELIM_REACH: Ratio = Ratio::new(3, 1);
/// 数式の Rule を探す範囲の広げ幅：本文のフォントサイズの 0.2 倍（提案）。
pub const MATH_RULE_PAD: Ratio = Ratio::new(2, 10);
/// 分数の横線の横の範囲に足す余裕：本文のフォントサイズの 0.1 倍（「TeX の組み立て」の 4。大きな演算子の x の範囲にも使う）。
pub const FRACTION_RULE_PAD: Ratio = Ratio::new(1, 10);
/// 分数の横線とみなす Rule：分子か分母の字形の横の広がりが、Rule の幅の 8 割以上（「別行数式とインライン数式」）。
/// 脚注の区切りの線（確認用の PDF で 137 pt）の上下の行を、分数としてまとめないため（実測、2026-12-04）。
pub const FRACTION_RULE_FILL: Ratio = Ratio::new(8, 10);
/// 分子と分母、上線の下の字形を、横線から続けてたどる縦の隙間：本文のフォントサイズの 0.5 倍以内（「TeX の組み立て」の 4、5）。
pub const FRACTION_STACK_GAP: Ratio = Ratio::new(1, 2);
/// 分数の箱のベースラインを横線の下に置く距離：箱のフォントサイズの 0.25 倍（数式の軸の高さ。確認用の PDF で 0.25 倍。実測、2026-12-04）。
pub const FRACTION_AXIS: Ratio = Ratio::new(1, 4);
/// 根号の中身の下端の余裕：本文のフォントサイズの 0.1 倍（「TeX の組み立て」の 3）。
pub const ROOT_CONTENT_PAD: Ratio = Ratio::new(1, 10);
/// 根号の字形の右端と、根号の Rule の左端のずれの上限：本文のフォントサイズの 0.2 倍（「TeX の組み立て」の 3）。
pub const ROOT_RULE_JOIN: Ratio = Ratio::new(2, 10);
/// 区切りの部品とみなす、縦に積んだ CMEX の字形の x のずれ：本文のフォントサイズの 0.1 倍以内（「TeX の組み立て」の 0）。
pub const DELIM_STACK_DX: Ratio = Ratio::new(1, 10);
/// 区切りの部品とみなす、縦に積んだ CMEX の字形のベースラインの差：本文のフォントサイズの 2 倍以内（「TeX の組み立て」の 0）。
pub const DELIM_STACK_DY: Ratio = Ratio::new(2, 1);
/// 複数の行に分けるときの、行のベースラインの差の下限：本文のフォントサイズの 1.0 倍（「TeX の組み立て」の 2）。
/// これより近いベースラインは同じ行とみなす（アクセントや区切りの字形でベースラインがずれても行を割らないため）。
pub const MATH_ROW_SEPARATION: Ratio = Ratio::new(1, 1);
/// 数式の字形が半分以上の行の断片を、別行数式の同じ候補にまとめる横の隙間：本文のフォントサイズの 1.5 倍以内（「別行数式とインライン数式」）。
/// 行列の列の間（確認用の PDF で 10.4 pt）と、cases の `f =` と各行の間（10.8 pt）を越えるため（実測、2026-12-04）。
pub const DISPLAY_FRAGMENT_GAP: Ratio = Ratio::new(3, 2);
/// 揃えの位置が同じ x にある別行数式を 1 つの `aligned` にまとめる、縦の隙間：本文のフォントサイズの 2 倍以内（「別行数式とインライン数式」）。
pub const ALIGNED_ROW_GAP: Ratio = Ratio::new(2, 1);
/// 揃えの位置（最初の関係の記号）の x のずれの許容：本文のフォントサイズの 0.2 倍以内（「別行数式とインライン数式」）。
pub const ALIGNED_REL_DX: Ratio = Ratio::new(2, 10);
/// アクセントの字形の横の中央と、その下の字形の横の範囲のずれの許容：本文のフォントサイズの 0.1 倍（「TeX の組み立て」の 6）。
pub const ACCENT_ALIGN: Ratio = Ratio::new(1, 10);
/// 基準と同じ大きさの字形も添字にする基準のフォントサイズ：本文のフォントサイズの 0.65 倍以下（TeX の scriptscript。
/// 設計書 7 章「TeX の組み立て」の 8）。
pub const SCRIPT_SCRIPT_SIZE: Ratio = Ratio::new(65, 100);
/// cases の列の境目の横の隙間：本文のフォントサイズの 0.8 倍以上（TeX の cases の列の間は 1 em。設計書 7 章「TeX の組み立て」の 2）。
pub const CASES_COLUMN_GAP: Ratio = Ratio::new(4, 5);

// --- 7 章「図と画像の最適化」「表」 ---

/// 図の外接矩形に足す行の断片の隙間：本文のフォントサイズの 1.0 倍以内（提案）。
pub const FIGURE_LABEL_GAP: Ratio = Ratio::new(1, 1);
/// 図の要素を切る矩形の縦の端を、キャプションと仕切りの行の外接矩形から離す量：本文のフォントサイズの 0.1 倍
/// （Attention、LLaMA、DPO の論文の PDF で決めた値、2026-12-07。設計書 7 章「図の範囲」）。
/// この帯の中にだけある要素（図の下端の横線など）は図に入らない。
pub const FIGURE_CLIP_TEXT_MARGIN: Ratio = Ratio::new(1, 10);
/// 図の外接矩形に行の断片を足す回数：2 回まで（2 回目は 1 回目に足した断片まで含めた矩形から測る）。
pub const FIGURE_LABEL_PASSES: usize = 2;
/// キャプションのない図にする画像の大きさ：本文のフォントサイズの 3 倍以上（提案）。
pub const UNCAPTIONED_IMAGE_MIN: Ratio = Ratio::new(3, 1);
/// 段の行間の中央値によらず、キャプションの続きとみなす行間：フォントサイズの 1.5 倍以内（「図の範囲」）。
pub const CAPTION_LINE_SPACING: Ratio = Ratio::new(3, 2);
/// グラフの枠とみなす PathBox の中にある、Rule と PathBox の最小の数（「図の範囲」の「グラフの枠」）。
pub const CHART_FRAME_MIN_ELEMENTS: usize = 50;
/// グラフの枠の中の、文章とみなす行の幅：枠の幅の 50% 以上（同上）。
pub const PROSE_LINE_WIDTH: Ratio = Ratio::new(1, 2);
/// 1 ページで、グラフの枠かを調べる PathBox の最大の数（大きいものから）。
pub const CHART_FRAME_MAX_BOXES: usize = 64;
/// 図の範囲と画像の矩形の差：本文のフォントサイズの 0.5 倍以内（設計書 7 章「描く画素数」）。
pub const IMAGE_FIT_TOLERANCE: Ratio = Ratio::new(1, 2);
/// 表の範囲に使う横長の Rule：表の範囲の幅の 80% 以上（提案）。
pub const TABLE_WIDE_RULE: Ratio = Ratio::new(80, 100);
/// 表の列の境とみなす隙間：フォントサイズの 0.5 倍を超える（7 章「HTML の表にする条件」の 2、3）。
/// 表のセルの語の間は両端揃えで広がらず、フォントサイズの 1/4〜1/3 ほどになる。
pub const TABLE_COLUMN_GAP: Ratio = Ratio::new(1, 2);
/// 表のセルの語の境とみなす隙間：フォントサイズの 1/5 以上（7 章「HTML の表にする条件」の 3）。
/// 語の中の字形の間は 0 に近く、語の間はフォントサイズの 1/4 ほどになる。
pub const TABLE_WORD_GAP: Ratio = Ratio::new(1, 5);
/// 行の間隔の詰まっていない表：行のベースラインの差がフォントサイズの 1.17 倍以上（7 章「HTML の表にする条件」の 8）。
/// LaTeX の表は行の間隔がフォントサイズの 1.2 倍ほどで、`\hline` だけの表や小さな字の表は 1.1 倍ほどになる。
pub const TABLE_LOOSE_ROW_PITCH: Ratio = Ratio::new(117, 100);
/// 太い罫線とみなす Rule の太さ：0.6 pt 以上（7 章「HTML の表にする条件」の 9）。
/// booktabs の `\toprule` は 0.8 pt ほど、`\midrule` と `\hline` は 0.4〜0.55 pt ほどになる。
pub const TABLE_HEAVY_RULE: Coord = 38;
/// 本文の段落の行に数えない、字形の間の隙間：フォントサイズの 1.0 倍を超える（7 章「表の範囲」）。
pub const BODY_LINE_MAX_GAP: Ratio = Ratio::new(1, 1);
/// 表のセルが列の端か中心にそろうとみなす差：セルのフォントサイズの 0.5 倍以内（7 章「HTML の表にする条件」の 7）。
pub const TABLE_ALIGN_TOLERANCE: Ratio = Ratio::new(1, 2);
/// 表の列の境とみなす行の割合：8 割以上。
pub const TABLE_COLUMN_ROW_SHARE: Ratio = Ratio::new(8, 10);

// --- 7 章「題名、著者、概要」の著者の格子 ---

/// 著者の行を断片（セル）に分ける字形の間の隙間：フォントサイズの 1 倍以上。
pub const AUTHOR_CELL_GAP: Ratio = Ratio::new(1, 1);
/// 著者の行を同じ段にするベースラインの差：フォントサイズの 1.6 倍以下。
pub const AUTHOR_BAND_SPACING: Ratio = Ratio::new(8, 5);
/// 著者の欄の上付きとみなす字形のフォントサイズ：行のフォントサイズの 0.8 倍以下。
pub const AUTHOR_SUP_SIZE: Ratio = Ratio::new(4, 5);
/// 著者の欄の上付きとみなすベースラインの上がり：行のフォントサイズの 0.1 倍以上。
pub const AUTHOR_SUP_RAISE: Ratio = Ratio::new(1, 10);
/// 刷られた目次とみなす項目の行の最小の数（7 章「刷られた目次」）。
pub const CONTENTS_MIN_ENTRIES: usize = 3;
/// 刷られた目次のページ番号の前の広い空き：番号のフォントサイズの 1.0 倍以上（7 章「刷られた目次」）。
pub const CONTENTS_NUMBER_GAP: Ratio = Ratio::new(1, 1);
