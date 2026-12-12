//! 字形のフォントの種類と、字形から TeX のコマンドを引く補正表と対応表（設計書 7 章「数式の字形の見分け方」
//! 「TeX の組み立て」の 10、ADR-0004）。
//!
//! 補正表は、フォントの種類と字形の文字の組で引き、ToUnicode で記号が ASCII の文字に割り当てられた字形を直す。
//! 対応表は、字形の Unicode（pdf.js が ToUnicode から求めたもの）で引く。

use crate::types::{Font, MathClass};

/// 字形のフォントの種類。Font の `math_class` と、フォント名の先頭と、斜体と太字のビットから決める。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FontKind {
    /// 数式の斜体（CMMI など）。
    MathItalic,
    /// 記号。`cmsy` は Computer Modern の記号のフォント（CMSY、CMBSY、LMMathSymbols、lmsy）か。
    /// CMSY は ToUnicode で筆記体を ASCII の英字に割り当てるので、補正表で扱いを分ける。
    Symbol {
        /// Computer Modern の記号のフォントか。
        cmsy: bool,
    },
    /// 大きな記号（CMEX など）。
    LargeSymbol,
    /// 黒板太字（MSBM）。
    Blackboard,
    /// AMS の記号（MSAM）。
    AmsSymbol,
    /// 筆記体（RSFS、EUSM）。
    Script,
    /// フラクトゥール（EUFM）。
    Fraktur,
    /// 数式のフォントでない太字（CMBX、または Font の太字のビット）。
    Bold,
    /// 数式のフォントでない斜体（本文の斜体）。
    BodyItalic,
    /// 数式のフォントでない立体（本文の立体と CMR）。`cmr` は名前が `CMR` で始まるか。
    BodyUpright {
        /// 名前が `CMR` で始まるか。
        cmr: bool,
    },
}

fn starts_with_any(name: &[u8], prefixes: &[&[u8]]) -> bool {
    prefixes.iter().any(|p| name.starts_with(p))
}

/// フォントの種類を決める。
pub fn font_kind(font: Option<&Font>) -> FontKind {
    let Some(font) = font else {
        return FontKind::BodyUpright { cmr: false };
    };
    match font.math_class {
        MathClass::MathItalic => FontKind::MathItalic,
        MathClass::Symbol => FontKind::Symbol {
            cmsy: starts_with_any(&font.name, &[b"CMSY", b"CMBSY", b"LMMathSymbols", b"lmsy"]),
        },
        MathClass::LargeSymbol => FontKind::LargeSymbol,
        MathClass::Blackboard => FontKind::Blackboard,
        MathClass::AmsSymbol => FontKind::AmsSymbol,
        MathClass::Script => FontKind::Script,
        MathClass::Fraktur => FontKind::Fraktur,
        MathClass::None => {
            if font.bold() || font.name.starts_with(b"CMBX") {
                FontKind::Bold
            } else if font.italic() {
                FontKind::BodyItalic
            } else {
                FontKind::BodyUpright {
                    cmr: font.name.starts_with(b"CMR"),
                }
            }
        }
    }
}

impl FontKind {
    /// 数式のフォントか（`math_class` が「なし」でない）。
    pub fn is_math(self) -> bool {
        !matches!(
            self,
            FontKind::Bold | FontKind::BodyItalic | FontKind::BodyUpright { .. }
        )
    }
}

/// 大きさを決めた区切りの大きさ（`\bigl`、`\Bigl`、`\biggl`、`\Biggl`）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DelimSize {
    /// `\bigl`。
    Big1,
    /// `\Bigl`。
    Big2,
    /// `\biggl`。
    Big3,
    /// `\Biggl`。
    Big4,
}

/// 字形を TeX にした結果。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sym {
    /// 数式のモードでそのまま書く ASCII の 1 文字。
    Char(u8),
    /// `\` を前に付けて書く ASCII の 1 文字（`\{`、`\%`、`\|` など）。
    Escaped(u8),
    /// 許可リストのコマンド（`alpha`、`leq` など）。
    Cmd(&'static [u8]),
    /// 大きな演算子（`sum`、`int` など）。上下と右肩に添字が付く。
    LargeOp(&'static [u8]),
    /// 区切り（種類、左か、大きさ）。
    Delim(crate::math::tex::Delim, bool, DelimSize),
    /// アクセントの字形（`hat` など）。真下の字形に付ける。
    Accent(&'static [u8]),
    /// 根号の字形。
    Radical,
    /// 字体のコマンドで包む英字（`mathbb`、`mathcal` など）。
    Styled(&'static [u8], u8),
    /// 対応表にない字形。Unicode の文字のまま `\text{…}` で包む。
    Text,
    /// 組み立てを打ち切る字形（補正表にない CMEX の字形、補正表にない CMSY の ASCII の字形、`^`、`~`）。
    Fail,
}

use crate::math::tex::Delim;

/// CMEX の文字コード（ToUnicode に項目がないとき、pdf.js は文字コードをそのまま文字にして返す）と区切り。
///
/// pdfTeX 1.40.29 で作った確認用の PDF（fixtures/pdf/math-cm.pdf）で、`\left(` が U+0010、`\right)` が U+0011、
/// pmatrix の括弧が U+0012 と U+0013、`\left[` が `h`（0x68）、`\left\{` が U+001A、cases の `{` が `(`（0x28）として返った
/// （実測、2026-12-04）。表のほかの値は cmex10 の文字の配置（Knuth の Computer Modern の CMEX の表）から引いた。
const CMEX_DELIMS: &[(u8, Delim, bool, DelimSize)] = &[
    (0x00, Delim::Paren, true, DelimSize::Big1),
    (0x01, Delim::Paren, false, DelimSize::Big1),
    (0x02, Delim::Bracket, true, DelimSize::Big1),
    (0x03, Delim::Bracket, false, DelimSize::Big1),
    (0x04, Delim::Floor, true, DelimSize::Big1),
    (0x05, Delim::Floor, false, DelimSize::Big1),
    (0x06, Delim::Ceil, true, DelimSize::Big1),
    (0x07, Delim::Ceil, false, DelimSize::Big1),
    (0x08, Delim::Brace, true, DelimSize::Big1),
    (0x09, Delim::Brace, false, DelimSize::Big1),
    (0x0A, Delim::Angle, true, DelimSize::Big1),
    (0x0B, Delim::Angle, false, DelimSize::Big1),
    (0x10, Delim::Paren, true, DelimSize::Big2),
    (0x11, Delim::Paren, false, DelimSize::Big2),
    (0x12, Delim::Paren, true, DelimSize::Big3),
    (0x13, Delim::Paren, false, DelimSize::Big3),
    (0x14, Delim::Bracket, true, DelimSize::Big3),
    (0x15, Delim::Bracket, false, DelimSize::Big3),
    (0x16, Delim::Floor, true, DelimSize::Big3),
    (0x17, Delim::Floor, false, DelimSize::Big3),
    (0x18, Delim::Ceil, true, DelimSize::Big3),
    (0x19, Delim::Ceil, false, DelimSize::Big3),
    (0x1A, Delim::Brace, true, DelimSize::Big3),
    (0x1B, Delim::Brace, false, DelimSize::Big3),
    (0x1C, Delim::Angle, true, DelimSize::Big3),
    (0x1D, Delim::Angle, false, DelimSize::Big3),
    (0x20, Delim::Paren, true, DelimSize::Big4),
    (0x21, Delim::Paren, false, DelimSize::Big4),
    (0x22, Delim::Bracket, true, DelimSize::Big4),
    (0x23, Delim::Bracket, false, DelimSize::Big4),
    (0x24, Delim::Floor, true, DelimSize::Big4),
    (0x25, Delim::Floor, false, DelimSize::Big4),
    (0x26, Delim::Ceil, true, DelimSize::Big4),
    (0x27, Delim::Ceil, false, DelimSize::Big4),
    (0x28, Delim::Brace, true, DelimSize::Big4),
    (0x29, Delim::Brace, false, DelimSize::Big4),
    (0x2A, Delim::Angle, true, DelimSize::Big4),
    (0x2B, Delim::Angle, false, DelimSize::Big4),
    (0x44, Delim::Angle, true, DelimSize::Big2),
    (0x45, Delim::Angle, false, DelimSize::Big2),
    (0x68, Delim::Bracket, true, DelimSize::Big2),
    (0x69, Delim::Bracket, false, DelimSize::Big2),
    (0x6A, Delim::Floor, true, DelimSize::Big2),
    (0x6B, Delim::Floor, false, DelimSize::Big2),
    (0x6C, Delim::Ceil, true, DelimSize::Big2),
    (0x6D, Delim::Ceil, false, DelimSize::Big2),
    (0x6E, Delim::Brace, true, DelimSize::Big2),
    (0x6F, Delim::Brace, false, DelimSize::Big2),
];

/// CMEX の文字コードと大きな演算子。小さいもの（インライン数式）と大きいもの（別行数式）の 2 つずつ。
///
/// 実測（2026-12-04、fixtures/pdf/math-cm.pdf）では、`P` と `X` が ∑、`Q` と `Y` が ∏、`R` と `Z` が ∫、
/// `[` が ⋃、`\` が ⋂、`I` が ∮ として返った。表のほかの値は cmex10 の文字の配置から引いた。
const CMEX_OPS: &[(u8, &[u8])] = &[
    (b'F', b"bigsqcup"),
    (b'G', b"bigsqcup"),
    (b'H', b"oint"),
    (b'I', b"oint"),
    (b'J', b"bigodot"),
    (b'K', b"bigodot"),
    (b'L', b"bigoplus"),
    (b'M', b"bigoplus"),
    (b'N', b"bigotimes"),
    (b'O', b"bigotimes"),
    (b'P', b"sum"),
    (b'Q', b"prod"),
    (b'R', b"int"),
    (b'S', b"bigcup"),
    (b'T', b"bigcap"),
    (b'U', b"biguplus"),
    (b'V', b"bigwedge"),
    (b'W', b"bigvee"),
    (b'X', b"sum"),
    (b'Y', b"prod"),
    (b'Z', b"int"),
    (b'[', b"bigcup"),
    (b'\\', b"bigcap"),
    (b']', b"biguplus"),
    (b'^', b"bigwedge"),
    (b'_', b"bigvee"),
    (b'`', b"coprod"),
    (b'a', b"coprod"),
];

/// CMEX の根号（`p`〜`s`、0x70〜0x73）。
const CMEX_RADICALS: &[u8] = b"pqrs";

/// TeX Live の pdfTeX が CMEX に付ける ToUnicode（`TeX-cmex10-builtin`）の、異体字セレクター（U+FE01〜U+FE04）付きの
/// 文字と文字コードの組（文字コード、基の文字、セレクターの番号）。セレクターの番号が大きさの段を表す。
///
/// ReMemSplat（arXiv 2612.17335v1）の PDF の CMEX10 の ToUnicode で、`\bigl(` が U+0028 U+FE01、`\sum`（別行数式）が
/// U+2211 U+FE02 として返った（2026-12-12 に PyMuPDF で ToUnicode を読み、pdf.js の抽出でも同じ文字列を確かめた）。
/// 文字コードに戻して、ToUnicode のない CMEX と同じ補正表（[`CMEX_DELIMS`]、[`CMEX_OPS`]、[`CMEX_RADICALS`]）で引く。
const CMEX_UNICODE_VS: &[(u8, char, u8)] = &[
    (0x00, '(', 1),
    (0x01, ')', 1),
    (0x02, '[', 1),
    (0x03, ']', 1),
    (0x04, '⌊', 1),
    (0x05, '⌋', 1),
    (0x06, '⌈', 1),
    (0x07, '⌉', 1),
    (0x08, '{', 1),
    (0x09, '}', 1),
    (0x0A, '⟨', 1),
    (0x0B, '⟩', 1),
    (0x10, '(', 2),
    (0x11, ')', 2),
    (0x12, '(', 3),
    (0x13, ')', 3),
    (0x14, '[', 3),
    (0x15, ']', 3),
    (0x16, '⌊', 3),
    (0x17, '⌋', 3),
    (0x18, '⌈', 3),
    (0x19, '⌉', 3),
    (0x1A, '{', 3),
    (0x1B, '}', 3),
    (0x1C, '⟨', 3),
    (0x1D, '⟩', 3),
    (0x20, '(', 4),
    (0x21, ')', 4),
    (0x22, '[', 4),
    (0x23, ']', 4),
    (0x24, '⌊', 4),
    (0x25, '⌋', 4),
    (0x26, '⌈', 4),
    (0x27, '⌉', 4),
    (0x28, '{', 4),
    (0x29, '}', 4),
    (0x2A, '⟨', 4),
    (0x2B, '⟩', 4),
    (0x44, '⟨', 2),
    (0x45, '⟩', 2),
    (0x46, '⨆', 1),
    (0x47, '⨆', 2),
    (0x48, '∮', 1),
    (0x49, '∮', 2),
    (0x4A, '⨀', 1),
    (0x4B, '⨀', 2),
    (0x4C, '⨁', 1),
    (0x4D, '⨁', 2),
    (0x4E, '⨂', 1),
    (0x4F, '⨂', 2),
    (0x50, '∑', 1),
    (0x51, '∏', 1),
    (0x52, '∫', 1),
    (0x53, '⋃', 1),
    (0x54, '⋂', 1),
    (0x55, '⨄', 1),
    (0x56, '⋀', 1),
    (0x57, '⋁', 1),
    (0x58, '∑', 2),
    (0x59, '∏', 2),
    (0x5A, '∫', 2),
    (0x5B, '⋃', 2),
    (0x5C, '⋂', 2),
    (0x5D, '⨄', 2),
    (0x5E, '⋀', 2),
    (0x5F, '⋁', 2),
    (0x60, '∐', 1),
    (0x61, '∐', 2),
    (0x68, '[', 2),
    (0x69, ']', 2),
    (0x6A, '⌊', 2),
    (0x6B, '⌋', 2),
    (0x6C, '⌈', 2),
    (0x6D, '⌉', 2),
    (0x6E, '{', 2),
    (0x6F, '}', 2),
    (0x70, '√', 1),
    (0x71, '√', 2),
    (0x72, '√', 3),
    (0x73, '√', 4),
];

/// CMEX の字形の文字列が、異体字セレクター付きの ToUnicode の文字（[`CMEX_UNICODE_VS`]）なら、その文字コード。
pub fn cmex_code_from_variation(text: &[u8]) -> Option<u8> {
    let s = core::str::from_utf8(text).ok()?;
    let mut it = s.chars();
    let (base, vs, rest) = (it.next()?, it.next()?, it.next());
    if rest.is_some() {
        return None;
    }
    let n = u32::from(vs).checked_sub(0xFE00)?;
    let n = u8::try_from(n).ok()?;
    CMEX_UNICODE_VS
        .iter()
        .find(|(_, b, k)| *b == base && *k == n)
        .map(|(code, _, _)| *code)
}

/// Unicode の大きな演算子（ToUnicode のあるフォントと、StandardSymL などの記号のフォントで使う）。
const UNICODE_OPS: &[(char, &[u8])] = &[
    ('∑', b"sum"),
    ('∏', b"prod"),
    ('∐', b"coprod"),
    ('∫', b"int"),
    ('∮', b"oint"),
    ('⋃', b"bigcup"),
    ('⋂', b"bigcap"),
    ('⋁', b"bigvee"),
    ('⋀', b"bigwedge"),
    ('⨁', b"bigoplus"),
    ('⨂', b"bigotimes"),
    ('⨀', b"bigodot"),
    ('⨄', b"biguplus"),
    ('⨆', b"bigsqcup"),
];

/// Unicode の区切り（ToUnicode のある CMEX の字形で使う。大きさは分からないので `\Bigl` にする）。
const UNICODE_DELIMS: &[(char, Delim, bool)] = &[
    ('⟨', Delim::Angle, true),
    ('⟩', Delim::Angle, false),
    ('⌊', Delim::Floor, true),
    ('⌋', Delim::Floor, false),
    ('⌈', Delim::Ceil, true),
    ('⌉', Delim::Ceil, false),
    ('{', Delim::Brace, true),
    ('}', Delim::Brace, false),
];

/// アクセントの字形（設計書 7 章「TeX の組み立て」の 6）。
/// 実測（2026-12-04、fixtures/pdf/math-cm.pdf）では、CMR10 の ˆ（U+02C6）、˜（U+02DC）、¯（U+00AF）、˙（U+02D9）、
/// ¨（U+00A8）と、CMMI10 の ⃗（U+20D7）が返った。
const ACCENTS: &[(char, &[u8])] = &[
    ('\u{02C6}', b"hat"),
    ('\u{02DC}', b"tilde"),
    ('\u{00AF}', b"bar"),
    ('\u{02C9}', b"bar"),
    ('\u{02D9}', b"dot"),
    ('\u{00A8}', b"ddot"),
    ('\u{20D7}', b"vec"),
    ('\u{00B4}', b"acute"),
    ('\u{02CA}', b"acute"),
    ('\u{02CB}', b"grave"),
    ('\u{02D8}', b"breve"),
    ('\u{02C7}', b"check"),
];

/// 対応表のうち、Unicode の文字からコマンドを引く部分（設計書 7 章「TeX の組み立て」の 10）。
const UNICODE_COMMANDS: &[(char, &[u8])] = &[
    // ギリシャ文字の小文字
    ('α', b"alpha"),
    ('β', b"beta"),
    ('γ', b"gamma"),
    ('δ', b"delta"),
    ('ε', b"varepsilon"),
    ('ϵ', b"epsilon"),
    ('ζ', b"zeta"),
    ('η', b"eta"),
    ('θ', b"theta"),
    ('ϑ', b"vartheta"),
    ('ι', b"iota"),
    ('κ', b"kappa"),
    ('λ', b"lambda"),
    ('μ', b"mu"),
    // TeX Live の pdfTeX の CMMI の ToUnicode は μ を U+00B5（マイクロ記号）にする（ReMemSplat、arXiv 2612.17335v1、2026-12-12）。
    ('\u{00B5}', b"mu"),
    ('ν', b"nu"),
    ('ξ', b"xi"),
    ('π', b"pi"),
    ('ϖ', b"varpi"),
    ('ρ', b"rho"),
    ('ϱ', b"varrho"),
    ('σ', b"sigma"),
    ('ς', b"varsigma"),
    ('τ', b"tau"),
    ('υ', b"upsilon"),
    ('φ', b"varphi"),
    ('ϕ', b"phi"),
    ('χ', b"chi"),
    ('ψ', b"psi"),
    ('ω', b"omega"),
    // ギリシャ文字の大文字（英字と同じ形のものは英字にする）
    ('Γ', b"Gamma"),
    ('Δ', b"Delta"),
    // 同じく、CMR の Δ と Ω を U+2206（増分）と U+2126（オーム記号）にする（同）。
    ('\u{2206}', b"Delta"),
    ('Θ', b"Theta"),
    ('Λ', b"Lambda"),
    ('Ξ', b"Xi"),
    ('Π', b"Pi"),
    ('Σ', b"Sigma"),
    ('Υ', b"Upsilon"),
    ('Φ', b"Phi"),
    ('Ψ', b"Psi"),
    ('Ω', b"Omega"),
    ('\u{2126}', b"Omega"),
    // 関係
    ('≤', b"leq"),
    ('≥', b"geq"),
    ('≠', b"neq"),
    ('≈', b"approx"),
    ('≡', b"equiv"),
    ('∼', b"sim"),
    ('≃', b"simeq"),
    ('≅', b"cong"),
    ('∝', b"propto"),
    ('∈', b"in"),
    ('∉', b"notin"),
    ('∋', b"ni"),
    ('⊂', b"subset"),
    ('⊃', b"supset"),
    ('⊆', b"subseteq"),
    ('⊇', b"supseteq"),
    ('≪', b"ll"),
    ('≫', b"gg"),
    ('≺', b"prec"),
    ('≻', b"succ"),
    ('⪯', b"preceq"),
    ('⪰', b"succeq"),
    ('⊥', b"perp"),
    ('∣', b"mid"),
    ('∥', b"parallel"),
    ('⊨', b"models"),
    ('⊢', b"vdash"),
    ('→', b"to"),
    ('←', b"leftarrow"),
    ('↔', b"leftrightarrow"),
    ('⇒', b"Rightarrow"),
    ('⇐', b"Leftarrow"),
    ('⇔', b"Leftrightarrow"),
    ('↦', b"mapsto"),
    ('⟶', b"longrightarrow"),
    ('⟹', b"Longrightarrow"),
    ('↑', b"uparrow"),
    ('↓', b"downarrow"),
    // 演算
    ('×', b"times"),
    ('÷', b"div"),
    ('±', b"pm"),
    ('∓', b"mp"),
    ('·', b"cdot"),
    ('⋅', b"cdot"),
    ('∗', b"ast"),
    ('⋆', b"star"),
    ('∘', b"circ"),
    ('•', b"bullet"),
    ('∙', b"bullet"),
    ('∪', b"cup"),
    ('∩', b"cap"),
    ('∖', b"setminus"),
    ('∧', b"wedge"),
    ('∨', b"vee"),
    ('⊕', b"oplus"),
    ('⊗', b"otimes"),
    ('⊙', b"odot"),
    // そのほか
    ('∞', b"infty"),
    ('∂', b"partial"),
    ('∇', b"nabla"),
    ('∀', b"forall"),
    ('∃', b"exists"),
    ('∅', b"emptyset"),
    ('¬', b"neg"),
    ('…', b"ldots"),
    ('⋯', b"cdots"),
    ('⋮', b"vdots"),
    ('⋱', b"ddots"),
    ('ℵ', b"aleph"),
    ('ℏ', b"hbar"),
    ('ℓ', b"ell"),
    ('ℜ', b"Re"),
    ('ℑ', b"Im"),
    ('℘', b"wp"),
    ('∠', b"angle"),
    ('⊤', b"top"),
    ('′', b"prime"),
    ('⟨', b"langle"),
    ('⟩', b"rangle"),
    ('⌊', b"lfloor"),
    ('⌋', b"rfloor"),
    ('⌈', b"lceil"),
    ('⌉', b"rceil"),
];

/// 黒板太字の Unicode の文字（ℝ など）と英字。
const DOUBLE_STRUCK: &[(char, u8)] = &[
    ('ℕ', b'N'),
    ('ℤ', b'Z'),
    ('ℚ', b'Q'),
    ('ℝ', b'R'),
    ('ℂ', b'C'),
    ('ℙ', b'P'),
    ('ℍ', b'H'),
];

/// 演算子の名前（設計書 7 章「TeX の組み立て」の 7）。
pub const OPERATOR_NAMES: &[&[u8]] = &[
    b"min", b"max", b"lim", b"sup", b"inf", b"arg", b"det", b"exp", b"log", b"ln", b"sin", b"cos",
    b"tan", b"sinh", b"cosh", b"tanh", b"dim", b"ker", b"argmin", b"argmax",
];

/// 演算子の名前か。
pub fn is_operator_name(s: &[u8]) -> bool {
    OPERATOR_NAMES.contains(&s)
}

/// 文字列がちょうど 1 文字なら、その文字。
pub fn single_char(text: &[u8]) -> Option<char> {
    let s = core::str::from_utf8(text).ok()?;
    let mut it = s.chars();
    let c = it.next()?;
    if it.next().is_some() { None } else { Some(c) }
}

/// Unicode の数学の記号か（設計書 7 章「数式の字形の見分け方」の 2 つ目）。
/// U+2200〜U+22FF、U+27C0〜U+27EF、U+1D400〜U+1D7FF に、矢印（U+2190〜U+21FF）、
/// 補助の数学の記号（U+2980〜U+29FF、U+2A00〜U+2AFF）を加えた。
pub fn is_math_unicode(c: char) -> bool {
    let u = u32::from(c);
    (0x2200..=0x22FF).contains(&u)
        || (0x27C0..=0x27EF).contains(&u)
        || (0x1D400..=0x1D7FF).contains(&u)
        || (0x2190..=0x21FF).contains(&u)
        || (0x2980..=0x2AFF).contains(&u)
}

/// 関係か演算の記号か（`=`、`<`、`+` など）。数式の範囲を広げるときと、本文の斜体の 1 文字の判定に使う。
pub fn is_relation_or_operator(c: char) -> bool {
    if matches!(
        c,
        '=' | '<' | '>' | '+' | '-' | '−' | '/' | '*' | '×' | '·' | '±'
    ) {
        return true;
    }
    command_class_of(c).is_some_and(|k| k != crate::math::tex::CLASS_ORD)
}

/// 関係の記号か（`=`、`<`、`>`、`\leq` など。演算の記号は含めない）。別行数式を aligned にまとめるときに使う。
pub fn is_relation(c: char) -> bool {
    matches!(c, '=' | '<' | '>')
        || command_class_of(c).is_some_and(|k| k == crate::math::tex::CLASS_REL)
}

/// Unicode の文字の対応表のコマンドの種類（[`crate::math::tex::command_class`]）。対応表になければ `None`。
fn command_class_of(c: char) -> Option<u8> {
    let name = unicode_command(c)?;
    crate::math::tex::command_index(name).map(crate::math::tex::command_class)
}

/// アクセントの字形なら、そのコマンド。
pub fn accent_command(c: char) -> Option<&'static [u8]> {
    ACCENTS.iter().find(|(a, _)| *a == c).map(|(_, n)| *n)
}

/// Unicode の文字の対応表のコマンド。
pub fn unicode_command(c: char) -> Option<&'static [u8]> {
    UNICODE_COMMANDS
        .iter()
        .find(|(a, _)| *a == c)
        .map(|(_, n)| *n)
}

/// 大きな演算子の Unicode の文字なら、そのコマンド。
pub fn unicode_large_op(c: char) -> Option<&'static [u8]> {
    UNICODE_OPS.iter().find(|(a, _)| *a == c).map(|(_, n)| *n)
}

/// 大きな演算子（`\sum`、`\int` など）のコマンドの名前か。
pub fn is_large_op_name(s: &[u8]) -> bool {
    CMEX_OPS.iter().any(|(_, n)| *n == s) || UNICODE_OPS.iter().any(|(_, n)| *n == s)
}

/// 補正表と対応表で、字形を TeX にする（設計書 7 章「TeX の組み立て」の 10）。
///
/// 英字の続き（`\text{…}`、`\mathrm{…}`、演算子の名前）と、数式の字形とした本文の斜体の英字は、
/// 呼び出し側（[`crate::math::build`]）が先に扱う。ここでは 1 つの字形だけを見る。
pub fn lookup(kind: FontKind, text: &[u8]) -> Sym {
    let Some(c) = single_char(text) else {
        // 結合文字の付いた字形など、2 文字以上の字形。大きな記号は、異体字セレクター付きの ToUnicode の文字なら
        // 文字コードに戻して補正表で引き、ほかは包まずに失敗にする（ADR-0004）。
        return if kind == FontKind::LargeSymbol {
            cmex_code_from_variation(text).map_or(Sym::Fail, lookup_cmex_code)
        } else {
            Sym::Text
        };
    };
    // 1 段目：補正表（フォントの種類と字形の文字の組）。
    match kind {
        FontKind::LargeSymbol => return lookup_cmex(c),
        FontKind::Symbol { cmsy: true } if c.is_ascii() => {
            // `|`、`{`、`}` は、CMSY の `mid`（0x6A）、`braceleft`（0x66）、`braceright`（0x67）の字形の名前から
            // pdf.js が求めた文字で、文字コードそのものの値ではない（DPO の PDF で実測、2026-12-07）。
            // 文字コードそのものの値なら CMSY の 0x7B〜0x7D（¶、♣ など）にあたり、数式にはまず出ない。
            return match c {
                'A'..='Z' => Sym::Styled(b"mathcal", c as u8),
                '|' => Sym::Char(b'|'),
                '{' | '}' => Sym::Escaped(c as u8),
                _ => Sym::Fail,
            };
        }
        FontKind::Blackboard if c.is_ascii_alphabetic() => {
            return Sym::Styled(b"mathbb", c as u8);
        }
        FontKind::Fraktur if c.is_ascii_alphabetic() => {
            return Sym::Styled(b"mathfrak", c as u8);
        }
        // KaTeX の \mathscr は大文字だけを描く（KaTeX の docs/supported.md）。
        FontKind::Script if c.is_ascii_uppercase() => {
            return Sym::Styled(b"mathscr", c as u8);
        }
        _ => {}
    }
    // 2 段目：対応表（Unicode の文字）。
    if c == '√' {
        return Sym::Radical;
    }
    if let Some(name) = accent_command(c) {
        return Sym::Accent(name);
    }
    if let Some(name) = unicode_large_op(c) {
        return Sym::LargeOp(name);
    }
    if let Some((_, l)) = DOUBLE_STRUCK.iter().find(|(a, _)| *a == c) {
        return Sym::Styled(b"mathbb", *l);
    }
    if let Some(name) = unicode_command(c) {
        return Sym::Cmd(name);
    }
    match c {
        '\\' => Sym::Cmd(b"backslash"),
        '{' | '}' | '$' | '&' | '#' | '_' | '%' => Sym::Escaped(c as u8),
        '^' | '~' => Sym::Fail,
        '−' => Sym::Char(b'-'),
        '‖' => Sym::Escaped(b'|'),
        _ => {
            if c.is_ascii() && crate::math::tex::char_allowed(c as u8) {
                Sym::Char(c as u8)
            } else {
                Sym::Text
            }
        }
    }
}

fn lookup_cmex(c: char) -> Sym {
    if let Some(name) = unicode_large_op(c) {
        return Sym::LargeOp(name);
    }
    if c == '√' {
        return Sym::Radical;
    }
    if let Some((_, d, left)) = UNICODE_DELIMS.iter().find(|(a, _, _)| *a == c) {
        return Sym::Delim(*d, *left, DelimSize::Big2);
    }
    let Ok(b) = u8::try_from(u32::from(c)) else {
        return Sym::Fail;
    };
    lookup_cmex_code(b)
}

/// CMEX の文字コードを補正表で引く。
fn lookup_cmex_code(b: u8) -> Sym {
    if let Some((_, name)) = CMEX_OPS.iter().find(|(k, _)| *k == b) {
        return Sym::LargeOp(name);
    }
    if let Some((_, d, left, size)) = CMEX_DELIMS.iter().find(|(k, _, _, _)| *k == b) {
        return Sym::Delim(*d, *left, *size);
    }
    if CMEX_RADICALS.contains(&b) {
        return Sym::Radical;
    }
    Sym::Fail
}

/// CMEX の大きさを決めた区切りの字形の、ベースラインから下端までの深さ（フォントサイズの 10 分の 1 を単位にした値）。
/// cmex10 の字形の高さと深さの和（`\bigl` 1.2、`\Bigl` 1.8、`\biggl` 2.4、`\Biggl` 3.0 em）で、高さは 0.04 em しかないので
/// 和を深さとみなす（Knuth の Computer Modern の CMEX の表）。
/// 文字コードから大きさの分かる字形（補正表の [`CMEX_DELIMS`] にある文字）だけを返し、ToUnicode の `{`、`⟨` などは `None` を返す。
/// 異体字セレクター付きの ToUnicode の文字（[`CMEX_UNICODE_VS`]）は、文字コードに戻して引く。
pub fn cmex_delim_depth_tenths(text: &[u8]) -> Option<i64> {
    let b = match single_char(text) {
        Some(c) => u8::try_from(u32::from(c)).ok()?,
        None => cmex_code_from_variation(text)?,
    };
    let (_, _, _, size) = CMEX_DELIMS.iter().find(|(k, _, _, _)| *k == b)?;
    Some(match size {
        DelimSize::Big1 => 12,
        DelimSize::Big2 => 18,
        DelimSize::Big3 => 24,
        DelimSize::Big4 => 30,
    })
}

/// 区切りの大きさのコマンド（左か）。
pub fn sized_command(size: DelimSize, left: bool) -> &'static [u8] {
    match (size, left) {
        (DelimSize::Big1, true) => b"bigl",
        (DelimSize::Big1, false) => b"bigr",
        (DelimSize::Big2, true) => b"Bigl",
        (DelimSize::Big2, false) => b"Bigr",
        (DelimSize::Big3, true) => b"biggl",
        (DelimSize::Big3, false) => b"biggr",
        (DelimSize::Big4, true) => b"Biggl",
        (DelimSize::Big4, false) => b"Biggr",
    }
}

/// 表に書いたコマンドの名前をすべて返す（許可リストとの食い違いをテストで見つけるため）。
#[cfg(test)]
pub fn all_command_names() -> Vec<&'static [u8]> {
    let mut v: Vec<&'static [u8]> = Vec::new();
    v.extend(CMEX_OPS.iter().map(|(_, n)| *n));
    v.extend(UNICODE_OPS.iter().map(|(_, n)| *n));
    v.extend(ACCENTS.iter().map(|(_, n)| *n));
    v.extend(UNICODE_COMMANDS.iter().map(|(_, n)| *n));
    v.extend(OPERATOR_NAMES.iter().copied());
    v.extend([
        &b"mathbb"[..],
        b"mathcal",
        b"mathscr",
        b"mathfrak",
        b"mathrm",
        b"mathbf",
        b"backslash",
        b"overline",
    ]);
    for size in [
        DelimSize::Big1,
        DelimSize::Big2,
        DelimSize::Big3,
        DelimSize::Big4,
    ] {
        v.push(sized_command(size, true));
        v.push(sized_command(size, false));
    }
    v
}
