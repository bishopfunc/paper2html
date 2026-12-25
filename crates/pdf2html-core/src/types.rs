//! コアの入力（受け渡しの型を詰め替えたもの）と、変換の途中の型（設計書 5 章「受け渡しの型」「コアの型」）。
//!
//! 座標と寸法はすべて 1/64 pt の `i32` で持ち、原点はページの左上、y は下向きにする（設計書 5 章「座標の決まり」）。
//! PDF から来た文字列は、エスケープしない UTF-8 のバイト列（`Vec<u8>`）で持つ（設計書 4 章「コアの書き方」）。
//! エスケープは [`crate::html`] だけが行う。
//!
//! ほかの担当との約束：この型の項目を変えるときは、使っているすべてのモジュールと
//! `crates/pdf2html-wasm/src/decode.rs` を同じ PR で直す。

/// 1/64 pt を単位にした座標と寸法。
pub type Coord = i32;

/// 1 pt を [`Coord`] で表した値。
pub const PT: Coord = 64;

/// 軸に平行な矩形。`x`、`y` は左上の角で、`w`、`h` は 0 以上（設計書 5 章「座標の決まり」）。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Rect {
    /// 左端。
    pub x: Coord,
    /// 上端。
    pub y: Coord,
    /// 幅。
    pub w: Coord,
    /// 高さ。
    pub h: Coord,
}

impl Rect {
    /// 右端（`x + w`）。座標は ±2^24 に収まるので `i32` からあふれないが、念のため飽和させる。
    pub fn right(&self) -> Coord {
        self.x.saturating_add(self.w)
    }

    /// 下端（`y + h`）。
    pub fn bottom(&self) -> Coord {
        self.y.saturating_add(self.h)
    }

    /// 2 つの矩形を覆う最小の矩形。
    pub fn union(&self, other: &Rect) -> Rect {
        let x = self.x.min(other.x);
        let y = self.y.min(other.y);
        let right = self.right().max(other.right());
        let bottom = self.bottom().max(other.bottom());
        Rect {
            x,
            y,
            w: right.saturating_sub(x),
            h: bottom.saturating_sub(y),
        }
    }

    /// 点 (`px`, `py`) が矩形の中（端を含む）にあるか。
    pub fn contains_point(&self, px: Coord, py: Coord) -> bool {
        px >= self.x && px <= self.right() && py >= self.y && py <= self.bottom()
    }
}

/// 平たい列（`Input::glyphs` など）の中の、始まりの位置と数。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Span {
    /// 始まりの位置。
    pub start: usize,
    /// 数。
    pub len: usize,
}

impl Span {
    /// 位置の範囲。[`crate::validate::validate`] を通った入力では、列の長さを超えない。
    pub fn range(&self) -> core::ops::Range<usize> {
        self.start..self.start.saturating_add(self.len)
    }

    /// 終わりの位置（含まない）。
    pub fn end(&self) -> usize {
        self.start.saturating_add(self.len)
    }
}

/// 1 ページの情報（設計書 5 章「受け渡しの型」の PageInfo）。
///
/// 各ページの `glyphs`、`rules`、`paths`、`images` は、それぞれの平たい列をページの順に隙間なく分ける
/// （[`crate::validate::validate`] が確かめる）。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PageInfo {
    /// ページの番号（0 から。列の中の位置と同じ）。
    pub index: usize,
    /// ページの幅（0 より大きい）。
    pub width: Coord,
    /// ページの高さ（0 より大きい）。
    pub height: Coord,
    /// 抽出 Worker が Glyph にしなかった字形の数（設計書 5 章「コアの型」の除いた字形の 1 つめの種類）。
    pub skipped: u32,
    /// このページの字形の範囲（`Input::glyphs` の中）。
    pub glyphs: Span,
    /// このページの Rule の範囲（`Input::rules` の中）。
    pub rules: Span,
    /// このページの PathBox の範囲（`Input::paths` の中）。
    pub paths: Span,
    /// このページの画像の範囲（`Input::images` の中）。
    pub images: Span,
}

/// 1 文字ぶんの字形（設計書 5 章「受け渡しの型」の Glyph）。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Glyph {
    /// 文字列の、`Input::text` の中の位置とバイト数（UTF-8）。
    /// 全ページの文字列を 1 つの `Vec<u8>` につなぎ、字形ごとに確保しない（設計書 4 章「コアの書き方」）。
    pub text: Span,
    /// 左端。
    pub x: Coord,
    /// ベースライン。
    pub y: Coord,
    /// 幅（0 以上）。
    pub w: Coord,
    /// ベースラインから上端までの高さ（0 以上）。
    pub h: Coord,
    /// ベースラインから下端までの深さ（0 以上）。`h + depth` は 0 より大きい。
    pub depth: Coord,
    /// Font の番号（`Input::fonts` の中の位置）。
    pub font_id: usize,
    /// フォントサイズ（0 より大きい）。
    pub size: Coord,
}

impl Glyph {
    /// 縦の範囲を含めた外接矩形（`y - h` から `y + depth`）。
    pub fn rect(&self) -> Rect {
        Rect {
            x: self.x,
            y: self.y.saturating_sub(self.h),
            w: self.w,
            h: self.h.saturating_add(self.depth),
        }
    }
}

/// 数式のフォントの種類（設計書 6 章「`extracted` の並べ方」の `math_class`。値の順は受け渡しの値と同じ）。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum MathClass {
    /// 数式のフォントではない。
    #[default]
    None,
    /// 数式の斜体（CMMI など）。
    MathItalic,
    /// 記号（CMSY、Symbol 系など）。
    Symbol,
    /// 大きな記号（CMEX など）。
    LargeSymbol,
    /// 黒板太字（MSBM）。
    Blackboard,
    /// AMS の記号（MSAM）。
    AmsSymbol,
    /// 筆記体。
    Script,
    /// フラクトゥール。
    Fraktur,
}

impl MathClass {
    /// 受け渡しの整数から変換する。範囲外なら `None`（Rust の）を返す。
    pub fn from_i32(v: i32) -> Option<MathClass> {
        match v {
            0 => Some(MathClass::None),
            1 => Some(MathClass::MathItalic),
            2 => Some(MathClass::Symbol),
            3 => Some(MathClass::LargeSymbol),
            4 => Some(MathClass::Blackboard),
            5 => Some(MathClass::AmsSymbol),
            6 => Some(MathClass::Script),
            7 => Some(MathClass::Fraktur),
            _ => None,
        }
    }
}

/// 斜体のビット（設計書 6 章「`extracted` の並べ方」）。
pub const FONT_ITALIC: u32 = 1;
/// 太字のビット。
pub const FONT_BOLD: u32 = 2;

/// フォント（設計書 5 章「受け渡しの型」の Font）。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Font {
    /// サブセットの接頭辞を除いたフォント名（UTF-8、128 バイト以下）。名前が引けなかったフォントは空。
    pub name: Vec<u8>,
    /// 斜体（[`FONT_ITALIC`]）と太字（[`FONT_BOLD`]）のビット。
    pub flags: u32,
    /// 数式のフォントの種類。
    pub math_class: MathClass,
}

impl Font {
    /// 斜体か。
    pub fn italic(&self) -> bool {
        self.flags & FONT_ITALIC != 0
    }

    /// 太字か。
    pub fn bold(&self) -> bool {
        self.flags & FONT_BOLD != 0
    }
}

/// 水平か垂直の線分と、塗りつぶした細長い矩形（設計書 5 章「受け渡しの型」の Rule）。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Rule {
    /// 矩形。
    pub rect: Rect,
}

/// Rule にならない path の外接矩形（設計書 5 章「受け渡しの型」の PathBox）。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PathBox {
    /// 外接矩形。
    pub rect: Rect,
}

/// ページに置かれた画像（設計書 5 章「受け渡しの型」の ImageRef）。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ImageRef {
    /// 抽出 Worker が付けた画像の番号。
    pub id: i32,
    /// ページの上の位置と寸法。
    pub rect: Rect,
    /// 元の画素数の幅（回したあとの向き）。
    pub pixel_width: i32,
    /// 元の画素数の高さ（回したあとの向き）。
    pub pixel_height: i32,
}

/// コアの入力。`pdf2html-wasm` が受け渡しの型から詰め替える（設計書 6 章「viewer とコア」）。
///
/// コアはこの値を信用せず、[`crate::validate::validate`] で確かめ直してから使う。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Input {
    /// ページの列。
    pub pages: Vec<PageInfo>,
    /// 全ページの字形をページの順につないだ列。
    pub glyphs: Vec<Glyph>,
    /// 全ページの Rule。
    pub rules: Vec<Rule>,
    /// 全ページの PathBox（ページごとにまとめた後のもの）。
    pub paths: Vec<PathBox>,
    /// 全ページの画像。
    pub images: Vec<ImageRef>,
    /// フォントの列。`Glyph::font_id` はこの列の中の位置。
    pub fonts: Vec<Font>,
    /// 全ページの字形の文字列を、字形の順につないだ UTF-8 のバイト列。
    pub text: Vec<u8>,
}

impl Input {
    /// 字形の文字列。範囲外なら空を返す（検査を通った入力では起きない）。
    pub fn glyph_text(&self, glyph: usize) -> &[u8] {
        match self.glyphs.get(glyph) {
            Some(g) => self.text.get(g.text.range()).unwrap_or(&[]),
            None => &[],
        }
    }

    /// 字形のフォント。範囲外なら `None`。
    pub fn glyph_font(&self, glyph: usize) -> Option<&Font> {
        match self.glyphs.get(glyph) {
            Some(g) => self.fonts.get(g.font_id),
            None => None,
        }
    }
}

/// 同じページ、同じ段で、ベースラインの近い字形の列（設計書 5 章「コアの型」の Line）。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Line {
    /// ページの番号。
    pub page: usize,
    /// 字形の番号（`Input::glyphs` の中の位置）を x の順に並べたもの。空にしない。
    pub glyphs: Vec<usize>,
    /// 字形の外接矩形をまとめた矩形。
    pub bbox: Rect,
    /// 基準の字形（最もフォントサイズの大きい字形）のベースライン。
    pub baseline: Coord,
    /// 基準の字形のフォントサイズ。
    pub size: Coord,
}

/// 段組みの 1 つの段（設計書 7 章「段組みと読み順の復元」の 5）。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Column {
    /// 段の左端。
    pub x_min: Coord,
    /// 段の右端。
    pub x_max: Coord,
    /// 段の中の行を上から下へ並べたもの。
    pub lines: Vec<Line>,
}

/// ページを上下に分けた帯（設計書 7 章「段組みと読み順の復元」の 4）。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Band {
    /// 全幅の行の帯か。
    pub full_width: bool,
    /// 帯の中の段を左から右へ並べたもの。全幅の帯では 1 つ。
    pub columns: Vec<Column>,
}

/// 1 ページの帯と段（[`crate::layout::layout_page`] の出力）。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PageLayout {
    /// ページの番号。
    pub page: usize,
    /// 帯を上から下へ並べたもの。
    pub bands: Vec<Band>,
    /// ページの外にあるとして除いた字形の番号（[`crate::lines::build_page_lines`] が除いたもの）。
    pub outside: Vec<usize>,
}

/// 読み順に並べた 1 つの段（[`ReadingOrder`] の要素）。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ColumnLines {
    /// ページの番号。
    pub page: usize,
    /// 全幅の帯の段か。
    pub full_width: bool,
    /// 段の左端。
    pub x_min: Coord,
    /// 段の右端。
    pub x_max: Coord,
    /// 段の中の行を上から下へ並べたもの。
    pub lines: Vec<Line>,
}

/// 読み順（[`crate::order::reading_order`] の出力）。
///
/// `columns` のすべての行の字形と、`outside` と `furniture` を合わせると、
/// 入力の字形の番号 0〜n−1 をちょうど 1 回ずつ含む（ADR-0006 の証明の候補 3、設計書 14 章「読み順と段落」）。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ReadingOrder {
    /// 段を読む順に並べたもの（ページの順、帯の順、帯の中では左の段から）。
    pub columns: Vec<ColumnLines>,
    /// ページの外にあるとして除いた字形の番号。
    pub outside: Vec<usize>,
    /// ヘッダー、フッター、ページ番号として除いた字形の番号。
    pub furniture: Vec<usize>,
}

/// 7 章で使う、ID の接頭辞（設計書 5 章「HTML のエスケープと許可するタグ」）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum IdKind {
    /// 節（`sec-`）。
    Section,
    /// 図（`fig-`）。
    Figure,
    /// 表（`tab-`）。
    Table,
    /// 数式（`eq-`）。
    Equation,
    /// 参考文献の項目（`bib-`）。
    Bib,
    /// 脚注（`fn-`）。
    Footnote,
}

impl IdKind {
    /// 接頭辞のバイト列（`-` を含む）。
    pub fn prefix(self) -> &'static [u8] {
        match self {
            IdKind::Section => b"sec-",
            IdKind::Figure => b"fig-",
            IdKind::Table => b"tab-",
            IdKind::Equation => b"eq-",
            IdKind::Bib => b"bib-",
            IdKind::Footnote => b"fn-",
        }
    }
}

/// コアが作った要素の ID。接頭辞（[`IdKind`]）の後ろが `[a-z0-9-]` だけの 1 文字以上の文字列であることを、
/// 作るときに確かめる（設計書 5 章「HTML のエスケープと許可するタグ」）。
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Id(Vec<u8>);

impl Id {
    /// 接頭辞と残りから ID を作る。残りが空か、`[a-z0-9-]` の外の文字を含めば `None`。
    pub fn new(kind: IdKind, rest: &[u8]) -> Option<Id> {
        if rest.is_empty() {
            return None;
        }
        let mut ok = true;
        for &b in rest {
            if !(b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-') {
                ok = false;
            }
        }
        if !ok {
            return None;
        }
        let mut v = Vec::with_capacity(kind.prefix().len().saturating_add(rest.len()));
        v.extend_from_slice(kind.prefix());
        v.extend_from_slice(rest);
        Some(Id(v))
    }

    /// 接頭辞、固定の中置き（`u-` など）、10 進の番号から ID を作る（`sec-u-3` など）。
    /// 中置きのうち `[a-z0-9-]` の外の文字は捨てる。番号の数字が必ず入るので失敗しない。
    pub fn numbered(kind: IdKind, infix: &[u8], n: usize) -> Id {
        let mut v = Vec::new();
        v.extend_from_slice(kind.prefix());
        for &b in infix {
            if b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-' {
                v.push(b);
            }
        }
        v.extend_from_slice(n.to_string().as_bytes());
        Id(v)
    }

    /// 同じ ID が先に出ていたときに、後ろに `--n` を付けた ID を作る（設計書 7 章「節の ID と目次」
    /// 「図、表、数式、節への参照」。`-n` にしないのは、`fig-1-2` のような番号の ID と重ならないようにするため）。
    pub fn with_suffix(&self, n: usize) -> Id {
        let mut v = self.0.clone();
        v.extend_from_slice(b"--");
        v.extend_from_slice(n.to_string().as_bytes());
        Id(v)
    }

    /// ID のバイト列（接頭辞を含む）。
    pub fn as_bytes(&self) -> &[u8] {
        &self.0
    }
}

/// 図と表の範囲（[`crate::figures::find_figures`]、[`crate::tables::find_tables`] の出力）。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Region {
    /// ページの番号。
    pub page: usize,
    /// 範囲。
    pub rect: Rect,
    /// キャプションの番号（`3`、`A.1` など。キャプションのない図では `None`）。
    pub number: Option<Vec<u8>>,
    /// キャプションの行（読み順の中から取り出したもの）。
    pub caption: Vec<Line>,
    /// 描く画素数を元の画素数で頭打ちにするときの、元の画素数（幅、高さ）（設計書 7 章「描く画素数」）。
    pub pixel_cap: Option<(i32, i32)>,
}

/// 1 つの数式の字形と Rule（[`crate::math`] の出力）。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct MathSpan {
    /// ページの番号。
    pub page: usize,
    /// 数式の字形の番号。
    pub glyphs: Vec<usize>,
    /// 数式の Rule の番号（`Input::rules` の中の位置）。
    pub rules: Vec<usize>,
    /// 数式の範囲（画像にするときに使う）。
    pub rect: Rect,
    /// 範囲の下端からベースラインまでの高さ。
    pub baseline_from_bottom: Coord,
    /// 別行数式の式の番号（`3`、`3a`、`A.1` など）。インライン数式では `None`。
    pub number: Option<Vec<u8>>,
}

/// 別行数式として行から切り出したもの（[`crate::math::find_display`] の出力）。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DisplayMath {
    /// 別行数式にした行の、渡した行の列の中の位置。
    pub lines: Vec<usize>,
    /// 数式の字形と Rule。
    pub span: MathSpan,
}

/// 段落にまとめる前後のブロック（[`crate::paragraph::group_blocks`] の出力）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DraftBlock {
    /// 同じ段の続く行（段落か見出しの候補）。
    Lines(LineGroup),
    /// 別行数式。
    DisplayMath(MathSpan),
    /// 図（`figures` の中の位置）。
    Figure(usize),
    /// 表（`tables` の中の位置）。
    Table(usize),
    /// 脚注の欄の 1 つの脚注（設計書 7 章「脚注の見分け方と分け方」）。見出しにも、題名、著者、概要にも、参考文献にもしない。
    Footnote(FootnoteDraft),
}

/// 段落にまとめる前の脚注（[`DraftBlock::Footnote`]）。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FootnoteDraft {
    /// 行頭の上付きの記号の文字列（生の UTF-8）。記号のない脚注では空。
    pub label: Vec<u8>,
    /// 脚注の本文の行（記号の字形を除いたもの）。
    pub group: LineGroup,
}

/// 1 つの段落か見出しの候補になる行の列。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct LineGroup {
    /// 最初の行のページの番号。
    pub page: usize,
    /// 行（段とページをまたいでつないだ後は、複数のページの行を含みうる）。
    pub lines: Vec<Line>,
}

/// 見出しの判定の結果（[`crate::headings::detect`] の出力）。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct HeadingInfo {
    /// 見出しの深さ（1 が `<h2>`、2 が `<h3>`、3 が `<h4>`）。
    pub level: u8,
    /// 見出しの番号（`3.2`、`A` など）。番号のない見出しでは `None`。
    pub number: Option<Vec<u8>>,
    /// 見出しの文字列（番号を除いた生の UTF-8）。
    pub text: Vec<u8>,
    /// 番号のない見出しのうち、名前の一覧（`Abstract`、`References` など）に当たったときの、ID に使う名前
    /// （`references` など。`[a-z]` だけ）。当たらなければ `None`。
    pub name: Option<Vec<u8>>,
}

/// 題名、著者、概要の位置（[`crate::headings::front_matter`] の出力）。値は `DraftBlock` の列の中の位置。
///
/// ここに入れたブロックは、[`crate::headings::detect`] の結果によらず、本文の節にも見出しにも出さない。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FrontMatter {
    /// 題名のブロック（上から順）。題名の行が字下げなどで 2 つ以上のブロックに分かれることがあるため、列にする。
    pub title: Vec<usize>,
    /// 著者のブロック。
    pub authors: Vec<usize>,
    /// 概要の見出し（`Abstract`）のブロック。本文にも概要にも出さない（概要の節の見出しは viewer が出さない）。
    pub abstract_heading: Option<usize>,
    /// 概要のブロック。段落として概要の節に入れる。
    pub abstract_blocks: Vec<usize>,
    /// 題名より上のブロック（上から順）。つないで記号のない 1 つの題名の脚注にする（設計書 7 章「題名、著者、概要」）。
    pub above_title: Vec<usize>,
}

/// 段落の中のまとまり（設計書 5 章「コアの型」の Inline）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Inline {
    /// 文字列（エスケープしない生の UTF-8）。
    Text {
        /// 文字列。
        text: Vec<u8>,
        /// 太字か。
        bold: bool,
        /// 斜体か。
        italic: bool,
        /// 等幅のフォントの字形か（[`crate::authors::mono_font`]）。メール、URL、コードを等幅で出すため。
        mono: bool,
    },
    /// インライン数式（`Document::math` の中の位置）。
    Math(usize),
    /// 右肩の記号（脚注か所属の記号。設計書 7 章「右肩の記号とリンク」）。上付きで出す。
    FootnoteRef {
        /// 記号の文字列（生の UTF-8）。
        label: Vec<u8>,
        /// 記号のあるページ。
        page: usize,
        /// 指す脚注（[`crate::notes::link`] が決める）。指す脚注がなければ `None`。
        target: Option<Id>,
    },
    /// 文書の中の ID へのリンク（引用と、図、表、数式、節への参照）。
    /// 引用の `[3, 7]` は、`[`、`3` へのリンク、`, `、`7` へのリンク、`]` の列で表す。
    Link {
        /// リンクの文字列（エスケープしない生の UTF-8）。
        text: Vec<u8>,
        /// リンク先。
        target: Id,
    },
}

/// 本文のブロック（設計書 5 章「コアの型」の Block）。見出しは [`Section`] が持つ。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Block {
    /// 段落。
    Paragraph(Vec<Inline>),
    /// 別行数式（`Document::math` の中の位置）。
    DisplayMath(usize),
    /// 図か、画像にする表（`Document::figures` の中の位置）。
    Figure(usize),
    /// HTML の表（`Document::tables` の中の位置）。
    Table(usize),
    /// 参考文献の一覧（`Document::references` の中の位置の列）。
    References(Vec<usize>),
    /// 本文の脚注の囲み（`Document::footnotes` の中の位置の列）。
    Footnotes(Vec<usize>),
}

/// 見出し（設計書 7 章「目次と見出し」）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Heading {
    /// 見出しの深さ（1〜3）。
    pub level: u8,
    /// 見出しの番号。
    pub number: Option<Vec<u8>>,
    /// 見出しの文字列（番号を除いた生の UTF-8）。
    pub text: Vec<u8>,
    /// 節の ID（`sec-`）。
    pub id: Id,
}

/// 節（見出しと、次の見出しまでのブロック）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Section {
    /// 見出し。最初の見出しより前のブロックを入れる節では `None`。
    pub heading: Option<Heading>,
    /// ブロックの列。
    pub blocks: Vec<Block>,
}

/// 数式（設計書 5 章「変換の出力」の `math`）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MathItem {
    /// 別行数式か。
    pub display: bool,
    /// TeX。組み立てに失敗したら `None`（画像にする）。
    pub tex: Option<Vec<u8>>,
    /// 数式の字形と範囲。
    pub span: MathSpan,
    /// 別行数式の ID（式の番号から作る）。
    pub id: Option<Id>,
}

/// 図か、画像にする表の種類。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FigureKind {
    /// 図。
    Figure,
    /// 画像にする表。
    TableImage,
}

/// 図か、画像にする表（設計書 5 章「変換の出力」の `figures`）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FigureItem {
    /// 種類。
    pub kind: FigureKind,
    /// 範囲と番号。
    pub region: Region,
    /// ID（`fig-` か `tab-`）。キャプションのない図では `None`。
    pub id: Option<Id>,
    /// キャプション。
    pub caption: Vec<Inline>,
    /// `alt` に入れるキャプションの生の文字列。
    pub alt: Vec<u8>,
}

/// 表のセルの中身の横のそろえ方（設計書 7 章「HTML の表にする条件」の 7）。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum CellAlign {
    /// 左にそろえる。
    #[default]
    Left,
    /// 中央にそろえる。
    Center,
    /// 右にそろえる。
    Right,
}

/// 表のセルの周りに引く罫線（設計書 7 章「HTML の表にする条件」の 9）。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct CellRules {
    /// 左の縦の罫線。
    pub left: bool,
    /// 右の縦の罫線。
    pub right: bool,
    /// 下の、表の幅に届かない水平の罫線（`\cmidrule`）。
    pub below: bool,
    /// 下の罫線が、同じ行のほかのセルの下にも続くか（両端を短くしない）。
    pub below_joined: bool,
}

/// HTML の表のセル。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TableCell {
    /// 1 以上で、表の列の数以下。
    pub colspan: u32,
    /// 1 以上で、このセルの行から表の最後の行までの行の数以下。
    pub rowspan: u32,
    /// 横のそろえ方。
    pub align: CellAlign,
    /// セルの周りの罫線。
    pub rules: CellRules,
    /// セルの中身。
    pub content: Vec<Inline>,
}

/// HTML の表の行。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TableRow {
    /// 見出しの行（`<thead>`）か。
    pub header: bool,
    /// 前の行との間に、表の幅いっぱいの罫線があるか。
    pub rule_above: bool,
    /// その罫線が太い（0.6 pt 以上）か。
    pub heavy_rule_above: bool,
    /// セル。
    pub cells: Vec<TableCell>,
}

/// HTML の表（設計書 7 章「HTML の表にする条件」）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TableItem {
    /// ID（`tab-`）。
    pub id: Option<Id>,
    /// キャプション。
    pub caption: Vec<Inline>,
    /// PDF でキャプションが表の下にあるか（キャプションを表の後ろに書く）。
    pub caption_below: bool,
    /// 列の数。
    pub columns: u32,
    /// PDF で行の間隔が詰まっている（行のベースラインの差がフォントサイズの 1.17 倍未満）か。
    pub compact: bool,
    /// PDF で表の最初と最後の幅いっぱいの罫線が細い（0.6 pt 未満）か。
    pub thin_frame: bool,
    /// 行。見出しの行（`header` が真）は先頭にまとめる。
    pub rows: Vec<TableRow>,
}

/// [`crate::tables::build_table`] が作る、セルの中身がまだ行の列のままの表の行。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DraftTableRow {
    /// 見出しの行（`<thead>`）か。見出しの行は先頭にまとめる。
    pub header: bool,
    /// 前の行との間に、表の幅いっぱいの罫線があるか。
    pub rule_above: bool,
    /// その罫線が太い（0.6 pt 以上）か。
    pub heavy_rule_above: bool,
    /// セル。
    pub cells: Vec<DraftTableCell>,
}

/// [`DraftTableRow`] のセル。中身の字形の番号を残し、呼び出し側が数式を TeX にできるようにする。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DraftTableCell {
    /// 1 以上で、表の列の数以下。
    pub colspan: u32,
    /// 1 以上で、このセルの行から表の最後の行までの行の数以下。
    pub rowspan: u32,
    /// 横のそろえ方。
    pub align: CellAlign,
    /// セルの周りの罫線。
    pub rules: CellRules,
    /// セルの中の字形の行（空のセルでは行が空）。
    pub group: LineGroup,
}

/// [`crate::tables::build_table`] の結果。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TableContent {
    /// HTML の表にできた。
    Cells {
        /// 列の数。
        columns: u32,
        /// PDF で行の間隔が詰まっているか（[`TableItem::compact`]）。
        compact: bool,
        /// PDF で表の上下の罫線が細いか（[`TableItem::thin_frame`]）。
        thin_frame: bool,
        /// 行。セルの中身は、`lib.rs` の流れで [`crate::math::find_inline`]、[`crate::math::assemble`]、
        /// [`crate::paragraph::inlines`] を通して [`Inline`] にする。
        rows: Vec<DraftTableRow>,
    },
    /// セルの境界を見分けられないので画像にする。
    Image,
}

/// 参考文献の項目。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Reference {
    /// ID（`bib-`）。
    pub id: Id,
    /// ラベル（`[12]` など。ラベルのない形式では空）。
    pub label: Vec<u8>,
    /// ラベルが PDF に刷られておらず、コアが作ったものか（[`crate::refs::label_unlabeled`]）。
    pub label_generated: bool,
    /// 本文。
    pub body: Vec<Inline>,
}

/// 脚注（設計書 7 章「脚注」）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Footnote {
    /// ID（`fn-`）。
    pub id: Id,
    /// 記号（生の UTF-8。記号のない脚注では空）。
    pub label: Vec<u8>,
    /// 脚注のあるページ。
    pub page: usize,
    /// 本文。
    pub body: Vec<Inline>,
}

/// 除いた字形の数（設計書 5 章「コアの型」の表の種類ごと）。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ExcludedCounts {
    /// 抽出 Worker が Glyph にしなかった字形（PageInfo の `skipped` の合計）。
    pub skipped_by_extractor: u64,
    /// ページの外にある字形。
    pub outside_page: u64,
    /// ヘッダー、フッター、ページ番号。
    pub furniture: u64,
    /// 論文に刷られた目次（設計書 7 章「刷られた目次」）。
    pub contents: u64,
    /// 図、画像にする表、TeX の組み立てに失敗した数式の範囲にある字形。
    pub in_regions: u64,
}

impl ExcludedCounts {
    /// 合計。
    pub fn total(&self) -> u64 {
        self.skipped_by_extractor
            .saturating_add(self.outside_page)
            .saturating_add(self.furniture)
            .saturating_add(self.contents)
            .saturating_add(self.in_regions)
    }
}

/// 文書のモデル（設計書 5 章「コアの型」の Document）。[`crate::html::render_document`] の入力。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Document {
    /// 題名（生の UTF-8）。
    pub title: Vec<u8>,
    /// 著者（生の UTF-8）。
    pub authors: Vec<u8>,
    /// 題名の脚注（`footnotes` の中の位置の列）。HTML の先頭に置く。
    pub title_notes: Vec<usize>,
    /// 概要のブロック。
    pub abstract_blocks: Vec<Block>,
    /// 節の列（深さを持つ平たい列）。
    pub sections: Vec<Section>,
    /// 数式。
    pub math: Vec<MathItem>,
    /// 図と、画像にする表。
    pub figures: Vec<FigureItem>,
    /// HTML の表。
    pub tables: Vec<TableItem>,
    /// 参考文献の項目。
    pub references: Vec<Reference>,
    /// 脚注（題名の脚注と本文の脚注）。
    pub footnotes: Vec<Footnote>,
    /// 字形の数（Glyph の数）。
    pub glyph_count: u64,
    /// 除いた字形の数。
    pub excluded: ExcludedCounts,
}
