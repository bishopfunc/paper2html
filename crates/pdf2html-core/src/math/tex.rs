//! 組み上げた箱（[`Tree`]）から TeX のバイト列を書き出す関数と、TeX の検査
//! （設計書 7 章「TeX の組み立て」の 10、11、4 章「証明の対象のモジュール」、ADR-0006 の証明の候補 4）。
//!
//! 証明の対象の小さなモジュールなので、Aeneas が扱える書き方にする（設計書 4 章「証明の対象のモジュール」、15 章 U14）。
//! - 文字列は `String` ではなく `Vec<u8>` で持つ。
//! - イテレーターのアダプター、`HashMap`、`slice::sort`、`dyn Trait`、外部のクレートを使わない。
//! - 入れ子のループから `return` せず、外側のループへ `break` しない（ループは `while` と旗で抜ける）。
//! - 制約をかけないモジュールの関数を呼ばない（読むのは [`crate::limits`] の定数だけ）。
//!
//! 書き出しは、許可リストの中のコマンドと、許可した ASCII の文字と、エスケープした `\text{…}` の中身だけを出す。
//! そのため、書き出した TeX は [`check_tex`] を通る（proptest で確かめ、Phase 4 で証明の候補にする）。

use crate::limits;

/// 区切りの種類（`\left`、`\right`、`\Bigl` などに付ける記号。設計書 7 章「TeX の組み立て」の 9）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Delim {
    /// `(` と `)`。
    Paren,
    /// `[` と `]`。
    Bracket,
    /// `\{` と `\}`。
    Brace,
    /// `|`。
    Vert,
    /// `\|`。
    DoubleVert,
    /// `\langle` と `\rangle`。
    Angle,
    /// `\lfloor` と `\rfloor`。
    Floor,
    /// `\lceil` と `\rceil`。
    Ceil,
    /// 見えない区切り（`.`）。
    Blank,
}

/// 組み上げた箱の 1 つ。子は [`Tree::nodes`] の中の位置で指す。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Node {
    /// 空のグループ（`{}`）。添字の基準がないときに使う。
    Empty,
    /// 許可した ASCII の 1 文字（[`char_allowed`]）。
    Char(u8),
    /// 許可リストのコマンド（[`COMMANDS`] の中の位置）。
    Cmd(u16),
    /// `\` を前に付けて書く 1 文字（[`SYMBOL_COMMANDS`] の中の文字）。
    Escaped(u8),
    /// `\text{…}` の中身（PDF から来た生の UTF-8。書き出すときにエスケープする）。
    Text(Vec<u8>),
    /// `\texttt{…}` の中身（等幅のフォントの語。エスケープは [`Node::Text`] と同じ）。
    Mono(Vec<u8>),
    /// 子を左から順に並べたもの。
    Row(Vec<usize>),
    /// 引数を 1 つ取るコマンドと、その引数（`\mathbb{…}`、`\hat{…}`、`\overline{…}`、`\sqrt{…}` など）。
    Group(u16, usize),
    /// 分数（分子、分母）。
    Frac(usize, usize),
    /// 根号の指数つきの根号（指数、中身）。
    Root(usize, usize),
    /// 添字（基準、下付き、上付き）。
    Scripts(usize, Option<usize>, Option<usize>),
    /// `\left` と `\right` で囲んだもの（左の区切り、中身、右の区切り）。
    LeftRight(Delim, usize, Delim),
    /// 大きさを決めた区切り（`\Bigl` などのコマンドの位置、区切り、左か）。
    Sized(u16, Delim, bool),
    /// 揃えの位置（`&`）。`aligned` の行の中だけで使う。
    AlignMark,
    /// `\begin{aligned}` の行の列（各行は [`Node::Row`]）。
    Aligned(Vec<usize>),
    /// `\begin{cases}` の行の列（各行は [`Node::Row`] で、列の間に [`Node::AlignMark`] を置く）。
    Cases(Vec<usize>),
    /// `\overset{上}{下}`（上、下）。`\overset{\text{def}}{=}` のように関係の記号の上に置いた字。
    Overset(usize, usize),
}

/// 組み上げた箱の木。`nodes[root]` が数式の全体。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Tree {
    /// 箱の列。
    pub nodes: Vec<Node>,
    /// 根の位置。
    pub root: usize,
}

/// コマンドの種類：普通の記号。
pub const CLASS_ORD: u8 = 0;
/// コマンドの種類：関係の記号（前後に空白を入れ、`aligned` の `&` の位置の目印にする）。
pub const CLASS_REL: u8 = 1;
/// コマンドの種類：演算の記号（前後に空白を入れる）。
pub const CLASS_BIN: u8 = 2;

// 許可リスト（設計書 7 章「TeX の組み立て」の 11、ADR-0004）。
// 各コマンドが KaTeX で描けることは extension/test/integration/math-katex.test.ts が確かめる。
// そのテストはこのファイルの「許可リストの始まり」と「許可リストの終わり」の間を読むので、印の行を消さない。
// マクロの定義（\def など）、リンクと外部の参照（\href など）、HTML の属性（\html…）、\char は入れない。
/// 許可リストのコマンドの名前（`\` を除く）と種類。
pub const COMMANDS: &[(&[u8], u8)] = &[
    // 許可リストの始まり
    // 構造
    (b"frac", CLASS_ORD),
    (b"sqrt", CLASS_ORD),
    (b"overset", CLASS_ORD),
    (b"left", CLASS_ORD),
    (b"right", CLASS_ORD),
    (b"bigl", CLASS_ORD),
    (b"bigr", CLASS_ORD),
    (b"Bigl", CLASS_ORD),
    (b"Bigr", CLASS_ORD),
    (b"biggl", CLASS_ORD),
    (b"biggr", CLASS_ORD),
    (b"Biggl", CLASS_ORD),
    (b"Biggr", CLASS_ORD),
    (b"mathinner", CLASS_ORD),
    (b"begin", CLASS_ORD),
    (b"end", CLASS_ORD),
    (b"text", CLASS_ORD),
    (b"texttt", CLASS_ORD),
    (b"textbackslash", CLASS_ORD),
    (b"textasciicircum", CLASS_ORD),
    (b"textasciitilde", CLASS_ORD),
    // 字体
    (b"mathbb", CLASS_ORD),
    (b"mathcal", CLASS_ORD),
    (b"mathscr", CLASS_ORD),
    (b"mathfrak", CLASS_ORD),
    (b"mathrm", CLASS_ORD),
    (b"mathbf", CLASS_ORD),
    // アクセントと上線
    (b"hat", CLASS_ORD),
    (b"tilde", CLASS_ORD),
    (b"bar", CLASS_ORD),
    (b"dot", CLASS_ORD),
    (b"ddot", CLASS_ORD),
    (b"underbrace", CLASS_ORD),
    (b"overbrace", CLASS_ORD),
    (b"vec", CLASS_ORD),
    (b"acute", CLASS_ORD),
    (b"grave", CLASS_ORD),
    (b"breve", CLASS_ORD),
    (b"check", CLASS_ORD),
    (b"overline", CLASS_ORD),
    // 大きな演算子
    (b"sum", CLASS_ORD),
    (b"prod", CLASS_ORD),
    (b"coprod", CLASS_ORD),
    (b"int", CLASS_ORD),
    (b"oint", CLASS_ORD),
    (b"bigcup", CLASS_ORD),
    (b"bigcap", CLASS_ORD),
    (b"bigsqcup", CLASS_ORD),
    (b"bigvee", CLASS_ORD),
    (b"bigwedge", CLASS_ORD),
    (b"bigoplus", CLASS_ORD),
    (b"bigotimes", CLASS_ORD),
    (b"bigodot", CLASS_ORD),
    (b"biguplus", CLASS_ORD),
    // 演算子の名前（設計書 7 章「TeX の組み立て」の 7）
    (b"min", CLASS_ORD),
    (b"max", CLASS_ORD),
    (b"lim", CLASS_ORD),
    (b"sup", CLASS_ORD),
    (b"inf", CLASS_ORD),
    (b"arg", CLASS_ORD),
    (b"det", CLASS_ORD),
    (b"exp", CLASS_ORD),
    (b"log", CLASS_ORD),
    (b"ln", CLASS_ORD),
    (b"sin", CLASS_ORD),
    (b"cos", CLASS_ORD),
    (b"tan", CLASS_ORD),
    (b"sinh", CLASS_ORD),
    (b"cosh", CLASS_ORD),
    (b"tanh", CLASS_ORD),
    (b"dim", CLASS_ORD),
    (b"ker", CLASS_ORD),
    (b"argmin", CLASS_ORD),
    (b"argmax", CLASS_ORD),
    // ギリシャ文字
    (b"alpha", CLASS_ORD),
    (b"beta", CLASS_ORD),
    (b"gamma", CLASS_ORD),
    (b"delta", CLASS_ORD),
    (b"epsilon", CLASS_ORD),
    (b"varepsilon", CLASS_ORD),
    (b"zeta", CLASS_ORD),
    (b"eta", CLASS_ORD),
    (b"theta", CLASS_ORD),
    (b"vartheta", CLASS_ORD),
    (b"iota", CLASS_ORD),
    (b"kappa", CLASS_ORD),
    (b"lambda", CLASS_ORD),
    (b"mu", CLASS_ORD),
    (b"nu", CLASS_ORD),
    (b"xi", CLASS_ORD),
    (b"pi", CLASS_ORD),
    (b"varpi", CLASS_ORD),
    (b"rho", CLASS_ORD),
    (b"varrho", CLASS_ORD),
    (b"sigma", CLASS_ORD),
    (b"varsigma", CLASS_ORD),
    (b"tau", CLASS_ORD),
    (b"upsilon", CLASS_ORD),
    (b"phi", CLASS_ORD),
    (b"varphi", CLASS_ORD),
    (b"chi", CLASS_ORD),
    (b"psi", CLASS_ORD),
    (b"omega", CLASS_ORD),
    (b"Gamma", CLASS_ORD),
    (b"Delta", CLASS_ORD),
    (b"Theta", CLASS_ORD),
    (b"Lambda", CLASS_ORD),
    (b"Xi", CLASS_ORD),
    (b"Pi", CLASS_ORD),
    (b"Sigma", CLASS_ORD),
    (b"Upsilon", CLASS_ORD),
    (b"Phi", CLASS_ORD),
    (b"Psi", CLASS_ORD),
    (b"Omega", CLASS_ORD),
    // 関係
    (b"leq", CLASS_REL),
    (b"geq", CLASS_REL),
    (b"neq", CLASS_REL),
    (b"approx", CLASS_REL),
    (b"equiv", CLASS_REL),
    (b"sim", CLASS_REL),
    (b"simeq", CLASS_REL),
    (b"cong", CLASS_REL),
    (b"propto", CLASS_REL),
    (b"in", CLASS_REL),
    (b"notin", CLASS_REL),
    (b"ni", CLASS_REL),
    (b"subset", CLASS_REL),
    (b"supset", CLASS_REL),
    (b"subseteq", CLASS_REL),
    (b"supseteq", CLASS_REL),
    (b"ll", CLASS_REL),
    (b"gg", CLASS_REL),
    (b"prec", CLASS_REL),
    (b"succ", CLASS_REL),
    (b"preceq", CLASS_REL),
    (b"succeq", CLASS_REL),
    (b"perp", CLASS_REL),
    (b"mid", CLASS_REL),
    (b"parallel", CLASS_REL),
    (b"models", CLASS_REL),
    (b"vdash", CLASS_REL),
    (b"to", CLASS_REL),
    (b"leftarrow", CLASS_REL),
    (b"leftrightarrow", CLASS_REL),
    (b"Rightarrow", CLASS_REL),
    (b"Leftarrow", CLASS_REL),
    (b"Leftrightarrow", CLASS_REL),
    (b"mapsto", CLASS_REL),
    (b"longrightarrow", CLASS_REL),
    (b"Longrightarrow", CLASS_REL),
    (b"uparrow", CLASS_REL),
    (b"downarrow", CLASS_REL),
    // 演算
    (b"times", CLASS_BIN),
    (b"div", CLASS_BIN),
    (b"pm", CLASS_BIN),
    (b"mp", CLASS_BIN),
    (b"cdot", CLASS_BIN),
    (b"ast", CLASS_BIN),
    (b"star", CLASS_BIN),
    (b"circ", CLASS_BIN),
    (b"bullet", CLASS_BIN),
    (b"cup", CLASS_BIN),
    (b"cap", CLASS_BIN),
    (b"setminus", CLASS_BIN),
    (b"wedge", CLASS_BIN),
    (b"vee", CLASS_BIN),
    (b"oplus", CLASS_BIN),
    (b"otimes", CLASS_BIN),
    (b"odot", CLASS_BIN),
    // そのほかの記号
    (b"infty", CLASS_ORD),
    (b"partial", CLASS_ORD),
    (b"nabla", CLASS_ORD),
    (b"forall", CLASS_ORD),
    (b"exists", CLASS_ORD),
    (b"emptyset", CLASS_ORD),
    (b"neg", CLASS_ORD),
    (b"ldots", CLASS_ORD),
    (b"cdots", CLASS_ORD),
    (b"vdots", CLASS_ORD),
    (b"ddots", CLASS_ORD),
    (b"aleph", CLASS_ORD),
    (b"hbar", CLASS_ORD),
    (b"ell", CLASS_ORD),
    (b"Re", CLASS_ORD),
    (b"Im", CLASS_ORD),
    (b"wp", CLASS_ORD),
    (b"angle", CLASS_ORD),
    (b"top", CLASS_ORD),
    (b"bot", CLASS_ORD),
    (b"prime", CLASS_ORD),
    (b"backslash", CLASS_ORD),
    (b"langle", CLASS_ORD),
    (b"rangle", CLASS_ORD),
    (b"lfloor", CLASS_ORD),
    (b"rfloor", CLASS_ORD),
    (b"lceil", CLASS_ORD),
    (b"rceil", CLASS_ORD),
    // 許可リストの終わり
];

/// 1 文字のコマンド（`\{` など）で許すもの。`\\` は `aligned` の中だけで許す（[`check_tex`]）。
pub const SYMBOL_COMMANDS: &[u8] = b"{}$&#_%|";

/// `\begin` と `\end` の直後に置く引数。許す環境は `aligned` と `cases` だけ。
const ENVIRONMENT_ARGS: &[&[u8]] = &[b"{aligned}", b"{cases}"];

/// 数式のモードでそのまま書いてよい ASCII の文字か（設計書 7 章「TeX の組み立て」の 10 の対応表）。
pub fn char_allowed(b: u8) -> bool {
    b.is_ascii_alphanumeric()
        || b == b'+'
        || b == b'-'
        || b == b'='
        || b == b'<'
        || b == b'>'
        || b == b'/'
        || b == b'*'
        || b == b'|'
        || b == b'('
        || b == b')'
        || b == b'['
        || b == b']'
        || b == b','
        || b == b'.'
        || b == b';'
        || b == b':'
        || b == b'!'
        || b == b'\''
}

/// 文字の種類（前後の空白と、`&` の位置を決めるのに使う）。
pub fn char_class(b: u8) -> u8 {
    if b == b'=' || b == b'<' || b == b'>' {
        CLASS_REL
    } else if b == b'+' || b == b'-' || b == b'*' {
        CLASS_BIN
    } else {
        CLASS_ORD
    }
}

/// 名前が許可リストにあれば、その位置を返す。
pub fn command_index(name: &[u8]) -> Option<u16> {
    let mut found: Option<u16> = None;
    let mut i = 0;
    while i < COMMANDS.len() && found.is_none() {
        if let Some((n, _)) = COMMANDS.get(i)
            && *n == name
        {
            found = u16::try_from(i).ok();
        }
        i += 1;
    }
    found
}

/// 許可リストの位置のコマンドの名前。範囲外なら `None`。
pub fn command_name(index: u16) -> Option<&'static [u8]> {
    match COMMANDS.get(usize::from(index)) {
        Some((n, _)) => Some(*n),
        None => None,
    }
}

/// 箱（[`Node::Cmd`]、[`Node::Group`]、[`Node::Sized`]）に入れてよいコマンドか。
/// `\begin`、`\end`、`\left`、`\right` は対で書く必要があり、書き出しが [`Node::Aligned`]、[`Node::Cases`]、
/// [`Node::LeftRight`] からだけ出すので、箱には入れない。
/// `\overset` は引数を 2 つ取るので、[`Node::Overset`] からだけ出す。
pub fn command_in_node(index: u16) -> bool {
    match command_name(index) {
        Some(name) => {
            name != b"begin"
                && name != b"end"
                && name != b"left"
                && name != b"right"
                && name != b"overset"
        }
        None => false,
    }
}

/// 許可リストの位置のコマンドの種類。範囲外なら普通の記号。
pub fn command_class(index: u16) -> u8 {
    match COMMANDS.get(usize::from(index)) {
        Some((_, c)) => *c,
        None => CLASS_ORD,
    }
}

/// 箱の種類（前後の空白と `&` の位置を決める）。
pub fn node_class(tree: &Tree, id: usize) -> u8 {
    match tree.nodes.get(id) {
        Some(Node::Char(b)) => char_class(*b),
        Some(Node::Cmd(c)) => command_class(*c),
        Some(Node::AlignMark) => CLASS_REL,
        // `\overset{…}{=}` は、KaTeX でも下の記号と同じ種類になる。
        Some(Node::Overset(_, base)) => node_class_shallow(tree, *base),
        _ => CLASS_ORD,
    }
}

/// [`node_class`] の、[`Node::Overset`] をたどらない版（輪のある木でも止まるように、1 段だけ見る）。
fn node_class_shallow(tree: &Tree, id: usize) -> u8 {
    match tree.nodes.get(id) {
        Some(Node::Char(b)) => char_class(*b),
        Some(Node::Cmd(c)) => command_class(*c),
        Some(Node::Row(children)) if children.len() == 1 => match children.first() {
            Some(c) => match tree.nodes.get(*c) {
                Some(Node::Char(b)) => char_class(*b),
                Some(Node::Cmd(k)) => command_class(*k),
                _ => CLASS_ORD,
            },
            None => CLASS_ORD,
        },
        _ => CLASS_ORD,
    }
}

/// 書き出しの途中で積む仕事。
enum Task {
    /// 箱を書き出す。
    Node(usize),
    /// 固定のバイト列を書き出す。
    Lit(&'static [u8]),
    /// 許可リストのコマンドを書き出す。
    Cmd(u16),
    /// 区切りを書き出す（左か）。
    Delim(Delim, bool),
    /// 空白を 1 つ入れる（直前が空白か `{` なら入れない）。
    Space,
    /// `aligned` と `cases` の行の区切り（`\\`）。
    NewRow,
    /// `aligned` か `cases` の中身を書き終えた（[`Writer::aligned`] を 1 つ減らす）。
    LeaveAligned,
}

/// 書き出しの状態。
struct Writer {
    out: Vec<u8>,
    /// 直前に英字の名前のコマンドを書いたか（後ろに英字が続くなら空白を入れる）。
    after_word_command: bool,
    /// 直前に `\\` を書いたか（後ろに `[` が続くなら `{}` を入れる）。
    after_new_row: bool,
    /// いま書いている `aligned` と `cases` の入れ子の深さ。`&` を環境の中だけで許すため。
    aligned: usize,
}

impl Writer {
    fn byte(&mut self, b: u8) {
        if self.after_word_command && b.is_ascii_alphabetic() {
            self.out.push(b' ');
        }
        // `\\` の直後の `[…]` は行の間隔の指定として読まれるので、間に `{}` を入れる（設計書 7 章「TeX の組み立て」の 2）。
        if self.after_new_row && b == b'[' {
            self.out.extend_from_slice(b"{}");
        }
        self.after_word_command = false;
        if b != b' ' {
            self.after_new_row = false;
        }
        self.out.push(b);
    }

    fn bytes(&mut self, s: &[u8]) {
        let mut i = 0;
        while i < s.len() {
            if let Some(b) = s.get(i) {
                self.byte(*b);
            }
            i += 1;
        }
    }

    fn command(&mut self, name: &[u8]) {
        self.byte(b'\\');
        self.bytes(name);
        self.after_word_command = true;
    }

    fn space(&mut self) {
        let last = self.out.last().copied();
        if last.is_some() && last != Some(b' ') && last != Some(b'{') {
            self.out.push(b' ');
            // 空白でコマンドの名前が終わるので、後ろの英字の前に空白を足さない。
            self.after_word_command = false;
        }
    }

    fn delim(&mut self, d: Delim, left: bool) {
        match d {
            Delim::Paren => self.byte(if left { b'(' } else { b')' }),
            Delim::Bracket => self.byte(if left { b'[' } else { b']' }),
            Delim::Brace => {
                self.byte(b'\\');
                self.byte(if left { b'{' } else { b'}' });
            }
            Delim::Vert => self.byte(b'|'),
            Delim::DoubleVert => {
                self.byte(b'\\');
                self.byte(b'|');
            }
            Delim::Angle => self.command(if left { b"langle" } else { b"rangle" }),
            Delim::Floor => self.command(if left { b"lfloor" } else { b"rfloor" }),
            Delim::Ceil => self.command(if left { b"lceil" } else { b"rceil" }),
            Delim::Blank => self.byte(b'.'),
        }
    }
}

/// `\text{…}` の中に入れる文字列を、TeX の特別な文字をコマンドにして足す（設計書 7 章「TeX の組み立て」の 11 の表）。
/// 改行と制御文字（C0、DEL、C1）と、文字の向きを変える制御文字（U+202A〜U+202E、U+2066〜U+2069）は取り除く
/// （設計書 5 章「HTML のエスケープと許可するタグ」と同じ文字）。
pub fn push_text_escaped(out: &mut Vec<u8>, text: &[u8]) {
    let mut i = 0;
    while i < text.len() {
        let b = text.get(i).copied().unwrap_or(0);
        let b1 = text.get(i + 1).copied().unwrap_or(0);
        let b2 = text.get(i + 2).copied().unwrap_or(0);
        if b < 0x20 || b == 0x7F {
            i += 1;
        } else if b == 0xC2 && (0x80..=0x9F).contains(&b1) {
            i += 2;
        } else if b == 0xE2
            && ((b1 == 0x80 && (0xAA..=0xAE).contains(&b2))
                || (b1 == 0x81 && (0xA6..=0xA9).contains(&b2)))
        {
            i += 3;
        } else {
            if b == b'\\' {
                out.extend_from_slice(b"\\textbackslash{}");
            } else if b == b'^' {
                out.extend_from_slice(b"\\textasciicircum{}");
            } else if b == b'~' {
                out.extend_from_slice(b"\\textasciitilde{}");
            } else if b == b'{'
                || b == b'}'
                || b == b'$'
                || b == b'&'
                || b == b'#'
                || b == b'_'
                || b == b'%'
            {
                out.push(b'\\');
                out.push(b);
            } else {
                out.push(b);
            }
            i += 1;
        }
    }
}

/// 書き出しの失敗の理由。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WriteError {
    /// 木が壊れている（範囲外の子、輪、許可していない文字）。
    Broken,
    /// TeX が上限（[`limits::MAX_MATH_TEX_BYTES`]）を超えた。
    TooLong,
}

/// 箱の木から TeX を書き出す。
///
/// 再帰せず、明示的なスタックで書き出す（設計書 7 章「TeX の組み立て」、docs/dev/security.md「読み込む PDF の中身」）。
pub fn write_tex(tree: &Tree) -> Result<Vec<u8>, WriteError> {
    let mut w = Writer {
        out: Vec::new(),
        after_word_command: false,
        after_new_row: false,
        aligned: 0,
    };
    let mut stack: Vec<Task> = Vec::new();
    stack.push(Task::Node(tree.root));
    let mut visits: usize = 0;
    let mut ok = true;
    let mut too_long = false;
    while ok {
        let task = match stack.pop() {
            Some(t) => t,
            None => break,
        };
        match task {
            Task::Lit(s) => w.bytes(s),
            Task::Cmd(c) => match command_name(c) {
                Some(name) => w.command(name),
                None => ok = false,
            },
            Task::Delim(d, left) => w.delim(d, left),
            Task::Space => w.space(),
            Task::NewRow => {
                w.space();
                w.bytes(b"\\\\");
                w.after_new_row = true;
                w.space();
            }
            Task::LeaveAligned => {
                if w.aligned == 0 {
                    ok = false;
                } else {
                    w.aligned -= 1;
                }
            }
            Task::Node(id) => {
                // 木では各箱を 1 回だけ訪れる。超えたら輪があるので打ち切る。
                visits += 1;
                if visits > tree.nodes.len() {
                    ok = false;
                } else {
                    match tree.nodes.get(id) {
                        None => ok = false,
                        Some(node) => ok = push_node(tree, node, &mut stack, &mut w),
                    }
                }
            }
        }
        if w.out.len() > limits::MAX_MATH_TEX_BYTES {
            ok = false;
            too_long = true;
        }
    }
    if ok {
        Ok(w.out)
    } else if too_long {
        Err(WriteError::TooLong)
    } else {
        Err(WriteError::Broken)
    }
}

/// 1 つの箱を書き出す。子は逆順にスタックへ積む。許可していない文字があれば `false`。
fn push_node(tree: &Tree, node: &Node, stack: &mut Vec<Task>, w: &mut Writer) -> bool {
    let mut ok = true;
    match node {
        Node::Empty => w.bytes(b"{}"),
        Node::Char(b) => {
            if char_allowed(*b) {
                w.byte(*b);
            } else {
                ok = false;
            }
        }
        Node::Cmd(c) => match command_name(*c) {
            Some(name) if command_in_node(*c) => w.command(name),
            _ => ok = false,
        },
        Node::Escaped(b) => {
            if SYMBOL_COMMANDS.contains(b) {
                w.byte(b'\\');
                w.byte(*b);
            } else {
                ok = false;
            }
        }
        Node::Text(t) | Node::Mono(t) => {
            w.command(if matches!(node, Node::Mono(_)) {
                b"texttt"
            } else {
                b"text"
            });
            w.byte(b'{');
            let mut escaped = Vec::new();
            push_text_escaped(&mut escaped, t);
            w.out.extend_from_slice(&escaped);
            w.byte(b'}');
        }
        Node::Row(children) => {
            let mut k = children.len();
            while k > 0 {
                k -= 1;
                if let Some(c) = children.get(k) {
                    // 関係と演算の記号の前後に空白を入れる。行の先頭の記号（`-x` の符号）には入れない。
                    let spaced = k > 0 && node_class(tree, *c) != CLASS_ORD;
                    if spaced {
                        stack.push(Task::Space);
                    }
                    stack.push(Task::Node(*c));
                    if spaced {
                        stack.push(Task::Space);
                    }
                }
            }
        }
        Node::Group(c, _) | Node::Sized(c, _, _) if !command_in_node(*c) => ok = false,
        Node::Group(c, child) => {
            stack.push(Task::Lit(b"}"));
            stack.push(Task::Node(*child));
            stack.push(Task::Lit(b"{"));
            stack.push(Task::Cmd(*c));
        }
        Node::Frac(num, den) => {
            stack.push(Task::Lit(b"}"));
            stack.push(Task::Node(*den));
            stack.push(Task::Lit(b"}{"));
            stack.push(Task::Node(*num));
            stack.push(Task::Lit(b"{"));
            w.command(b"frac");
        }
        Node::Root(index, body) => {
            stack.push(Task::Lit(b"}"));
            stack.push(Task::Node(*body));
            stack.push(Task::Lit(b"]{"));
            stack.push(Task::Node(*index));
            stack.push(Task::Lit(b"["));
            w.command(b"sqrt");
        }
        Node::Scripts(base, sub, sup) => {
            if let Some(s) = sup {
                stack.push(Task::Lit(b"}"));
                stack.push(Task::Node(*s));
                stack.push(Task::Lit(b"^{"));
            }
            if let Some(s) = sub {
                stack.push(Task::Lit(b"}"));
                stack.push(Task::Node(*s));
                stack.push(Task::Lit(b"_{"));
            }
            stack.push(Task::Node(*base));
        }
        Node::LeftRight(l, body, r) => {
            stack.push(Task::Delim(*r, false));
            stack.push(Task::Cmd(command_index(b"right").unwrap_or(u16::MAX)));
            stack.push(Task::Space);
            stack.push(Task::Node(*body));
            stack.push(Task::Space);
            stack.push(Task::Delim(*l, true));
            w.command(b"left");
        }
        Node::Sized(c, d, left) => {
            stack.push(Task::Delim(*d, *left));
            stack.push(Task::Cmd(*c));
        }
        // `aligned` の外の `&` は KaTeX が拒むので、書き出しの失敗にする（check_tex も拒む）。
        Node::AlignMark => {
            if w.aligned > 0 {
                w.byte(b'&');
            } else {
                ok = false;
            }
        }
        Node::Overset(over, base) => {
            stack.push(Task::Lit(b"}"));
            stack.push(Task::Node(*base));
            stack.push(Task::Lit(b"}{"));
            stack.push(Task::Node(*over));
            stack.push(Task::Lit(b"{"));
            w.command(b"overset");
        }
        Node::Aligned(rows) | Node::Cases(rows) => {
            let (begin, end): (&'static [u8], &'static [u8]) = match node {
                Node::Cases(_) => (b"\\begin{cases}", b"\\end{cases}"),
                _ => (b"\\begin{aligned}", b"\\end{aligned}"),
            };
            w.aligned += 1;
            stack.push(Task::LeaveAligned);
            stack.push(Task::Lit(end));
            stack.push(Task::Space);
            let mut k = rows.len();
            while k > 0 {
                k -= 1;
                if let Some(r) = rows.get(k) {
                    stack.push(Task::Node(*r));
                    if k > 0 {
                        stack.push(Task::NewRow);
                    }
                }
            }
            stack.push(Task::Space);
            stack.push(Task::Lit(begin));
        }
    }
    ok
}

/// TeX の波括弧が釣り合い、使うコマンドがすべて許可リストにあるか（設計書 7 章「TeX の組み立て」の 11、
/// ADR-0006 の証明の候補 4）。
///
/// 字句の決まり：
/// - コマンドは、`\` に続く英字の最も長い続きか、`\` に続く英字以外の 1 文字とする。
/// - 波括弧の釣り合いは、コマンドとして読んだ `\{` と `\}` を除いた `{` と `}` で数える。
/// - `\begin{…}` と `\end{…}` は、環境の名前が `aligned` か `cases` のときだけ許し、
///   入れ子で同じ名前どうしが対になることを確かめる。
///
/// 設計書の決まりに加えて、次も拒む（書き出しはこれらを出さないので、出たら組み立ての誤りとして扱う）。
/// - 生の `%`（行の終わりまでがコメントになる）、`#`、`$`、制御文字。
/// - `aligned` と `cases` の外の `&` と `\\`。
pub fn check_tex(tex: &[u8]) -> bool {
    let mut depth: usize = 0;
    // 開いている環境の名前（[`ENVIRONMENT_ARGS`] の中の位置）の列。
    let mut envs: Vec<usize> = Vec::new();
    let mut ok = true;
    let mut i = 0;
    while i < tex.len() && ok {
        let b = tex.get(i).copied().unwrap_or(0);
        if b == b'\\' {
            let start = i + 1;
            let mut end = start;
            let mut letters = true;
            while end < tex.len() && letters {
                match tex.get(end) {
                    Some(c) if c.is_ascii_alphabetic() => end += 1,
                    _ => letters = false,
                }
            }
            if end > start {
                let name = tex.get(start..end).unwrap_or(&[]);
                if name == b"begin" || name == b"end" {
                    // 直後が `{aligned}` か `{cases}` であること。
                    let mut kind: Option<usize> = None;
                    let mut arg_end = end;
                    let mut e = 0;
                    while e < ENVIRONMENT_ARGS.len() && kind.is_none() {
                        if let Some(arg) = ENVIRONMENT_ARGS.get(e) {
                            let stop = end + arg.len();
                            if tex.get(end..stop) == Some(*arg) {
                                kind = Some(e);
                                arg_end = stop;
                            }
                        }
                        e += 1;
                    }
                    match kind {
                        None => ok = false,
                        Some(k) => {
                            if name == b"begin" {
                                envs.push(k);
                            } else if envs.pop() != Some(k) {
                                ok = false;
                            }
                        }
                    }
                    i = arg_end;
                } else {
                    ok = command_index(name).is_some();
                    i = end;
                }
            } else {
                let c = tex.get(start).copied();
                ok = match c {
                    Some(b'\\') => !envs.is_empty(),
                    Some(c) => SYMBOL_COMMANDS.contains(&c),
                    None => false,
                };
                i = start + 1;
            }
        } else {
            if b == b'{' {
                depth += 1;
            } else if b == b'}' {
                if depth == 0 {
                    ok = false;
                } else {
                    depth -= 1;
                }
            } else if b == b'&' {
                ok = !envs.is_empty();
            } else if b == b'%' || b == b'#' || b == b'$' || b < 0x20 || b == 0x7F {
                ok = false;
            }
            i += 1;
        }
    }
    ok && depth == 0 && envs.is_empty()
}
