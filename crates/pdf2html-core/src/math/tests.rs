// 数式の見分け方、TeX の組み立て、TeX の検査の単体テスト（設計書 7 章「数式の TeX 化」、14 章「数式」「安全性」、ADR-0004、ADR-0006）。

use super::tex::{self, Node, Tree};
use super::*;
use crate::test_support::arbitrary_input;
use crate::types::{
    FONT_BOLD, FONT_ITALIC, Font, Glyph, Input, LineGroup, MathClass, PageInfo, Rect, Rule, Span,
};
use proptest::prelude::*;

/// 0.1 pt を単位にした値を 1/64 pt にする。
fn d(tenths: i32) -> i32 {
    tenths * 64 / 10
}

const CMR: usize = 0;
const CMMI: usize = 1;
const CMSY: usize = 2;
const CMEX: usize = 3;
const MSBM: usize = 4;
const TIMES_ITALIC: usize = 5;
const CMBX: usize = 6;
const SYMBOL: usize = 7;

/// 1 ページの入力を組み立てる。
struct B {
    input: Input,
}

impl B {
    fn new() -> B {
        let font = |name: &str, flags: u32, math_class: MathClass| Font {
            name: name.as_bytes().to_vec(),
            flags,
            math_class,
        };
        B {
            input: Input {
                pages: vec![PageInfo {
                    index: 0,
                    width: d(6120),
                    height: d(7920),
                    ..PageInfo::default()
                }],
                fonts: vec![
                    font("CMR10", 0, MathClass::None),
                    font("CMMI10", 0, MathClass::MathItalic),
                    font("CMSY10", 0, MathClass::Symbol),
                    font("CMEX10", 0, MathClass::LargeSymbol),
                    font("MSBM10", 0, MathClass::Blackboard),
                    font("NimbusRomNo9L-ReguItal", FONT_ITALIC, MathClass::None),
                    font("CMBX10", FONT_BOLD, MathClass::None),
                    font("StandardSymL", 0, MathClass::Symbol),
                ],
                ..Input::default()
            },
        }
    }

    /// 字形を足す（座標とフォントサイズは 0.1 pt 単位）。幅はフォントサイズの 0.5 倍、高さ 0.7 倍、深さ 0.2 倍。
    fn g(&mut self, text: &str, font: usize, x: i32, y: i32, size: i32) -> usize {
        let start = self.input.text.len();
        self.input.text.extend_from_slice(text.as_bytes());
        self.input.glyphs.push(Glyph {
            text: Span {
                start,
                len: text.len(),
            },
            x: d(x),
            y: d(y),
            w: d(size / 2),
            h: d(size * 7 / 10),
            depth: d(size * 2 / 10),
            font_id: font,
            size: d(size),
        });
        self.input.pages[0].glyphs.len = self.input.glyphs.len();
        self.input.glyphs.len() - 1
    }

    /// 横線を足す（0.1 pt 単位、太さ 0.4 pt）。
    fn rule(&mut self, x: i32, y: i32, w: i32) -> usize {
        self.input.rules.push(Rule {
            rect: Rect {
                x: d(x),
                y: d(y),
                w: d(w),
                h: d(4),
            },
        });
        self.input.pages[0].rules.len = self.input.rules.len();
        self.input.rules.len() - 1
    }

    /// すべての字形と Rule を 1 つの数式にして組み立てる。
    fn assemble(&self, display: bool) -> Result<String, MathError> {
        let span = MathSpan {
            glyphs: (0..self.input.glyphs.len()).collect(),
            rules: (0..self.input.rules.len()).collect(),
            ..MathSpan::default()
        };
        assemble(&self.input, &span, display, d(100)).map(|t| String::from_utf8(t).expect("UTF-8"))
    }

    /// すべての字形を 1 本の行にした段落。
    fn group(&self) -> LineGroup {
        let mut ids: Vec<usize> = (0..self.input.glyphs.len()).collect();
        ids.sort_by_key(|&i| self.input.glyphs[i].x);
        let line = crate::lines::make_line(&self.input, 0, ids).expect("字形がある");
        LineGroup {
            page: 0,
            lines: vec![line],
        }
    }

    fn inline_texts(&self) -> Vec<String> {
        find_inline(&self.input, &self.group(), d(100))
            .iter()
            .map(|s| {
                s.glyphs
                    .iter()
                    .map(|&g| String::from_utf8_lossy(self.input.glyph_text(g)).to_string())
                    .collect::<String>()
            })
            .collect()
    }
}

// --- 検査（7 章「TeX の組み立て」の 11） ---

#[test]
fn 釣り合わない波括弧を拒む() {
    assert!(!check_tex(b"\\text{a"));
    assert!(!check_tex(b"}"));
    assert!(!check_tex(b"x^{2}}"));
}

#[test]
fn 許可リストにないコマンドを拒む() {
    for tex in [
        &b"\\href{x}{y}"[..],
        b"\\url{x}",
        b"\\def\\a{b}",
        b"\\newcommand{\\a}{b}",
        b"\\htmlClass{a}{b}",
        b"\\char65",
        b"\\includegraphics{x}",
    ] {
        assert!(!check_tex(tex), "{}", String::from_utf8_lossy(tex));
    }
}

#[test]
fn エスケープした波括弧は釣り合いに数えない() {
    assert!(check_tex(b"\\left\\{x\\right\\}"));
    assert!(check_tex(b"\\text{\\{}"));
    assert!(!check_tex(b"\\\\{"));
}

#[test]
fn 環境は_aligned_だけを入れ子で対にして許す() {
    assert!(check_tex(
        b"\\begin{aligned} a &= b \\\\ c &= d \\end{aligned}"
    ));
    assert!(!check_tex(b"\\begin{pmatrix} a \\end{pmatrix}"));
    assert!(!check_tex(b"\\begin{aligned} a"));
    assert!(!check_tex(b"\\end{aligned}"));
}

#[test]
fn 環境は_cases_も許し_開いた環境と同じ名前で閉じる() {
    assert!(check_tex(
        b"f = \\begin{cases} 1 & x > 0 \\\\ 0 & x \\leq 0 \\end{cases}"
    ));
    assert!(!check_tex(b"\\begin{cases} a \\end{aligned}"));
    assert!(!check_tex(b"\\begin{aligned} a \\end{cases}"));
    assert!(!check_tex(b"\\begin{case} a \\end{case}"));
}

#[test]
fn aligned_の外の揃えと改行と生の特別な文字を拒む() {
    assert!(!check_tex(b"a &= b"));
    assert!(!check_tex(b"a \\\\ b"));
    assert!(!check_tex(b"a % b"));
    assert!(!check_tex(b"a # b"));
    assert!(!check_tex(b"a $ b"));
    assert!(!check_tex(b"a\nb"));
    assert!(check_tex(b"\\% \\# \\$ \\& \\_"));
}

#[test]
fn 表の_tex_のコマンドはすべて許可リストにある() {
    for name in symbols::all_command_names() {
        assert!(
            tex::command_index(name).is_some(),
            "{} が許可リストにない",
            String::from_utf8_lossy(name)
        );
    }
}

// --- 書き出し ---

#[test]
fn 英字の名前のコマンドの直後の英字との間に空白を入れる() {
    let in_cmd = tex::command_index(b"in").expect("in");
    let tree = Tree {
        nodes: vec![
            Node::Char(b'x'),
            Node::Cmd(in_cmd),
            Node::Char(b'A'),
            Node::Row(vec![0, 1, 2]),
        ],
        root: 3,
    };
    assert_eq!(tex::write_tex(&tree), Ok(b"x \\in A".to_vec()));
}

#[test]
fn 改行の直後の角括弧の前に空の波括弧を入れる() {
    let tree = Tree {
        nodes: vec![
            Node::Char(b'a'),
            Node::Row(vec![0]),
            Node::Char(b'['),
            Node::Row(vec![2]),
            Node::Aligned(vec![1, 3]),
        ],
        root: 4,
    };
    assert_eq!(
        tex::write_tex(&tree),
        Ok(b"\\begin{aligned} a \\\\ {}[ \\end{aligned}".to_vec())
    );
}

#[test]
fn 輪のある木と範囲外の子は書き出さない() {
    let cyclic = Tree {
        nodes: vec![Node::Row(vec![0])],
        root: 0,
    };
    assert_eq!(tex::write_tex(&cyclic), Err(tex::WriteError::Broken));
    let dangling = Tree {
        nodes: vec![Node::Row(vec![5])],
        root: 0,
    };
    assert_eq!(tex::write_tex(&dangling), Err(tex::WriteError::Broken));
    let bad_char = Tree {
        nodes: vec![Node::Char(b'%')],
        root: 0,
    };
    assert_eq!(tex::write_tex(&bad_char), Err(tex::WriteError::Broken));
}

#[test]
fn aligned_の外の揃えは書き出さず_中の揃えは書き出す() {
    let outside = Tree {
        nodes: vec![Node::Char(b'a'), Node::AlignMark, Node::Row(vec![0, 1])],
        root: 2,
    };
    assert_eq!(tex::write_tex(&outside), Err(tex::WriteError::Broken));
    let inside = Tree {
        nodes: vec![
            Node::Char(b'a'),
            Node::AlignMark,
            Node::Row(vec![0, 1]),
            Node::Aligned(vec![2]),
        ],
        root: 3,
    };
    let tex = tex::write_tex(&inside).expect("aligned の中の揃えは書き出す");
    assert!(check_tex(&tex), "{}", String::from_utf8_lossy(&tex));
    // aligned を閉じたあとの揃えは、外側にあるので書き出さない。
    let after = Tree {
        nodes: vec![
            Node::Char(b'a'),
            Node::Row(vec![0]),
            Node::Aligned(vec![1]),
            Node::AlignMark,
            Node::Row(vec![2, 3]),
        ],
        root: 4,
    };
    assert_eq!(tex::write_tex(&after), Err(tex::WriteError::Broken));
}

#[test]
fn text_の中の特別な文字と制御文字を書き換える() {
    let mut out = Vec::new();
    push_text_escaped(&mut out, "a\\^~{}$&#_%\u{1}\u{202E}b".as_bytes());
    assert_eq!(
        String::from_utf8(out).expect("UTF-8"),
        "a\\textbackslash{}\\textasciicircum{}\\textasciitilde{}\\{\\}\\$\\&\\#\\_\\%b"
    );
}

// --- 組み立て（7 章「TeX の組み立て」の 0〜10） ---

#[test]
fn cmex_の_p_と上下の添字を_sum_にし_p_のまま出さない() {
    // インライン数式の小さい ∑（CMEX の P）。字形の y は本文のベースラインより上に置かれる（実測の形）。
    let mut b2 = B::new();
    b2.g("P", CMEX, 1000, 925, 100);
    b2.g("n", CMMI, 1055, 950, 70);
    b2.g("i", CMMI, 1055, 1030, 70);
    b2.g("a", CMMI, 1100, 1000, 100);
    assert_eq!(b2.assemble(false).as_deref(), Ok("\\sum_{i}^{n}a"));
}

#[test]
fn cmex_の_z_と_r_を_int_にする() {
    let mut b = B::new();
    b.g("Z", CMEX, 1000, 960, 100);
    b.g("f", CMMI, 1080, 1000, 100);
    assert_eq!(b.assemble(true).as_deref(), Ok("\\int f"));
    let mut b = B::new();
    b.g("R", CMEX, 1000, 960, 100);
    b.g("g", CMMI, 1060, 1000, 100);
    assert_eq!(b.assemble(false).as_deref(), Ok("\\int g"));
}

#[test]
fn 補正表にない_cmex_の字形は_text_に包まず失敗にする() {
    let mut b = B::new();
    b.g("x", CMMI, 900, 1000, 100);
    b.g("q", CMEX, 1000, 960, 100);
    assert_eq!(b.assemble(false), Err(MathError::Unsupported));
}

#[test]
fn cmsy_の英大文字は_mathcal_にし_ほかの_ascii_は失敗にする() {
    let mut b = B::new();
    b.g("L", CMSY, 1000, 1000, 100);
    assert_eq!(b.assemble(false).as_deref(), Ok("\\mathcal{L}"));
    let mut b = B::new();
    b.g("x", CMMI, 900, 1000, 100);
    b.g("!", CMSY, 1000, 1000, 100);
    assert_eq!(b.assemble(false), Err(MathError::Unsupported));
}

#[test]
fn msbm_の英字は_mathbb_にする() {
    let mut b = B::new();
    b.g("R", MSBM, 1000, 1000, 100);
    assert_eq!(b.assemble(false).as_deref(), Ok("\\mathbb{R}"));
}

#[test]
fn ハットとチルダの字形は数式を失敗にする() {
    let mut b = B::new();
    b.g("x", CMMI, 900, 1000, 100);
    b.g("~", CMR, 1000, 1000, 100);
    assert_eq!(b.assemble(false), Err(MathError::Unsupported));
}

#[test]
fn 対応表にない文字は_text_に包み_特別な文字を書き換える() {
    let mut b = B::new();
    b.g("x", CMMI, 900, 1000, 100);
    // 結合文字の付いた % は、1 文字の対応表に当たらず最後の行に落ちる（7 章「TeX の組み立て」の 10）。
    b.g("%\u{301}", CMR, 1000, 1000, 100);
    assert_eq!(b.assemble(false).as_deref(), Ok("x\\text{\\%\u{301}}"));
}

#[test]
fn 横線の上下の字形を_frac_にする() {
    let mut b = B::new();
    b.g("y", CMMI, 900, 1000, 100);
    b.g("=", CMR, 980, 1000, 100);
    b.g("a", CMMI, 1100, 930, 100);
    b.g("b", CMMI, 1100, 1070, 100);
    b.rule(1090, 975, 70);
    assert_eq!(b.assemble(true).as_deref(), Ok("y = \\frac{a}{b}"));
}

#[test]
fn 幅の広い横線から当てて連分数を組む() {
    let mut b = B::new();
    b.g("1", CMR, 1200, 930, 100);
    b.rule(1100, 975, 250);
    b.g("1", CMR, 1100, 1070, 100);
    b.g("+", CMR, 1160, 1070, 100);
    b.g("1", CMR, 1260, 1040, 70);
    b.rule(1250, 1050, 50);
    b.g("x", CMMI, 1260, 1110, 70);
    assert_eq!(
        b.assemble(true).as_deref(),
        Ok("\\frac{1}{1 + \\frac{1}{x}}")
    );
}

#[test]
fn 根号の字形の右上から始まる横線の下を_sqrt_にする() {
    let mut b = B::new();
    b.g("√", CMSY, 1000, 1000, 100);
    b.rule(1050, 955, 60);
    b.g("a", CMMI, 1050, 1060, 100);
    assert_eq!(b.assemble(false).as_deref(), Ok("\\sqrt{a}"));
}

#[test]
fn 上付きの中の上付きを入れ子にする() {
    let mut b = B::new();
    b.g("e", CMMI, 1000, 1000, 100);
    b.g("−", CMSY, 1050, 964, 70);
    b.g("x", CMMI, 1085, 964, 70);
    b.g("2", CMR, 1120, 934, 50);
    assert_eq!(b.assemble(false).as_deref(), Ok("e^{-x^{2}}"));
}

#[test]
fn 下付きの中の下付きを入れ子にする() {
    let mut b = B::new();
    b.g("x", CMMI, 1000, 1000, 100);
    b.g("i", CMMI, 1050, 1015, 70);
    b.g("j", CMMI, 1085, 1025, 50);
    assert_eq!(b.assemble(false).as_deref(), Ok("x_{i_{j}}"));
}

#[test]
fn 関係の記号のコマンドの後ろの英字をつなげない() {
    let mut b = B::new();
    b.g("x", CMMI, 1000, 1000, 100);
    b.g("∈", CMSY, 1080, 1000, 100);
    b.g("A", CMMI, 1170, 1000, 100);
    assert_eq!(b.assemble(false).as_deref(), Ok("x \\in A"));
}

#[test]
fn 演算子の名前を_log_などのコマンドにする() {
    let mut b = B::new();
    b.g("l", CMR, 1000, 1000, 100);
    b.g("o", CMR, 1050, 1000, 100);
    b.g("g", CMR, 1100, 1000, 100);
    b.g("x", CMMI, 1170, 1000, 100);
    assert_eq!(b.assemble(false).as_deref(), Ok("\\log x"));
}

#[test]
fn 隙間で区切られた立体の英字の語は_text_にし_隣の変数との空白を中に残す() {
    let mut b = B::new();
    b.g("x", CMMI, 900, 1000, 100);
    b.g("i", CMR, 1000, 1000, 100);
    b.g("f", CMR, 1050, 1000, 100);
    b.g("y", CMMI, 1150, 1000, 100);
    assert_eq!(b.assemble(false).as_deref(), Ok("x\\text{ if }y"));
}

#[test]
fn 関係の記号の隣の語の_text_には空白を足さない() {
    let mut b = B::new();
    for (k, c) in "if".chars().enumerate() {
        b.g(&c.to_string(), CMR, 1000 + k as i32 * 50, 1000, 100);
    }
    b.g("=", CMR, 1150, 1000, 100);
    b.g("y", CMMI, 1250, 1000, 100);
    assert_eq!(b.assemble(false).as_deref(), Ok("\\text{if} = y"));
}

#[test]
fn 太字のフォントの英字は_mathbf_にする() {
    let mut b = B::new();
    b.g("x", CMBX, 1000, 1000, 100);
    assert_eq!(b.assemble(false).as_deref(), Ok("\\mathbf{x}"));
}

#[test]
fn 大きさの分かる_cmex_の括弧は対になっても大きさを決めた区切りにする() {
    let mut b = B::new();
    b.g("\u{10}", CMEX, 1000, 960, 100);
    b.g("a", CMMI, 1070, 1000, 100);
    b.g("\u{11}", CMEX, 1130, 960, 100);
    assert_eq!(b.assemble(true).as_deref(), Ok("\\Bigl(a\\Bigr)"));
}

#[test]
fn 大きさの分かる_cmex_の括弧の前に隙間があれば対を_mathinner_で囲む() {
    // DPO の式 (7) の `\log\sigma\left( … \right)`：σ と大きい `(` の間に、TeX の Inner の原子の前の細い空白がある。
    let mut b = B::new();
    b.g("a", CMMI, 1000, 1000, 100);
    b.g("\u{10}", CMEX, 1070, 960, 100);
    b.g("b", CMMI, 1120, 1000, 100);
    b.g("\u{11}", CMEX, 1170, 960, 100);
    assert_eq!(
        b.assemble(true).as_deref(),
        Ok("a\\mathinner{\\Bigl(b\\Bigr)}")
    );
}

#[test]
fn 大きさの分かる_cmex_の括弧の後に隙間があれば対を_mathinner_で囲む() {
    let mut b = B::new();
    b.g("\u{10}", CMEX, 1000, 960, 100);
    b.g("b", CMMI, 1050, 1000, 100);
    b.g("\u{11}", CMEX, 1100, 960, 100);
    b.g("a", CMMI, 1170, 1000, 100);
    assert_eq!(
        b.assemble(true).as_deref(),
        Ok("\\mathinner{\\Bigl(b\\Bigr)}a")
    );
}

#[test]
fn 大きさの分かる_cmex_の括弧の前後に隙間がなければ_mathinner_で囲まない() {
    // `f\bigl(x\bigr)` のように書いた式は、普通の記号と区切りの間に空白がない。
    let mut b = B::new();
    b.g("a", CMMI, 1000, 1000, 100);
    b.g("\u{10}", CMEX, 1055, 960, 100);
    b.g("b", CMMI, 1105, 1000, 100);
    b.g("\u{11}", CMEX, 1155, 960, 100);
    b.g("c", CMMI, 1210, 1000, 100);
    assert_eq!(b.assemble(true).as_deref(), Ok("a\\Bigl(b\\Bigr)c"));
}

#[test]
fn 大きさの分かる_cmex_の括弧の隣が演算の記号なら隙間があっても_mathinner_で囲まない() {
    // 演算の記号の前後には、区切りが Open と Close の原子でも Inner の原子でも同じ空白が入り、隙間から見分けられない。
    let mut b = B::new();
    b.g("\u{10}", CMEX, 1000, 960, 100);
    b.g("b", CMMI, 1050, 1000, 100);
    b.g("\u{11}", CMEX, 1100, 960, 100);
    b.g("+", CMR, 1170, 1000, 100);
    b.g("c", CMMI, 1240, 1000, 100);
    assert_eq!(b.assemble(true).as_deref(), Ok("\\Bigl(b\\Bigr) + c"));
}

#[test]
fn 大きさの分かる_cmex_の括弧の片側に隙間がなければ他方に隙間があっても_mathinner_で囲まない() {
    // `a\bigl(b\bigr)\,c` のように、左の普通の記号と区切りが接していれば、元の TeX は `\left` ではない。
    let mut b = B::new();
    b.g("a", CMMI, 1000, 1000, 100);
    b.g("\u{10}", CMEX, 1055, 960, 100);
    b.g("b", CMMI, 1105, 1000, 100);
    b.g("\u{11}", CMEX, 1155, 960, 100);
    b.g("c", CMMI, 1230, 1000, 100);
    assert_eq!(b.assemble(true).as_deref(), Ok("a\\Bigl(b\\Bigr)c"));
}

#[test]
fn 大きさの分からない_cmex_の波括弧が対になれば_left_と_right_にする() {
    // ToUnicode のある PDF では、CMEX の `{` と `}` は U+007B と U+007D で、大きさが分からない。
    let mut b = B::new();
    b.g("{", CMEX, 1000, 960, 100);
    b.g("a", CMMI, 1070, 1000, 100);
    b.g("}", CMEX, 1130, 960, 100);
    assert_eq!(b.assemble(true).as_deref(), Ok("\\left\\{a \\right\\}"));
}

#[test]
fn 制御文字の空白になった_cmex_の閉じ波括弧を空白として捨てず区切りにする() {
    // CMEX10 の 0x08 と 0x09 は pdf.js が文字コードのまま返す（DPO の論文の PDF の `{…}_{i=1}^N`、2026-12-07）。
    let mut b = B::new();
    b.g("\u{8}", CMEX, 1000, 960, 100);
    b.g("a", CMMI, 1070, 1000, 100);
    b.g("\t", CMEX, 1130, 960, 100);
    // 0x08 と 0x09 は文字コードから大きさの分かる区切りなので、対になっても PDF と同じ大きさの区切りにする
    // （設計書 7 章「TeX の組み立て」の 9）。
    assert_eq!(b.assemble(false).as_deref(), Ok("\\bigl\\{a\\bigr\\}"));
    assert_eq!(b.inline_texts().len(), 1);
}

#[test]
fn 対にならない_cmex_の括弧は大きさを決めた区切りにする() {
    let mut b = B::new();
    b.g("\u{1a}", CMEX, 1000, 960, 100);
    b.g("a", CMMI, 1070, 1000, 100);
    assert_eq!(b.assemble(false).as_deref(), Ok("\\biggl\\{a"));
}

#[test]
fn 背の高い区切りの内側に複数の行があれば行列として失敗にする() {
    let mut b = B::new();
    b.g("\u{12}", CMEX, 1000, 940, 100);
    b.g("a", CMMI, 1080, 940, 100);
    b.g("c", CMMI, 1080, 1080, 100);
    b.g("\u{13}", CMEX, 1200, 940, 100);
    assert_eq!(b.assemble(true), Err(MathError::Unsupported));
}

#[test]
fn 対のない_cmex_の左の波括弧の右の_2_行を_cases_にし列の間に揃えを入れる() {
    let mut b = B::new();
    // f = の右に、cmex10 の 0x28（最も大きい `{` の左）と、2 行 2 列の中身を置く。
    b.g("f", CMMI, 800, 1075, 100);
    b.g("=", CMR, 880, 1075, 100);
    b.g("(", CMEX, 1000, 960, 100);
    b.g("a", CMMI, 1080, 1000, 100);
    b.g("b", CMMI, 1300, 1000, 100);
    b.g("c", CMMI, 1080, 1150, 100);
    b.g("d", CMMI, 1300, 1150, 100);
    assert_eq!(
        b.assemble(true).as_deref(),
        Ok("f = \\begin{cases} a & b \\\\ c & d \\end{cases}")
    );
}

#[test]
fn 縦に積んだ_cmex_の部品は失敗にする() {
    let mut b = B::new();
    b.g("0", CMEX, 1000, 900, 100);
    b.g("@", CMEX, 1000, 1000, 100);
    b.g("a", CMMI, 1080, 1000, 100);
    assert_eq!(b.assemble(true), Err(MathError::Unsupported));
}

#[test]
fn 別行数式の複数の行を_aligned_にし_最初の関係の記号の前に揃えを入れる() {
    let mut b = B::new();
    b.g("x", CMMI, 1000, 1000, 100);
    b.g("=", CMR, 1080, 1000, 100);
    b.g("1", CMR, 1180, 1000, 100);
    b.g("[", CMR, 990, 1200, 100);
    b.g("=", CMR, 1080, 1200, 100);
    b.g("2", CMR, 1180, 1200, 100);
    assert_eq!(
        b.assemble(true).as_deref(),
        Ok("\\begin{aligned} x & = 1 \\\\ {}[ & = 2 \\end{aligned}")
    );
}

#[test]
fn 関係の記号の真上に中央をそろえた小さい字形を_overset_にする() {
    let mut b = B::new();
    b.g("a", CMMI, 900, 1000, 100);
    b.g("=", CMR, 1080, 1000, 100);
    // d と e と f（7 pt）の続きの横の中央が、`=` の横の中央と 0.7 pt ずれる。
    b.g("d", CMR, 1075, 960, 70);
    b.g("e", CMR, 1095, 960, 70);
    b.g("f", CMR, 1115, 960, 70);
    b.g("b", CMMI, 1250, 1000, 100);
    assert_eq!(
        b.assemble(true).as_deref(),
        Ok("a \\overset{\\text{def}}{=} b")
    );
}

#[test]
fn 関係の記号の右上に寄った小さい字形は_overset_にせず上付きにする() {
    let mut b = B::new();
    b.g("a", CMMI, 900, 1000, 100);
    b.g("=", CMR, 1080, 1000, 100);
    b.g("2", CMR, 1135, 960, 70);
    assert_eq!(b.assemble(true).as_deref(), Ok("a=^{2}"));
}

#[test]
fn 本文の_0_65_倍以下の基準では同じ大きさのずれた字形も添字にする() {
    let mut b = B::new();
    // 6 pt の x の右上に、同じ 6 pt の 2 を 1.5 pt 上げて置く。後ろの y は基準と同じベースライン。
    b.g("x", CMMI, 1000, 1000, 60);
    b.g("2", CMR, 1032, 985, 60);
    b.g("y", CMMI, 1070, 1000, 60);
    assert_eq!(b.assemble(false).as_deref(), Ok("x^{2}y"));
}

#[test]
fn 基準と添字が同じ大きさで_1_字ずつなら左の字を基準にして上下の添字を付ける() {
    // 指数の中の分数の分母の `\tau_s^2`：基準、上付き、下付きがどれも 6 pt で 1 字ずつ。
    // 同じ数のベースラインから上のものを選ぶと、上付きの 2 が基準になり `{}_{\tau}2_{s}` になっていた（Codex のレビュー、PR #27）。
    let mut b = B::new();
    b.g("τ", CMMI, 1000, 1000, 60);
    b.g("2", CMR, 1032, 985, 60);
    b.g("s", CMMI, 1032, 1012, 60);
    assert_eq!(b.assemble(false).as_deref(), Ok("\\tau_{s}^{2}"));
}

#[test]
fn 本文の_0_65_倍より大きい基準では同じ大きさの字形を添字にしない() {
    let mut b = B::new();
    b.g("x", CMMI, 1000, 1000, 70);
    b.g("2", CMR, 1037, 985, 70);
    assert_eq!(b.assemble(false).as_deref(), Ok("x2"));
}

#[test]
fn 記号のフォントの大きな演算子は基準のベースラインに使わず真下の添字を付ける() {
    let mut b = B::new();
    // mathptm の別行数式の ∑：StandardSymL の字形を本文の 1.44 倍にしたもの。ベースラインは本文より 1.4 pt 下。
    b.g("∑", SYMBOL, 1000, 1014, 144);
    b.g("i", TIMES_ITALIC, 1020, 1100, 70);
    b.g("x", CMMI, 1100, 1000, 100);
    b.g("i", CMMI, 1150, 1015, 70);
    assert_eq!(b.assemble(true).as_deref(), Ok("\\sum_{i}x_{i}"));
}

#[test]
fn 関係の記号の左の上付きと右の大きな演算子の上の添字は_overset_にしない() {
    let mut b = B::new();
    // a^{2} = \sum_{i=1}^{2n-1} x。字形の幅は実際の値（= は 0.78 em、∑ は 1.44 em、添字は 7 pt）にする。
    // a の上付きの 2 と、∑ の上の添字の先頭の 2 は、どちらも `=` の左右 0.5 em 以内にあるが、`=` の横の範囲とは重ならない。
    let mut put = |t: &str, f: usize, x: i32, y: i32, s: i32, w: i32| {
        let i = b.g(t, f, x, y, s);
        b.input.glyphs[i].w = d(w);
    };
    put("a", CMMI, 900, 1000, 100, 53);
    put("2", CMR, 953, 963, 70, 35);
    put("=", CMR, 1016, 1000, 100, 78);
    put("∑", CMEX, 1122, 1010, 144, 144);
    put("2", CMR, 1110, 885, 70, 35);
    put("n", CMMI, 1145, 885, 70, 42);
    put("−", CMSY, 1187, 885, 70, 55);
    put("1", CMR, 1242, 885, 70, 35);
    put("i", CMMI, 1150, 1120, 70, 24);
    put("=", CMR, 1174, 1120, 70, 55);
    put("1", CMR, 1229, 1120, 70, 35);
    put("x", CMMI, 1283, 1000, 100, 57);
    assert_eq!(
        b.assemble(true).as_deref(),
        Ok("a^{2} = \\sum_{i = 1}^{2n - 1}x")
    );
}

#[test]
fn 関係の記号のすぐ後ろの大きな演算子の上の添字は_overset_にしない() {
    let mut b = B::new();
    b.g("a", CMMI, 900, 1000, 100);
    b.g("2", CMR, 955, 960, 70);
    b.g("=", CMR, 1018, 1000, 100);
    b.g("∑", CMEX, 1096, 1010, 144);
    b.g("n", CMMI, 1080, 900, 70);
    b.g("-", CMR, 1115, 900, 70);
    b.g("1", CMR, 1150, 900, 70);
    b.g("i", CMMI, 1115, 1110, 70);
    b.g("x", CMMI, 1180, 1000, 100);
    assert_eq!(
        b.assemble(true).as_deref(),
        Ok("a^{2} = \\sum_{i}^{n - 1}x")
    );
}

#[test]
fn argmin_の真下の字形を添字にする() {
    let mut b = B::new();
    for (k, c) in "argmin".chars().enumerate() {
        b.g(&c.to_string(), CMR, 1000 + k as i32 * 50, 1000, 100);
    }
    b.g("u", CMMI, 1135, 1100, 70);
    b.g("F", CMMI, 1320, 1000, 100);
    assert_eq!(b.assemble(true).as_deref(), Ok("\\argmin_{u}F"));
}

#[test]
fn アクセントの字形を真下の字形に付ける() {
    let mut b = B::new();
    b.g("x", CMMI, 1000, 1000, 100);
    b.g("\u{2C6}", CMR, 1005, 1000, 100);
    assert_eq!(b.assemble(true).as_deref(), Ok("\\hat{x}"));
}

#[test]
fn 大きな演算子の左にはみ出した下の添字を除いても次の演算子を飛ばさない() {
    // 1 つ目の ∑ の下の添字 `i=1` は左にはみ出し、2 つ目の ∑ の下の添字 j は ∑ より少し左から始まる。
    // 2 つ目の ∑ を飛ばすと、j は x の順で ∑ より前にあるので、∑ の添字にならない。
    let mut b = B::new();
    b.g("P", CMEX, 1000, 925, 100);
    b.g("i", CMMI, 960, 1030, 70);
    b.g("=", CMR, 990, 1030, 70);
    b.g("1", CMR, 1020, 1030, 70);
    b.g("P", CMEX, 1150, 925, 100);
    b.g("j", CMMI, 1145, 1030, 70);
    b.g("a", CMMI, 1250, 1000, 100);
    assert_eq!(b.assemble(false).as_deref(), Ok("\\sum_{i = 1}\\sum_{j}a"));
}

#[test]
fn 大きな演算子の上と下の添字の両方に同じ字形を入れない() {
    // c は上の添字 n とも下の添字 i ともベースラインが近く、どちらの続きにもなりうる。
    let mut b = B::new();
    b.g("P", CMEX, 1000, 925, 100);
    b.g("n", CMMI, 1015, 980, 70);
    b.g("i", CMMI, 1015, 1010, 70);
    b.g("c", CMMI, 1060, 995, 70);
    b.g("a", CMMI, 1150, 1000, 100);
    let tex = b.assemble(false).expect("組み立てられる");
    assert_eq!(tex.matches('c').count(), 1, "{tex}");
}

#[test]
fn 上の行の小さい字形を下の行の根号の指数にしない() {
    let mut b = B::new();
    b.g("x", CMMI, 1000, 1000, 100);
    b.g("=", CMR, 1060, 1000, 100);
    b.g("1", CMR, 1130, 1000, 100);
    b.g("2", CMR, 1185, 970, 70);
    b.g("y", CMMI, 1000, 1200, 100);
    b.g("=", CMR, 1060, 1200, 100);
    b.g("√", CMSY, 1180, 1200, 100);
    b.rule(1230, 1155, 60);
    b.g("a", CMMI, 1230, 1260, 100);
    let tex = b.assemble(true).expect("組み立てられる");
    assert!(tex.contains("\\sqrt{a}"), "{tex}");
    assert!(!tex.contains("\\sqrt["), "{tex}");
}

#[test]
fn アクセントは縦に最も近い字形に付ける() {
    // 横の中央は下の i のほうがわずかに近いが、i は縦に離れている。
    let mut b = B::new();
    b.g("n", CMMI, 1000, 900, 70);
    b.g("\u{2C6}", CMR, 1003, 900, 70);
    b.g("i", CMMI, 1004, 1100, 70);
    let tex = b.assemble(false).expect("組み立てられる");
    assert!(tex.contains("\\hat{n}"), "{tex}");
}

#[test]
fn 同じ仕事の中で箱を箱で包んで入れ子が深くなっても打ち切る() {
    // 同じ位置に重ねたアクセントは、1 つの仕事の中で箱をさらに箱で包む。
    let mut b = B::new();
    b.g("x", CMMI, 1000, 1000, 100);
    for k in 0..20 {
        b.g("\u{2C6}", CMR, 1000, 1000 - 5 * k, 100);
    }
    assert_eq!(b.assemble(false), Err(MathError::TooDeep));
}

#[test]
fn 字形の数が上限を超えたら打ち切る() {
    let mut b = B::new();
    for k in 0..=crate::limits::MAX_MATH_GLYPHS {
        b.g("x", CMMI, 1000 + (k as i32 % 100) * 50, 1000, 100);
    }
    assert_eq!(b.assemble(false), Err(MathError::TooManyGlyphs));
}

#[test]
fn 入れ子の深さが上限を超えたら打ち切る() {
    let mut b = B::new();
    // フォントサイズを 0.8 倍ずつ小さくしながら右上へずらし、上付きの中の上付きを 18 段重ねる。
    let mut size = 1000;
    let mut x = 1000;
    let mut y = 3000;
    for _ in 0..19 {
        b.g("x", CMMI, x, y, size);
        x += size / 2;
        y -= size * 3 / 10;
        size = size * 8 / 10;
    }
    assert_eq!(b.assemble(false), Err(MathError::TooDeep));
}

#[test]
fn tex_が上限の長さを超えたら打ち切る() {
    let mut b = B::new();
    for k in 0..2000 {
        b.g(
            "\u{1F600}\u{1F600}\u{1F600}\u{1F600}\u{1F600}\u{1F600}\u{1F600}\u{1F600}",
            CMR,
            1000 + k * 3,
            1000,
            100,
        );
    }
    assert_eq!(b.assemble(false), Err(MathError::TooLong));
}

// --- 数式の字形の見分け方（7 章「数式の字形の見分け方」） ---

#[test]
fn 関係の記号と数字を同じインライン数式に入れる() {
    let mut b = B::new();
    b.g("W", CMR, 800, 1000, 100);
    b.g("e", CMR, 850, 1000, 100);
    b.g("x", CMMI, 950, 1000, 100);
    b.g("=", CMR, 1030, 1000, 100);
    b.g("1", CMR, 1110, 1000, 100);
    b.g("a", CMR, 1210, 1000, 100);
    b.g("n", CMR, 1260, 1000, 100);
    b.g("d", CMR, 1310, 1000, 100);
    assert_eq!(b.inline_texts(), vec!["x=1".to_string()]);
}

#[test]
fn 本文の斜体の_1_文字の英字と括弧を_f_x_として見分ける() {
    let mut b = B::new();
    b.g("a", CMR, 800, 1000, 100);
    b.g("n", CMR, 850, 1000, 100);
    b.g("d", CMR, 900, 1000, 100);
    b.g("f", TIMES_ITALIC, 1000, 1000, 100);
    b.g("(", CMR, 1045, 1000, 100);
    b.g("x", TIMES_ITALIC, 1085, 1000, 100);
    b.g(")", CMR, 1130, 1000, 100);
    assert_eq!(b.inline_texts(), vec!["f(x)".to_string()]);
}

#[test]
fn 括弧の中が斜体の語か空なら_f_x_にしない() {
    let mut b = B::new();
    b.g("f", TIMES_ITALIC, 1000, 1000, 100);
    b.g("(", CMR, 1045, 1000, 100);
    b.g("a", TIMES_ITALIC, 1085, 1000, 100);
    b.g("b", TIMES_ITALIC, 1135, 1000, 100);
    b.g(")", CMR, 1180, 1000, 100);
    assert!(b.inline_texts().is_empty(), "{:?}", b.inline_texts());
    let mut b = B::new();
    b.g("f", TIMES_ITALIC, 1000, 1000, 100);
    b.g("(", CMR, 1045, 1000, 100);
    b.g(")", CMR, 1085, 1000, 100);
    assert!(b.inline_texts().is_empty(), "{:?}", b.inline_texts());
}

#[test]
fn 広げて入れた括弧は対にならなければ端でも途中でも外す() {
    // 右端の開き括弧（`x = (see`）。
    let mut b = B::new();
    b.g("x", CMMI, 1000, 1000, 100);
    b.g("=", CMR, 1060, 1000, 100);
    b.g("(", CMR, 1120, 1000, 100);
    b.g("s", CMR, 1160, 1000, 100);
    b.g("e", CMR, 1210, 1000, 100);
    b.g("e", CMR, 1260, 1000, 100);
    assert_eq!(b.inline_texts(), vec!["x=".to_string()]);
    // 左端の閉じ括弧と、その左の数字（`Sec. 2) + x`）。
    let mut b = B::new();
    b.g("S", CMR, 800, 1000, 100);
    b.g("e", CMR, 850, 1000, 100);
    b.g("c", CMR, 900, 1000, 100);
    b.g(".", CMR, 950, 1000, 100);
    b.g("2", CMR, 1020, 1000, 100);
    b.g(")", CMR, 1070, 1000, 100);
    b.g("+", CMR, 1130, 1000, 100);
    b.g("x", CMMI, 1190, 1000, 100);
    assert_eq!(b.inline_texts(), vec!["+x".to_string()]);
}

#[test]
fn 揃えの位置に使う関係の記号に演算の記号を含めない() {
    for c in ['=', '<', '>', '≤'] {
        assert!(symbols::is_relation(c), "{c}");
    }
    for c in ['+', '−', '÷', '∪', '⊕', '·'] {
        assert!(!symbols::is_relation(c), "{c}");
    }
}

#[test]
fn 語の右肩の脚注の番号は数式にしない() {
    let mut b = B::new();
    b.g("w", CMR, 800, 1000, 100);
    b.g("o", CMR, 850, 1000, 100);
    b.g("r", CMR, 900, 1000, 100);
    b.g("d", CMR, 950, 1000, 100);
    b.g(".", CMR, 1000, 1000, 100);
    b.g("1", CMR, 1030, 964, 70);
    b.g("T", CMR, 1120, 1000, 100);
    b.g("h", CMR, 1170, 1000, 100);
    assert!(b.inline_texts().is_empty());
}

#[test]
fn 閉じ括弧のすぐ後ろの句読点に付いた右肩の番号は数式にしない() {
    // `2011].²`
    let mut b = B::new();
    b.g("1", CMR, 800, 1000, 100);
    b.g("1", CMR, 850, 1000, 100);
    b.g("]", CMR, 900, 1000, 100);
    b.g(".", CMR, 950, 1000, 100);
    b.g("2", CMR, 1000, 964, 70);
    assert!(b.inline_texts().is_empty());
    assert_eq!(find_marks(&b.input, &b.group(), d(100)), vec![vec![4]]);
}

#[test]
fn 語の後ろに空白ほどの空きを置いた右肩の番号は数式にせず右肩の記号にする() {
    // `gradients ⁴.`：語と番号の間が本文の 0.4 倍空き、後ろに句読点が続く。
    let mut b = B::new();
    b.g("w", CMR, 800, 1000, 100);
    b.g("o", CMR, 850, 1000, 100);
    b.g("r", CMR, 900, 1000, 100);
    b.g("d", CMR, 950, 1000, 100);
    b.g("4", CMR, 1040, 964, 70);
    b.g(".", CMR, 1080, 1000, 100);
    assert!(b.inline_texts().is_empty());
    assert_eq!(find_marks(&b.input, &b.group(), d(100)), vec![vec![4]]);
}

#[test]
fn 語の後ろに空きを置いた右肩の記号でも数字でないか後ろに数式が続けば記号にしない() {
    // `exp ∗(`：数字でない上付き。
    let mut b = B::new();
    b.g("e", CMR, 800, 1000, 100);
    b.g("x", CMR, 850, 1000, 100);
    b.g("p", CMR, 900, 1000, 100);
    b.g("∗", CMSY, 990, 964, 70);
    b.g("(", CMR, 1030, 1000, 100);
    assert!(find_marks(&b.input, &b.group(), d(100)).is_empty());
    // `word ²x`：後ろに隙間なく数式の字形が続く数字。
    let mut b = B::new();
    b.g("w", CMR, 800, 1000, 100);
    b.g("o", CMR, 850, 1000, 100);
    b.g("r", CMR, 900, 1000, 100);
    b.g("d", CMR, 950, 1000, 100);
    b.g("2", CMR, 1040, 964, 70);
    b.g("x", CMMI, 1076, 1000, 100);
    assert!(find_marks(&b.input, &b.group(), d(100)).is_empty());
}

#[test]
fn 隣り合う字形のない本文の斜体の_1_文字は数式にしない() {
    let mut b = B::new();
    b.g("t", CMR, 800, 1000, 100);
    b.g("h", CMR, 850, 1000, 100);
    b.g("e", CMR, 900, 1000, 100);
    b.g("x", TIMES_ITALIC, 1000, 1000, 100);
    b.g("i", CMR, 1100, 1000, 100);
    b.g("s", CMR, 1150, 1000, 100);
    assert!(b.inline_texts().is_empty());
}

#[test]
fn 細工した長い行でも数式の判定は字形の数の_2_乗の時間をかけない() {
    // 本文の数字と括弧が 10 万個続き、右端だけに数式の字形がある行。
    // 範囲を広げる処理を変わらなくなるまで繰り返す書き方では、字形の数の 2 乗（100 億回）の手間がかかる。
    let mut b = B::new();
    for k in 0..100_000 {
        let text = if k % 3 == 0 { "(" } else { "1" };
        b.g(text, CMR, k * 50, 1000, 100);
    }
    b.g("x", CMMI, 100_000 * 50, 1000, 100);
    let spans = find_inline(&b.input, &b.group(), d(100));
    assert_eq!(spans.len(), 1);
}

// --- 別行数式（7 章「別行数式とインライン数式」） ---

#[test]
fn 中央の数式の行から式の番号を外し_別行数式にする() {
    let mut b = B::new();
    for (k, c) in "Thetextbeforetheequationisherenow".chars().enumerate() {
        b.g(&c.to_string(), CMR, 1340 + k as i32 * 100, 900, 100);
    }
    b.g("a", CMMI, 2900, 1100, 100);
    b.g("=", CMR, 2980, 1100, 100);
    b.g("b", CMMI, 3080, 1100, 100);
    b.g("(", CMR, 4600, 1100, 100);
    b.g("2", CMR, 4650, 1100, 100);
    b.g(")", CMR, 4700, 1100, 100);
    let mut first: Vec<usize> = (0..33).collect();
    first.sort_by_key(|&i| b.input.glyphs[i].x);
    let lines = vec![
        crate::lines::make_line(&b.input, 0, first).expect("行"),
        crate::lines::make_line(&b.input, 0, (33..39).collect()).expect("行"),
    ];
    let found = find_display_in_column(&b.input, &lines, d(1340), d(4750), d(100));
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].lines, vec![1]);
    assert_eq!(found[0].span.number.as_deref(), Some(&b"2"[..]));
    assert_eq!(found[0].span.glyphs, vec![33, 34, 35]);
}

#[test]
fn 別行数式にした行の空白だけの字形も別行数式の字形に入れる() {
    // 5 章の Glyph の決まりでは空白だけの字形は作らないが、細工した入力には現れうる。
    // 行は別行数式に移るので、空白の字形を数式の字形に入れなければ、どのブロックにも入らずに落ちる。
    let mut b = B::new();
    for (k, c) in "Thetextbeforetheequationisherenow".chars().enumerate() {
        b.g(&c.to_string(), CMR, 1340 + k as i32 * 100, 900, 100);
    }
    b.g("a", CMMI, 2900, 1100, 100);
    b.g(" ", CMR, 2950, 1100, 100);
    b.g("=", CMR, 2980, 1100, 100);
    b.g("b", CMMI, 3080, 1100, 100);
    let lines = vec![
        crate::lines::make_line(&b.input, 0, (0..33).collect()).expect("行"),
        crate::lines::make_line(&b.input, 0, (33..37).collect()).expect("行"),
    ];
    let found = find_display_in_column(&b.input, &lines, d(1340), d(4640), d(100));
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].lines, vec![1]);
    let mut glyphs = found[0].span.glyphs.clone();
    glyphs.sort_unstable();
    assert_eq!(glyphs, vec![33, 34, 35, 36]);
    // 空白の字形は TeX を変えない。
    let mut without = found[0].span.clone();
    without.glyphs.retain(|&g| g != 34);
    assert_eq!(
        assemble(&b.input, &found[0].span, true, d(100)),
        assemble(&b.input, &without, true, d(100))
    );
}

/// 本文の行と、2 行の別行数式（`a=b` と `c=d`）と、式の番号だけの行 `number` を置く（座標は 0.1 pt 単位）。
/// 別行数式の縦の範囲は 103〜124 pt、右端は 313 pt。`inline` があれば、1 行目の右に式の番号として置く。
/// 行は、本文、別行数式の 1 行目、式の番号だけの行、別行数式の 2 行目の順。
fn two_line_display(number: &str, x: i32, baseline: i32, inline: Option<&str>) -> (B, Vec<Line>) {
    let mut b = B::new();
    for (k, c) in "Thetextbeforetheequationisherenow".chars().enumerate() {
        b.g(&c.to_string(), CMR, 1340 + k as i32 * 100, 900, 100);
    }
    let first_start = b.input.glyphs.len();
    b.g("a", CMMI, 2900, 1100, 100);
    b.g("=", CMR, 2980, 1100, 100);
    b.g("b", CMMI, 3080, 1100, 100);
    if let Some(n) = inline {
        for (k, c) in format!("({n})").chars().enumerate() {
            b.g(&c.to_string(), CMR, 4500 + k as i32 * 50, 1100, 100);
        }
    }
    let number_start = b.input.glyphs.len();
    for (k, c) in number.chars().enumerate() {
        b.g(&c.to_string(), CMR, x + k as i32 * 50, baseline, 100);
    }
    let second_start = b.input.glyphs.len();
    b.g("c", CMMI, 2900, 1220, 100);
    b.g("=", CMR, 2980, 1220, 100);
    b.g("d", CMMI, 3080, 1220, 100);
    let end = b.input.glyphs.len();
    let lines = vec![
        crate::lines::make_line(&b.input, 0, (0..first_start).collect()).expect("行"),
        crate::lines::make_line(&b.input, 0, (first_start..number_start).collect()).expect("行"),
        crate::lines::make_line(&b.input, 0, (number_start..second_start).collect()).expect("行"),
        crate::lines::make_line(&b.input, 0, (second_start..end).collect()).expect("行"),
    ];
    (b, lines)
}

/// 別行数式の式の番号（番号のない別行数式は `None`）。
fn display_numbers(b: &B, lines: &[Line]) -> Vec<Option<String>> {
    find_display_in_column(&b.input, lines, d(1340), d(4750), d(100))
        .iter()
        .map(|dm| {
            dm.span
                .number
                .as_ref()
                .map(|n| String::from_utf8_lossy(n).to_string())
        })
        .collect()
}

#[test]
fn 行と行の間の高さにある式の番号だけの行を右の別行数式の番号にする() {
    let (b, lines) = two_line_display("(3)", 4600, 1185, None);
    let found = find_display_in_column(&b.input, &lines, d(1340), d(4750), d(100));
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].lines, vec![1, 2, 3]);
    assert_eq!(found[0].span.number.as_deref(), Some(&b"3"[..]));
}

#[test]
fn 付録の番号と英字の付いた番号も式の番号だけの行として読む() {
    for (number, expected) in [("(A.1)", "A.1"), ("(3a)", "3a")] {
        let (b, lines) = two_line_display(number, 4500, 1185, None);
        assert_eq!(
            display_numbers(&b, &lines),
            vec![Some(expected.to_string())],
            "{number}"
        );
    }
}

#[test]
fn 英数字とピリオドのほかを含む括弧は式の番号だけの行にしない() {
    let (b, lines) = two_line_display("(a+b)", 4500, 1185, None);
    assert_eq!(display_numbers(&b, &lines), vec![None]);
}

#[test]
fn 別行数式の右端から本文のフォントサイズ以内の番号だけの行は別行数式の番号にしない() {
    // 別行数式の右端は 313 pt。番号の左端は 7 pt 右で、本文のフォントサイズ（10 pt）以内。
    // 英字を含む番号にする。英字を含まない番号は、横の隙間が 1.5 倍以内の数式の断片として別行数式の候補にまとまるため。
    let (b, lines) = two_line_display("(3a)", 3200, 1185, None);
    assert_eq!(display_numbers(&b, &lines), vec![None]);
}

#[test]
fn 縦の中心が別行数式の縦の範囲の外にある番号だけの行は別行数式の番号にしない() {
    // 番号の縦の中心は 127.5 pt で、別行数式の下端（124 pt）より下。
    let (b, lines) = two_line_display("(3)", 4600, 1300, None);
    assert!(
        display_numbers(&b, &lines)
            .iter()
            .all(|n| n.as_deref() != Some("3")),
        "{:?}",
        display_numbers(&b, &lines)
    );
}

#[test]
fn 番号のある別行数式には式の番号だけの行を付けない() {
    let (b, lines) = two_line_display("(3)", 4600, 1185, Some("1"));
    assert_eq!(display_numbers(&b, &lines), vec![Some("1".to_string())]);
}

#[test]
fn 左に寄った数式の行は別行数式にしない() {
    let mut b = B::new();
    for (k, c) in "Thetextbeforetheequationisherenow".chars().enumerate() {
        b.g(&c.to_string(), CMR, 1340 + k as i32 * 100, 900, 100);
    }
    b.g("a", CMMI, 1340, 1100, 100);
    b.g("=", CMR, 1420, 1100, 100);
    b.g("b", CMMI, 1520, 1100, 100);
    let lines = vec![
        crate::lines::make_line(&b.input, 0, (0..33).collect()).expect("行"),
        crate::lines::make_line(&b.input, 0, (33..36).collect()).expect("行"),
    ];
    assert!(find_display_in_column(&b.input, &lines, d(1340), d(4640), d(100)).is_empty());
}

#[test]
fn 本文の行の対のない_cmex_の左の区切りは下の別行数式を本文の行にまとめない() {
    // 段落の 1 行目に、行末で分かれたインライン数式の `\bigl\{`（CMEX）を置き、右の区切りは 2 行目に置く。
    // その下の中央の別行数式 `x = y` は、区切りの縦の範囲から 1 em 以内にあり、区切りより右から始まる。
    let mut b = B::new();
    for (k, c) in "Weconsiderthesum".chars().enumerate() {
        b.g(&c.to_string(), CMR, 1340 + k as i32 * 50, 900, 100);
    }
    b.g("{", CMEX, 2200, 900, 100);
    b.g("a", CMMI, 2260, 900, 100);
    b.g("+", CMR, 2330, 900, 100);
    for (k, c) in "andsoonuntiltheend".chars().enumerate() {
        b.g(&c.to_string(), CMR, 2450 + k as i32 * 50, 900, 100);
    }
    let s1 = b.input.glyphs.len();
    b.g("b", CMMI, 1340, 1020, 100);
    b.g("}", CMEX, 1400, 1020, 100);
    for (k, c) in "whichisdefinedbelowas".chars().enumerate() {
        b.g(&c.to_string(), CMR, 1480 + k as i32 * 50, 1020, 100);
    }
    let s2 = b.input.glyphs.len();
    b.g("x", CMMI, 2950, 1180, 100);
    b.g("=", CMR, 3030, 1180, 100);
    b.g("y", CMMI, 3130, 1180, 100);
    let e = b.input.glyphs.len();
    let mk =
        |r: std::ops::Range<usize>| crate::lines::make_line(&b.input, 0, r.collect()).expect("行");
    let lines = vec![mk(0..s1), mk(s1..s2), mk(s2..e)];
    let found = find_display_in_column(&b.input, &lines, d(1340), d(4750), d(100));
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].lines, vec![2]);
}

#[test]
fn 本文の行の対になった_cmex_の区切りは上の別行数式を本文の行にまとめない() {
    // 中央の別行数式 `x = y` の 1 em 以内の下に、対になった `\bigl\{ a \bigr\}`（CMEX）を含む本文の行を置く
    // （DPO の論文の PDF の式 (1) と、その下の `D = {…}_{i=1}^N` の行、2026-12-07）。
    let mut b = B::new();
    b.g("x", CMMI, 2950, 900, 100);
    b.g("=", CMR, 3030, 900, 100);
    b.g("y", CMMI, 3130, 900, 100);
    let s1 = b.input.glyphs.len();
    for (k, c) in "Assumingadatasetof".chars().enumerate() {
        b.g(&c.to_string(), CMR, 1340 + k as i32 * 50, 1050, 100);
    }
    b.g("{", CMEX, 2900, 1010, 100);
    b.g("a", CMMI, 2980, 1050, 100);
    b.g("}", CMEX, 3060, 1010, 100);
    for (k, c) in "sampledfromthemodel".chars().enumerate() {
        b.g(&c.to_string(), CMR, 3200 + k as i32 * 50, 1050, 100);
    }
    let e = b.input.glyphs.len();
    let mk =
        |r: std::ops::Range<usize>| crate::lines::make_line(&b.input, 0, r.collect()).expect("行");
    let lines = vec![mk(0..s1), mk(s1..e)];
    let found = find_display_in_column(&b.input, &lines, d(1340), d(4750), d(100));
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].lines, vec![0]);
}

#[test]
fn cases_の下の行の連なりから離れた別行数式は_cases_にまとめない() {
    // f = \{ と 2 行 2 列の中身の下、cases の 2 行目から 1 em より離れたところに、区切りより右から始まる別行数式 g = 2 を置く。
    // g = 2 の上端は、区切りの縦の範囲（ベースラインの下へ 3 em）から 1 em 以内にある。
    let mut b = B::new();
    for (k, c) in "Thetextbeforetheequationisherenow".chars().enumerate() {
        b.g(&c.to_string(), CMR, 1340 + k as i32 * 100, 800, 100);
    }
    let s1 = b.input.glyphs.len();
    b.g("f", CMMI, 2800, 1075, 100);
    b.g("=", CMR, 2880, 1075, 100);
    b.g("(", CMEX, 3000, 960, 100);
    let s2 = b.input.glyphs.len();
    b.g("a", CMMI, 3080, 1000, 100);
    b.g("b", CMMI, 3240, 1000, 100);
    let s3 = b.input.glyphs.len();
    b.g("c", CMMI, 3080, 1150, 100);
    b.g("d", CMMI, 3240, 1150, 100);
    let s4 = b.input.glyphs.len();
    b.g("g", CMMI, 3020, 1400, 100);
    b.g("=", CMR, 3070, 1400, 100);
    b.g("2", CMR, 3120, 1400, 100);
    let e = b.input.glyphs.len();
    let mk =
        |r: std::ops::Range<usize>| crate::lines::make_line(&b.input, 0, r.collect()).expect("行");
    let lines = vec![mk(0..s1), mk(s1..s2), mk(s2..s3), mk(s3..s4), mk(s4..e)];
    let found = find_display_in_column(&b.input, &lines, d(1340), d(4750), d(100));
    let groups: Vec<Vec<usize>> = found.iter().map(|f| f.lines.clone()).collect();
    assert_eq!(groups, vec![vec![1, 2, 3], vec![4]]);
    assert_eq!(
        assemble(&b.input, &found[1].span, true, d(100))
            .map(|t| String::from_utf8(t).unwrap_or_default()),
        Ok("g = 2".to_string())
    );
}

// --- 性質（14 章「安全性」、ADR-0006 の証明の候補 4） ---

/// 子が自分より前の箱だけを指す、無作為な箱の木。
fn arbitrary_tree() -> impl Strategy<Value = Tree> {
    let node = (0u8..15, any::<u8>(), any::<u16>(), ".{0,6}", any::<u64>());
    prop::collection::vec(node, 1..40).prop_map(|specs| {
        let mut nodes: Vec<Node> = Vec::new();
        for (k, (kind, byte, cmd, text, pick)) in specs.into_iter().enumerate() {
            let child = |salt: u64| {
                if k == 0 {
                    0
                } else {
                    (pick.wrapping_add(salt) % k as u64) as usize
                }
            };
            let cmd = cmd % (tex::COMMANDS.len() as u16 + 3);
            let node = if k == 0 {
                Node::Char(byte)
            } else {
                match kind {
                    0 => Node::Char(byte),
                    1 => Node::Cmd(cmd),
                    2 => Node::Text(text.into_bytes()),
                    3 => Node::Row(vec![child(1), child(2)]),
                    4 => Node::Group(cmd, child(1)),
                    5 => Node::Frac(child(1), child(2)),
                    6 => Node::Root(child(1), child(2)),
                    7 => Node::Scripts(child(1), Some(child(2)), Some(child(3))),
                    8 => Node::LeftRight(tex::Delim::Brace, child(1), tex::Delim::Angle),
                    9 => Node::Escaped(byte),
                    10 => Node::Aligned(vec![child(1), child(2)]),
                    11 => Node::Cases(vec![child(1), child(2)]),
                    12 => Node::Overset(child(1), child(2)),
                    13 => Node::Mono(text.into_bytes()),
                    _ => Node::AlignMark,
                }
            };
            nodes.push(node);
        }
        Tree {
            root: nodes.len() - 1,
            nodes,
        }
    })
}

proptest! {
    // ADR-0006 の証明の候補 4：書き出した TeX は、波括弧が釣り合い、コマンドが許可リストの中にある。
    // aligned の外の揃え（&）は、書き出しが失敗にする。
    #[test]
    fn 書き出しに成功した_tex_は検査を通る(tree in arbitrary_tree()) {
        if let Ok(tex) = tex::write_tex(&tree) {
            prop_assert!(check_tex(&tex), "{}", String::from_utf8_lossy(&tex));
        }
    }

    #[test]
    fn どんな文字列を包んでも_check_tex_を通る(s in ".{0,40}") {
        let mut tex = b"\\text{".to_vec();
        push_text_escaped(&mut tex, s.as_bytes());
        tex.push(b'}');
        prop_assert!(check_tex(&tex));
    }

    // 設計書 14 章「安全性」：どんな入力でも panic せず、組み立てた TeX は検査を通る。
    #[test]
    fn どんな入力でも数式の判定と組み立ては_panic_せず検査を通る(input in arbitrary_input()) {
        let body = crate::lines::body_font_size(&input);
        for page in 0..input.pages.len() {
            let (lines, _) = crate::lines::build_page_lines(&input, page);
            for dm in find_display(&input, &lines, body) {
                if let Ok(tex) = assemble(&input, &dm.span, true, body) {
                    prop_assert!(check_tex(&tex));
                }
            }
            let group = LineGroup { page, lines };
            for span in find_inline(&input, &group, body) {
                if let Ok(tex) = assemble(&input, &span, false, body) {
                    prop_assert!(check_tex(&tex));
                }
            }
        }
    }
}

// --- DPO、LLaMA、Attention の数式（2026-12-07） ---

/// 本文の立体の Times のフォント（`B::new` のフォントの列の後ろに足す）。
fn add_times(b: &mut B) -> usize {
    b.input.fonts.push(Font {
        name: b"NimbusRomNo9L-Regu".to_vec(),
        flags: 0,
        math_class: MathClass::None,
    });
    b.input.fonts.len() - 1
}

/// `text` の各文字を、`font` の字形として x から幅（フォントサイズの 0.5 倍）ずつ詰めて置く。
fn put(b: &mut B, text: &str, font: usize, x: i32, y: i32, size: i32) {
    for (k, c) in text.chars().enumerate() {
        b.g(&c.to_string(), font, x + k as i32 * size / 2, y, size);
    }
}

#[test]
fn cmsy_の縦線と波括弧は文字にする() {
    // DPO の PDF では、CMSY の 0x6A（mid）が `|` として返る。
    let mut b = B::new();
    b.g("y", CMMI, 1000, 1000, 100);
    b.g("|", CMSY, 1050, 1000, 100);
    b.g("x", CMMI, 1100, 1000, 100);
    assert_eq!(b.assemble(false).as_deref(), Ok("y|x"));
    let mut b = B::new();
    b.g("{", CMSY, 1000, 1000, 100);
    b.g("x", CMMI, 1050, 1000, 100);
    b.g("}", CMSY, 1100, 1000, 100);
    assert_eq!(b.assemble(false).as_deref(), Ok("\\{x\\}"));
}

#[test]
fn 左右に空きのある縦線は_mid_にする() {
    // y と | の間、| と x の間を 3 pt 空ける（フォントサイズの 0.15 倍を超える）。
    let mut b = B::new();
    b.g("y", CMMI, 1000, 1000, 100);
    b.g("|", CMSY, 1080, 1000, 100);
    b.g("x", CMMI, 1160, 1000, 100);
    assert_eq!(b.assemble(false).as_deref(), Ok("y \\mid x"));
}

#[test]
fn 隙間なく続く縦線は外側の空きで_mid_にする() {
    // KL の `p \mid\mid q`：2 本の縦線の間は空かず、外側だけが空く。
    let mut b = B::new();
    b.g("p", CMMI, 1000, 1000, 100);
    b.g("|", CMSY, 1080, 1000, 100);
    b.g("|", CMSY, 1130, 1000, 100);
    b.g("q", CMMI, 1210, 1000, 100);
    let tex = b.assemble(false).expect("組み立てられる");
    assert_eq!(tex.matches("\\mid").count(), 2, "{tex}");
}

#[test]
fn 横に並んだ_cmex_の波括弧の部品を_underbrace_にし下の字を説明にする() {
    // plain TeX の \upbracefill の部品（| { z }）を a + b の下に置き、その下に小さい k を置く。
    let mut b = B::new();
    b.g("a", CMMI, 1000, 1000, 100);
    b.g("+", CMR, 1050, 1000, 100);
    b.g("b", CMMI, 1100, 1000, 100);
    for (k, c) in ["|", "{", "z", "}"].iter().enumerate() {
        b.g(c, CMEX, 1000 + k as i32 * 50, 1060, 100);
    }
    b.g("k", CMMI, 1080, 1140, 70);
    assert_eq!(b.assemble(true).as_deref(), Ok("\\underbrace{a + b}_{k}"));
}

#[test]
fn 上に並んだ_cmex_の波括弧の部品を_overbrace_にし上の字を説明にする() {
    let mut b = B::new();
    b.g("k", CMMI, 1080, 860, 70);
    for (k, c) in ["z", "}", "|", "{"].iter().enumerate() {
        b.g(c, CMEX, 1000 + k as i32 * 50, 900, 100);
    }
    b.g("a", CMMI, 1000, 1000, 100);
    b.g("+", CMR, 1050, 1000, 100);
    b.g("b", CMMI, 1100, 1000, 100);
    assert_eq!(b.assemble(true).as_deref(), Ok("\\overbrace{a + b}^{k}"));
}

#[test]
fn 背の高い区切りが_1_本の行にしかかからなければ行ごとに組み_左端でそろえる() {
    // 1 行目は x = だけで、2 行目に \biggl[（cmex10 の 0x14、深さ 2.4 em）と a。
    let mut b = B::new();
    b.g("x", CMMI, 1000, 1000, 100);
    b.g("=", CMR, 1080, 1000, 100);
    b.g("\u{14}", CMEX, 1000, 1150, 100);
    b.g("a", CMMI, 1080, 1200, 100);
    b.g("\u{15}", CMEX, 1140, 1150, 100);
    assert_eq!(
        b.assemble(true).as_deref(),
        Ok("\\begin{aligned} &x = \\\\ &\\biggl[a\\biggr] \\end{aligned}")
    );
}

#[test]
fn 本文の語の右下の添字だけのインライン数式は空の基準の添字にする() {
    // LLaMA の `tCO$_2$eq`：Times の CO の右下に 7 pt の 2 を 1.5 pt 下げて置く。
    let mut b = B::new();
    let times = add_times(&mut b);
    put(&mut b, "CO", times, 1000, 1000, 100);
    b.g("2", CMR, 1100, 1015, 70);
    put(&mut b, "eq", times, 1135, 1000, 100);
    let spans = find_inline(&b.input, &b.group(), d(100));
    assert_eq!(spans.len(), 1);
    let tex =
        assemble(&b.input, &spans[0], false, d(100)).map(|t| String::from_utf8(t).expect("UTF-8"));
    assert_eq!(tex.as_deref(), Ok("{}_{2}"));
}

#[test]
fn times_の語の句読点とハイフンは_text_の語に入れる() {
    let mut b = B::new();
    let times = add_times(&mut b);
    put(&mut b, "Thm.", times, 1000, 1000, 100);
    b.g("1", CMR, 1250, 1000, 100);
    assert_eq!(b.assemble(false).as_deref(), Ok("\\text{Thm. }1"));
    let mut b = B::new();
    let times = add_times(&mut b);
    put(&mut b, "GPU-h", times, 1000, 1000, 100);
    assert_eq!(b.assemble(false).as_deref(), Ok("\\text{GPU-h}"));
}

#[test]
fn 等幅のフォントの語は_texttt_にする() {
    // LLaMA の `$P(\texttt{completion}|\texttt{context})$`（2026-12-07）。
    let mut b = B::new();
    b.input.fonts.push(Font {
        name: b"CMTT7".to_vec(),
        flags: 0,
        math_class: MathClass::None,
    });
    let tt = b.input.fonts.len() - 1;
    b.g("P", CMMI, 1000, 1000, 100);
    b.g("(", CMR, 1050, 1000, 100);
    put(&mut b, "word", tt, 1100, 1000, 100);
    b.g("|", CMSY, 1300, 1000, 100);
    put(&mut b, "ctx", tt, 1350, 1000, 100);
    b.g(")", CMR, 1500, 1000, 100);
    assert_eq!(
        b.assemble(false).as_deref(),
        Ok("P(\\texttt{word}|\\texttt{ctx})")
    );
}

#[test]
fn 等幅のフォントの語の前後の空白は_texttt_の中に入れる() {
    let mut b = B::new();
    b.input.fonts.push(Font {
        name: b"CMTT10".to_vec(),
        flags: 0,
        math_class: MathClass::None,
    });
    let tt = b.input.fonts.len() - 1;
    b.g("x", CMMI, 1000, 1000, 100);
    put(&mut b, "if", tt, 1100, 1000, 100);
    b.g("y", CMMI, 1250, 1000, 100);
    assert_eq!(b.assemble(false).as_deref(), Ok("x\\texttt{ if }y"));
}

#[test]
fn 数式の字形に隙間なくはさまれた語はインライン数式に入れる() {
    // LLaMA の `of $P(\texttt{word}|\texttt{ctx})$`。
    let mut b = B::new();
    let times = add_times(&mut b);
    put(&mut b, "of", times, 900, 1000, 100);
    b.g("P", CMMI, 1050, 1000, 100);
    b.g("(", CMR, 1100, 1000, 100);
    put(&mut b, "word", times, 1150, 1000, 100);
    b.g("|", CMSY, 1350, 1000, 100);
    put(&mut b, "ctx", times, 1400, 1000, 100);
    b.g(")", CMR, 1550, 1000, 100);
    assert_eq!(b.inline_texts(), vec!["P(word|ctx)".to_string()]);
}

/// 字形の番号の範囲ごとに 1 本の行を作る。
fn rows_of(b: &B, rows: &[std::ops::Range<usize>]) -> Vec<Line> {
    rows.iter()
        .map(|r| crate::lines::make_line(&b.input, 0, r.clone().collect()).expect("行"))
        .collect()
}

#[test]
fn 本文が_times_の段では_cmr_の語の多い中央の行を別行数式にする() {
    // Attention の `\mathrm{Concat}(x) = y`：CMR の英字が 6 字、数式の斜体が 2 字。段は 134〜475 pt。
    let mut b = B::new();
    let times = add_times(&mut b);
    put(
        &mut b,
        "Thetextbeforetheequationisherenow",
        times,
        1340,
        900,
        100,
    );
    let start = b.input.glyphs.len();
    put(&mut b, "Concat(", CMR, 2700, 1100, 100);
    b.g("x", CMMI, 3050, 1100, 100);
    b.g(")", CMR, 3100, 1100, 100);
    b.g("=", CMR, 3200, 1100, 100);
    b.g("y", CMMI, 3300, 1100, 100);
    let end = b.input.glyphs.len();
    let lines = rows_of(&b, &[0..start, start..end]);
    let found = find_display_in_column(&b.input, &lines, d(1340), d(4750), d(100));
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].lines, vec![1]);
}

#[test]
fn 横に並んだ波括弧のある候補は中央揃えでなくても別行数式にし説明の行もまとめる() {
    // DPO の 4 章の勾配の式：段の左に寄せた a + b の下に波括弧の部品、その下に説明の英字。
    let mut b = B::new();
    let times = add_times(&mut b);
    put(
        &mut b,
        "Thetextbeforetheequationisherenow",
        times,
        1340,
        900,
        100,
    );
    let body = b.input.glyphs.len();
    b.g("a", CMMI, 1400, 1100, 100);
    b.g("+", CMR, 1450, 1100, 100);
    b.g("b", CMMI, 1500, 1100, 100);
    let pieces = b.input.glyphs.len();
    for (k, c) in ["|", "{", "z", "}"].iter().enumerate() {
        b.g(c, CMEX, 1400 + k as i32 * 50, 1160, 100);
    }
    let note = b.input.glyphs.len();
    put(&mut b, "note", times, 1460, 1240, 70);
    let end = b.input.glyphs.len();
    let lines = rows_of(&b, &[0..body, body..pieces, pieces..note, note..end]);
    let found = find_display_in_column(&b.input, &lines, d(1340), d(4750), d(100));
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].lines, vec![1, 2, 3]);
}

#[test]
fn 大きさの分かる区切りの縦の範囲の外の行は区切りの行とまとめない() {
    // DPO の式 (4) の下の本文の行の `\Bigl( 1 \Bigr)` の断片（ベースライン 106 pt、深さ 1.8 em）が、
    // 7 pt 上にある番号付きの別行数式の行（ベースライン 90 pt）の字形を、区切りの内側の x の範囲に持つ。
    let mut b = B::new();
    b.g("Z", CMMI, 2900, 900, 100);
    b.g("=", CMR, 2980, 900, 100);
    b.g("1", CMR, 3080, 900, 100);
    put(&mut b, "(4)", CMR, 4500, 900, 100);
    let lower = b.input.glyphs.len();
    // 断片は段の中央からずらし、それだけでは別行数式にならないようにする。
    b.g("\u{10}", CMEX, 2700, 1060, 100);
    b.g("1", CMR, 2800, 1060, 100);
    b.g("\u{11}", CMEX, 3150, 1060, 100);
    let end = b.input.glyphs.len();
    let lines = rows_of(&b, &[0..lower, lower..end]);
    let found = find_display_in_column(&b.input, &lines, d(1340), d(4750), d(100));
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].lines, vec![0]);
}

/// 本文の Times の行を 4 本（間隔 12 pt）並べ、最後に `\text{Whis} = \text{GPU…}` の幅の広い行をベースライン `y` に置く。
fn wide_relation_line(y: i32) -> (B, Vec<Line>) {
    let mut b = B::new();
    let times = add_times(&mut b);
    let mut rows = Vec::new();
    for k in 0..4 {
        let s = b.input.glyphs.len();
        put(
            &mut b,
            "Thetextbeforetheequationisherenowok",
            times,
            1340,
            900 + k * 120,
            100,
        );
        rows.push(s..b.input.glyphs.len());
    }
    let s = b.input.glyphs.len();
    put(&mut b, "Whis", times, 1340, y, 100);
    b.g("=", CMR, 1600, y, 100);
    put(&mut b, "GPUpowerconsumptionandPUEok", times, 1700, y, 100);
    rows.push(s..b.input.glyphs.len());
    let lines = rows_of(&b, &rows);
    (b, lines)
}

#[test]
fn 前後の行から離れた関係の記号のある幅の広い行は別行数式にする() {
    // LLaMA の 6 章の Wh の式：段の幅いっぱいの語の多い行が、本文の行の間隔の 2 倍あけて段の最後に置かれる。
    let (b, lines) = wide_relation_line(1500);
    let found = find_display_in_column(&b.input, &lines, d(1340), d(4750), d(100));
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].lines, vec![4]);
    // 本文の行の間隔で続く同じ行は、別行数式にしない。
    let (b, lines) = wide_relation_line(1380);
    assert!(find_display_in_column(&b.input, &lines, d(1340), d(4750), d(100)).is_empty());
}

#[test]
fn 先頭の演算の記号の後ろが空いていればインライン数式の先頭に空の要素を置く() {
    // Attention の `length $+ 50$`：+ と 50 の間を 2.5 pt 空ける。
    let mut b = B::new();
    let times = add_times(&mut b);
    put(&mut b, "length", times, 700, 1000, 100);
    b.g("+", CMR, 1050, 1000, 100);
    put(&mut b, "50", CMR, 1125, 1000, 100);
    let spans = find_inline(&b.input, &b.group(), d(100));
    assert_eq!(spans.len(), 1);
    let tex =
        assemble(&b.input, &spans[0], false, d(100)).map(|t| String::from_utf8(t).expect("UTF-8"));
    assert_eq!(tex.as_deref(), Ok("{} + 50"));
}

#[test]
fn 語の並びの途中に関係の記号のある離れた行は別行数式にしない() {
    // ACM の CCS Concepts の行：`Computing methodologies → Shape analysis` が前後の行から離れて置かれる。
    let mut b = B::new();
    let times = add_times(&mut b);
    let mut rows = Vec::new();
    for k in 0..4 {
        let s = b.input.glyphs.len();
        put(
            &mut b,
            "Thetextbeforetheequationisherenowok",
            times,
            1340,
            900 + k * 120,
            100,
        );
        rows.push(s..b.input.glyphs.len());
    }
    let s = b.input.glyphs.len();
    put(&mut b, "Computing", times, 1340, 1500, 100);
    put(&mut b, "methodologies", times, 1840, 1500, 100);
    b.g("→", CMSY, 2600, 1500, 100);
    put(&mut b, "Shapeanalysisandmore", times, 2700, 1500, 100);
    rows.push(s..b.input.glyphs.len());
    let lines = rows_of(&b, &rows);
    assert!(find_display_in_column(&b.input, &lines, d(1340), d(4750), d(100)).is_empty());
}

// --- ReMemSplat（arXiv 2612.17335v1）で見つかった崩れ（cases/ の 20261212-rememsplat-math、2026-12-12） ---

#[test]
fn 異体字セレクター付きの_cmex_の括弧は文字コードの大きさの区切りにする() {
    // TeX Live の pdfTeX の CMEX の ToUnicode は `\bigl(` を U+0028 U+FE01 にする。
    let mut b = B::new();
    b.g("(\u{FE01}", CMEX, 1000, 960, 100);
    b.g("a", CMMI, 1050, 1000, 100);
    b.g(")\u{FE01}", CMEX, 1100, 960, 100);
    assert_eq!(b.assemble(true).as_deref(), Ok("\\bigl(a\\bigr)"));
}

#[test]
fn 異体字セレクター付きの_cmex_の総和は大きな演算子にする() {
    let mut b = B::new();
    b.g("\u{2211}\u{FE02}", CMEX, 1000, 1000, 100);
    b.g("x", CMMI, 1150, 1000, 100);
    assert_eq!(b.assemble(true).as_deref(), Ok("\\sum x"));
}

#[test]
fn 異体字セレクターの番号が表にない_cmex_の字形は失敗にする() {
    let mut b = B::new();
    b.g("(\u{FE09}", CMEX, 1000, 960, 100);
    b.g("a", CMMI, 1050, 1000, 100);
    assert_eq!(b.assemble(true), Err(MathError::Unsupported));
}

#[test]
fn 部品を積んだ二重の縦線は左右の区切りにする() {
    // `\Big\|` は、U+20E6 の伸ばす部品を縦に 2 つ積んで描かれる。
    let mut b = B::new();
    b.g("\u{20E6}", CMEX, 1000, 940, 100);
    b.g("\u{20E6}", CMEX, 1000, 1000, 100);
    b.g("a", CMMI, 1060, 1000, 100);
    b.g("\u{20E6}", CMEX, 1120, 940, 100);
    b.g("\u{20E6}", CMEX, 1120, 1000, 100);
    assert_eq!(b.assemble(true).as_deref(), Ok("\\left\\| a \\right\\|"));
}

#[test]
fn 対にならない縦線の部品の列は数式を失敗にする() {
    let mut b = B::new();
    b.g("a", CMMI, 1000, 1000, 100);
    b.g("\u{20E6}", CMEX, 1060, 940, 100);
    b.g("\u{20E6}", CMEX, 1060, 1000, 100);
    assert!(b.assemble(true).is_err());
}

#[test]
fn 別の行にある縦線の部品の列は左右を決めずに数式を失敗にする() {
    // 2 行の `aligned` の各行の `\Big\| a \Big\|`。同じ x の列が 1 本にまとまらず、行をまたいで対にもならない。
    let mut b = B::new();
    for y in [1000, 1200] {
        b.g("\u{20E6}", CMEX, 1000, y - 60, 100);
        b.g("\u{20E6}", CMEX, 1000, y, 100);
        b.g("a", CMMI, 1060, y, 100);
        b.g("\u{20E6}", CMEX, 1120, y - 60, 100);
        b.g("\u{20E6}", CMEX, 1120, y, 100);
    }
    assert!(b.assemble(true).is_err());
}

#[test]
fn マイクロ記号と増分とオーム記号はギリシャ文字のコマンドにする() {
    let mut b = B::new();
    b.g("\u{00B5}", CMMI, 1000, 1000, 100);
    b.g("\u{2206}", CMR, 1060, 1000, 100);
    b.g("\u{2126}", CMR, 1120, 1000, 100);
    assert_eq!(b.assemble(false).as_deref(), Ok("\\mu\\Delta\\Omega"));
}

#[test]
fn 合字の字形も立体の英字の続きに入れる() {
    // pdf.js は合字 fi を 2 文字の 1 つの字形として返す。
    let mut b = B::new();
    b.g("r", CMR, 1000, 1000, 100);
    b.g("e", CMR, 1050, 1000, 100);
    b.g("fi", CMR, 1100, 1000, 100);
    b.g("n", CMR, 1150, 1000, 100);
    b.g("e", CMR, 1200, 1000, 100);
    assert_eq!(b.assemble(false).as_deref(), Ok("\\text{refine}"));
}

#[test]
fn 太字の英字の右に数式のフォントの添字が続けば数式の字形にする() {
    let mut b = B::new();
    for (k, c) in "and".chars().enumerate() {
        b.g(&c.to_string(), CMR, 1000 + k as i32 * 50, 1000, 100);
    }
    b.g("K", CMBX, 1200, 1000, 100);
    b.g("k", CMMI, 1250, 1015, 70);
    assert_eq!(b.inline_texts(), vec!["Kk".to_string()]);
}

#[test]
fn 太字の英字とアクセントの右に添字が続けば数式の字形にする() {
    // `\hat{\mathbf{O}}_k`：ˆ は O の真上にあり、x の範囲が O に重なる。
    let mut b = B::new();
    for (k, c) in "and".chars().enumerate() {
        b.g(&c.to_string(), CMR, 1000 + k as i32 * 50, 1000, 100);
    }
    b.g("O", CMBX, 1200, 1000, 100);
    b.g("\u{02C6}", CMR, 1215, 920, 100);
    b.g("k", CMMI, 1250, 1015, 70);
    assert_eq!(b.inline_texts(), vec!["O\u{02C6}k".to_string()]);
}

#[test]
fn 本文の上付きが先に並んでも基準の字の右の数式のフォントの添字を見る() {
    // `\mathbf{Z}_k^{\text{mem}}`：上付きの m（本文のフォント）と下付きの k（数式の斜体）が同じ x から始まる。
    let mut b = B::new();
    for (k, c) in "and".chars().enumerate() {
        b.g(&c.to_string(), CMR, 1000 + k as i32 * 50, 1000, 100);
    }
    b.g("Z", CMBX, 1200, 1000, 100);
    b.g("m", CMR, 1250, 965, 70);
    b.g("k", CMMI, 1251, 1015, 70);
    b.g("e", CMR, 1285, 965, 70);
    b.g("m", CMR, 1320, 965, 70);
    assert_eq!(b.inline_texts(), vec!["Zmkem".to_string()]);
}

#[test]
fn 太字の英字の右の添字が本文のフォントだけなら数式の字形にしない() {
    // 本文のフォントで組んだ化学式（CO₂）の O は数式にしない（下付きの 2 は、これまでどおり上付きと下付きの規則で数式になる）。
    let mut b = B::new();
    for (k, c) in "and".chars().enumerate() {
        b.g(&c.to_string(), CMR, 1000 + k as i32 * 50, 1000, 100);
    }
    b.g("O", CMBX, 1200, 1000, 100);
    b.g("2", CMR, 1250, 1015, 70);
    assert_eq!(b.inline_texts(), vec!["2".to_string()]);
}

#[test]
fn 語の途中の太字の英字は添字が続いても数式の字形にしない() {
    let mut b = B::new();
    for (k, c) in "an".chars().enumerate() {
        b.g(&c.to_string(), CMBX, 1000 + k as i32 * 50, 1000, 100);
    }
    b.g("d", CMBX, 1100, 1000, 100);
    b.g("k", CMMI, 1150, 1015, 70);
    assert_eq!(b.inline_texts(), vec!["k".to_string()]);
}

#[test]
fn 右に空きのない段の幅いっぱいの式の下の右端の番号は式の番号にする() {
    // TeX は、段の幅いっぱいの式の番号を次の行の右端に置く（ReMemSplat の式 (11)）。
    let mut b = B::new();
    for (k, c) in "Thetextbeforetheequationisherenow".chars().enumerate() {
        b.g(&c.to_string(), CMR, 1340 + k as i32 * 100, 900, 100);
    }
    let eq_start = b.input.glyphs.len();
    for k in 0..33 {
        let (t, f) = if k % 2 == 0 { ("a", CMMI) } else { ("+", CMR) };
        b.g(t, f, 1400 + k * 100, 1100, 100);
    }
    let number_start = b.input.glyphs.len();
    for (k, c) in "(3)".chars().enumerate() {
        b.g(&c.to_string(), CMR, 4600 + k as i32 * 50, 1200, 100);
    }
    let end = b.input.glyphs.len();
    let lines = vec![
        crate::lines::make_line(&b.input, 0, (0..eq_start).collect()).expect("行"),
        crate::lines::make_line(&b.input, 0, (eq_start..number_start).collect()).expect("行"),
        crate::lines::make_line(&b.input, 0, (number_start..end).collect()).expect("行"),
    ];
    assert_eq!(display_numbers(&b, &lines), vec![Some("3".to_string())]);
}

#[test]
fn 右に空きのある式の下の右端の番号は式の番号にしない() {
    // 中央の短い式の右には番号を置く空きがあるので、下の行の番号は別の式の番号とみなす。
    let mut b = B::new();
    for (k, c) in "Thetextbeforetheequationisherenow".chars().enumerate() {
        b.g(&c.to_string(), CMR, 1340 + k as i32 * 100, 900, 100);
    }
    let eq_start = b.input.glyphs.len();
    for k in 0..9 {
        let (t, f) = if k % 2 == 0 { ("a", CMMI) } else { ("+", CMR) };
        b.g(t, f, 2600 + k * 100, 1100, 100);
    }
    let number_start = b.input.glyphs.len();
    for (k, c) in "(3)".chars().enumerate() {
        b.g(&c.to_string(), CMR, 4600 + k as i32 * 50, 1200, 100);
    }
    let end = b.input.glyphs.len();
    let lines = vec![
        crate::lines::make_line(&b.input, 0, (0..eq_start).collect()).expect("行"),
        crate::lines::make_line(&b.input, 0, (eq_start..number_start).collect()).expect("行"),
        crate::lines::make_line(&b.input, 0, (number_start..end).collect()).expect("行"),
    ];
    let numbers = display_numbers(&b, &lines);
    assert!(!numbers.is_empty(), "式が別行数式にならない");
    assert!(!numbers.contains(&Some("3".to_string())), "{numbers:?}");
}

#[test]
fn 段の左端から本文の語で始まる行は数式の字形が多くても別行数式にまとめない() {
    // 別行数式のすぐ下の、段の左端から始まる `where c d e …` の段落の行（ReMemSplat の式 (16) の下の行）。
    let (mut b, mut lines) = two_line_display("(3)", 4600, 1185, None);
    let start = b.input.glyphs.len();
    for (k, c) in "where".chars().enumerate() {
        b.g(&c.to_string(), CMR, 1340 + k as i32 * 50, 1340, 100);
    }
    for (k, c) in "cdefghi".chars().enumerate() {
        b.g(&c.to_string(), CMMI, 1700 + k as i32 * 220, 1340, 100);
    }
    let end = b.input.glyphs.len();
    lines.push(crate::lines::make_line(&b.input, 0, (start..end).collect()).expect("行"));
    let last = lines.len() - 1;
    let displays = find_display_in_column(&b.input, &lines, d(1340), d(4750), d(100));
    assert!(
        displays.iter().all(|dm| !dm.lines.contains(&last)),
        "{:?}",
        displays
            .iter()
            .map(|dm| dm.lines.clone())
            .collect::<Vec<_>>()
    );
}

#[test]
fn 字下げした本文の語で始まる数式の行は別行数式にまとめる() {
    // Attention の 3.2.2 節の `\text{where } \mathrm{head}_i = …` の行は、段の左端から字下げして別行数式の中にある。
    let (mut b, mut lines) = two_line_display("(3)", 4600, 1185, None);
    let start = b.input.glyphs.len();
    for (k, c) in "where".chars().enumerate() {
        b.g(&c.to_string(), CMR, 2600 + k as i32 * 50, 1340, 100);
    }
    for (k, c) in "cdefghi".chars().enumerate() {
        b.g(&c.to_string(), CMMI, 2900 + k as i32 * 80, 1340, 100);
    }
    let end = b.input.glyphs.len();
    lines.push(crate::lines::make_line(&b.input, 0, (start..end).collect()).expect("行"));
    let last = lines.len() - 1;
    let displays = find_display_in_column(&b.input, &lines, d(1340), d(4750), d(100));
    assert!(
        displays
            .iter()
            .any(|dm| dm.lines.contains(&last) && dm.lines.contains(&1)),
        "{:?}",
        displays
            .iter()
            .map(|dm| dm.lines.clone())
            .collect::<Vec<_>>()
    );
}

// --- Nemotron-Cascade（arXiv 2512.13607v2）で見つかった崩れ（2026-12-26） ---

/// [`unify::unify`] を通してから組み立てる。
fn assemble_unified(b: B) -> Result<String, MathError> {
    let input = unify::unify(&b.input).into_owned();
    B { input }.assemble(true)
}

#[test]
fn 数学用の英字の対応表の字形はふつうの英字と同じ_tex_にする() {
    let mut b = B::new();
    b.g("\u{2112}", CMSY, 1000, 1000, 100);
    b.g("(", CMR, 1060, 1000, 100);
    b.g("\u{1D703}", CMMI, 1110, 1000, 100);
    b.g(")", CMR, 1160, 1000, 100);
    b.g("=", CMR, 1240, 1000, 100);
    b.g("\u{1D43A}", CMMI, 1330, 1000, 100);
    b.g("\u{210E}", CMMI, 1380, 1000, 100);
    b.g("\u{1D465}", CMMI, 1430, 1000, 100);
    assert_eq!(
        assemble_unified(b).as_deref(),
        Ok("\\mathcal{L}(\\theta) = Ghx")
    );
}

#[test]
fn 番号が_0_から始まる異体字セレクターの文書では_1_番を_2_番目の大きさの括弧にする() {
    let pair = |vs: &str, extra: Option<&str>| {
        let mut b = B::new();
        b.g(&format!("({vs}"), CMEX, 1000, 960, 100);
        b.g(extra.unwrap_or("a"), CMMI, 1050, 1000, 100);
        b.g(&format!("){vs}"), CMEX, 1100, 960, 100);
        assemble_unified(b)
    };
    // 数学用の英字があれば 0 始まり、なければ 1 始まりとみなす。
    assert_eq!(
        pair("\u{FE01}", Some("\u{1D44E}")).as_deref(),
        Ok("\\Bigl(a\\Bigr)")
    );
    assert_eq!(pair("\u{FE00}", None).as_deref(), Ok("\\bigl(a\\bigr)"));
    assert_eq!(pair("\u{FE01}", None).as_deref(), Ok("\\bigl(a\\bigr)"));
}

#[test]
fn 数学用の英字のない文書の入力は変えない() {
    let mut b = B::new();
    b.g("a", CMMI, 1000, 1000, 100);
    b.g("(\u{FE01}", CMEX, 1050, 960, 100);
    // 本文のフォントの数学用の英字は、対応表の種類の印にしない。
    b.g("\u{1D44E}", CMR, 1100, 1000, 100);
    assert!(matches!(
        unify::unify(&b.input),
        std::borrow::Cow::Borrowed(_)
    ));
}

#[test]
fn 下付きの中の上付きが基準の高さに戻っても下付きの中に入れる() {
    // `E_{(x,y^+)}`：E と y の上付きの `+` のベースラインの差は 0.1 pt（16 ページの RM の損失の式で実測）。
    let mut b = B::new();
    b.g("E", MSBM, 1000, 1000, 100);
    b.g("x", CMMI, 1055, 1019, 70);
    b.g(",", CMMI, 1090, 1019, 70);
    b.g("y", CMMI, 1125, 1019, 70);
    b.g("+", CMR, 1162, 999, 50);
    b.g("z", CMMI, 1190, 1019, 70);
    assert_eq!(b.assemble(true).as_deref(), Ok("\\mathbb{E}_{x,y^{+}z}"));
}

/// 部品を積んだ波括弧の右に、`(値, 条件)` の行を置いた `r = …`。戻り値は行ごとの字形の範囲。
fn stacked_cases(b: &mut B, bottom: bool) -> Vec<std::ops::Range<usize>> {
    let mut rows = Vec::new();
    let mut from = 0;
    let mut cut = |b: &B| {
        rows.push(from..b.input.glyphs.len());
        from = b.input.glyphs.len();
    };
    b.g("\u{23A7}", CMEX, 3000, 940, 100);
    cut(b);
    for (k, value) in ["1", "0", "2"].iter().enumerate() {
        let y = 1000 + 160 * k as i32;
        b.g(value, CMR, 3100, y, 100);
        for (j, c) in "otherwise".chars().enumerate() {
            b.g(&c.to_string(), CMR, 3300 + 50 * j as i32, y, 100);
        }
        cut(b);
        if k == 0 {
            b.g("\u{23AA}", CMEX, 3000, 1080, 100);
            cut(b);
        } else if k == 1 {
            b.g("r", CMMI, 2800, 1165, 100);
            b.g("=", CMR, 2880, 1165, 100);
            b.g("\u{23A8}", CMEX, 3000, 1165, 100);
            cut(b);
        }
    }
    if bottom {
        b.g("\u{23A9}", CMEX, 3000, 1330, 100);
        cut(b);
    }
    rows
}

#[test]
fn 部品を積んだ波括弧の右の_3_行を_1_つの_cases_にする() {
    let mut b = B::new();
    let rows = stacked_cases(&mut b, true);
    let lines = rows_of(&b, &rows);
    let found = find_display_in_column(&b.input, &lines, d(1340), d(5200), d(100));
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].lines.len(), lines.len());
    assert_eq!(
        assemble(&b.input, &found[0].span, true, d(100))
            .map(|t| String::from_utf8(t).unwrap_or_default()),
        Ok("r = \\begin{cases} 1 & \\text{otherwise} \\\\ 0 & \\text{otherwise} \\\\ 2 & \\text{otherwise} \\end{cases}".to_string())
    );
}

#[test]
fn 下の端のない波括弧の部品の列は数式を失敗にする() {
    let mut b = B::new();
    stacked_cases(&mut b, false);
    assert!(b.assemble(true).is_err());
}

// --- Nemotron-Cascade（arXiv 2512.13607v2）の段の幅いっぱいの別行数式（issue #100、2026-12-26） ---

#[test]
fn 隣り合う大きな演算子の下の添字を隙間が狭くてもそれぞれの演算子に付ける() {
    // GRPO の式 (1) の `\sum_{i=1}^{G}\sum_{t=1}`：下の添字 `i=1` と `t=1` の間は 0.3 em しか空かない。
    let mut b = B::new();
    b.g("P", CMEX, 1000, 925, 100);
    b.g("i", CMMI, 975, 1130, 70);
    b.g("=", CMR, 1010, 1130, 70);
    b.g("1", CMR, 1045, 1130, 70);
    b.g("P", CMEX, 1110, 925, 100);
    b.g("t", CMMI, 1110, 1130, 70);
    b.g("=", CMR, 1145, 1130, 70);
    b.g("1", CMR, 1180, 1130, 70);
    b.g("a", CMMI, 1250, 1000, 100);
    assert_eq!(
        b.assemble(true).as_deref(),
        Ok("\\sum_{i = 1}\\sum_{t = 1}a")
    );
}

#[test]
fn cases_の右に同じ高さで続く式を_cases_の外に置く() {
    // 4.4.2 節の報酬の式：2 行の cases の右に、`f =` と同じベースラインの `, g = h` が続く。
    let mut b = B::new();
    b.g("f", CMMI, 800, 1075, 100);
    b.g("=", CMR, 880, 1075, 100);
    b.g("(", CMEX, 1000, 960, 100);
    b.g("a", CMMI, 1080, 1000, 100);
    b.g("b", CMMI, 1300, 1000, 100);
    b.g("c", CMMI, 1080, 1150, 100);
    b.g("d", CMMI, 1300, 1150, 100);
    b.g("g", CMMI, 1450, 1075, 100);
    b.g("=", CMR, 1530, 1075, 100);
    b.g("h", CMMI, 1610, 1075, 100);
    assert_eq!(
        b.assemble(true).as_deref(),
        Ok("f = \\begin{cases} a & b \\\\ c & d \\end{cases}g = h")
    );
}

#[test]
fn 行が_3_本の_cases_の真ん中の行は_cases_の外に出さない() {
    // 真ん中の行のベースラインは `f =` と同じになる。
    let mut b = B::new();
    b.g("f", CMMI, 800, 1075, 100);
    b.g("=", CMR, 880, 1075, 100);
    b.g("(", CMEX, 1000, 900, 100);
    for (k, (l, r)) in [("a", "b"), ("c", "d"), ("u", "v")].iter().enumerate() {
        let y = 925 + 150 * k as i32;
        b.g(l, CMMI, 1080, y, 100);
        b.g(r, CMMI, 1300, y, 100);
    }
    assert_eq!(
        b.assemble(true).as_deref(),
        Ok("f = \\begin{cases} a & b \\\\ c & d \\\\ u & v \\end{cases}")
    );
}

/// 本文の行（ベースライン `above`）、段の幅いっぱいの 2 行の数式（1150 と 1270）、本文の行（`below`）を並べる。
/// `number` なら、数式の 1 行目の右端に、0.7 em だけ空けて式の番号 `(3)` を置く。
fn wide_rows(above: i32, below: i32, number: bool) -> (B, Vec<Line>) {
    let mut b = B::new();
    let mut rows = Vec::new();
    let text = "Thetextaroundtheequationisherenow1";
    let s = b.input.glyphs.len();
    put(&mut b, text, CMR, 1340, above, 100);
    rows.push(s..b.input.glyphs.len());
    for y in [1150, 1270] {
        let s = b.input.glyphs.len();
        for k in 0..32 {
            let (t, f) = if k % 2 == 0 { ("a", CMMI) } else { ("+", CMR) };
            b.g(t, f, 1380 + k * 100, y, 100);
        }
        if number && y == 1150 {
            for (k, c) in "(3)".chars().enumerate() {
                b.g(&c.to_string(), CMR, 4600 + k as i32 * 50, y, 100);
            }
        }
        rows.push(s..b.input.glyphs.len());
    }
    let s = b.input.glyphs.len();
    put(&mut b, text, CMR, 1340, below, 100);
    rows.push(s..b.input.glyphs.len());
    let lines = rows_of(&b, &rows);
    (b, lines)
}

#[test]
fn 上下に広い空きのある段の幅いっぱいの数式の行は番号も余白もなくても別行数式にする() {
    let displays = |above, below| {
        let (b, lines) = wide_rows(above, below, false);
        find_display_in_column(&b.input, &lines, d(1340), d(4750), d(100))
            .iter()
            .map(|dm| dm.lines.clone())
            .collect::<Vec<_>>()
    };
    // 式の上端は 108.0 pt、下端は 129.0 pt で、上下の行との空きが 0.75 em（7.5 pt）以上。
    assert_eq!(displays(900, 1450), vec![vec![1, 2]]);
    // 上か下の空きが本文の行の間ほどなら、数式の多い本文の行とみなす。
    assert!(displays(1010, 1450).is_empty());
    assert!(displays(900, 1410).is_empty());
}

#[test]
fn 段の幅いっぱいの別行数式の右端の番号は前の空きが狭くても式の番号にする() {
    let (b, lines) = wide_rows(900, 1450, true);
    assert_eq!(display_numbers(&b, &lines), vec![Some("3".to_string())]);
}

#[test]
fn 真ん中の行が分数で始まる_3_行の_cases_の条件を_cases_の外に出さない() {
    // f = 1 (x > 0)、1/2 (x = 0)、0 (x < 0)。分数は先に箱になる（PR #101 のレビュー）。
    let mut b = B::new();
    b.g("f", CMMI, 800, 1075, 100);
    b.g("=", CMR, 880, 1075, 100);
    b.g("(", CMEX, 1000, 900, 100);
    b.g("1", CMR, 1080, 905, 100);
    b.g("1", CMR, 1085, 1030, 70);
    b.rule(1080, 1048, 45);
    b.g("2", CMR, 1085, 1110, 70);
    b.g("0", CMR, 1080, 1245, 100);
    for (y, rel) in [(905, ">"), (1075, "="), (1245, "<")] {
        b.g("x", CMMI, 1300, y, 100);
        b.g(rel, CMMI, 1380, y, 100);
        b.g("0", CMR, 1460, y, 100);
    }
    assert_eq!(
        b.assemble(true).as_deref(),
        Ok("f = \\begin{cases} 1 & x > 0 \\\\ \\frac{1}{2} & x = 0 \\\\ 0 & x < 0 \\end{cases}")
    );
}

#[test]
fn 添字の中の小さい総和で演算子の添字を切らない() {
    // `\max_{p:\sum p=1} f`：添字の中の ∑ は、別の演算子とみなさない（PR #101 のレビュー）。
    let mut b = B::new();
    for (k, c) in ["m", "a", "x"].iter().enumerate() {
        b.g(c, CMR, 1000 + 50 * k as i32, 1000, 100);
    }
    // ∑ と q は `\max` の真下から右に外れ、添字の続きとしてだけ拾われる。
    b.g("p", CMMI, 1080, 1080, 70);
    b.g(":", CMR, 1120, 1080, 70);
    b.g("∑", SYMBOL, 1170, 1080, 70);
    b.g("q", CMMI, 1210, 1080, 70);
    b.g("f", CMMI, 1300, 1000, 100);
    assert_eq!(b.assemble(true).as_deref(), Ok("\\max_{p:\\sum q}f"));
}

#[test]
fn 段の先頭の段幅いっぱいの数式の行も下に広い空きがあれば別行数式にする() {
    for (below, expected) in [(1450, vec![vec![0, 1]]), (1410, vec![])] {
        let (b, lines) = wide_rows(900, below, false);
        let found = find_display_in_column(&b.input, &lines[1..], d(1340), d(4750), d(100));
        let got: Vec<_> = found.iter().map(|dm| dm.lines.clone()).collect();
        assert_eq!(got, expected, "{below}");
    }
    // 上にも下にも行がなければ、空きを確かめられないので別行数式にしない。
    let (b, lines) = wide_rows(900, 1450, false);
    assert!(find_display_in_column(&b.input, &lines[1..3], d(1340), d(4750), d(100)).is_empty());
}

/// 3 行の cases（行の間は 17 pt）。1 行目は 1、3 行目は 0 で、真ん中の行は `mid` が置く。`cond` なら条件の列を付ける。
fn three_row_cases(cond: bool, mid: impl Fn(&mut B)) -> Result<String, MathError> {
    let mut b = B::new();
    b.g("f", CMMI, 800, 1075, 100);
    b.g("=", CMR, 880, 1075, 100);
    b.g("(", CMEX, 1000, 900, 100);
    b.g("1", CMR, 1080, 905, 100);
    mid(&mut b);
    b.g("0", CMR, 1080, 1245, 100);
    if cond {
        for (y, rel) in [(905, ">"), (1075, "="), (1245, "<")] {
            b.g("x", CMMI, 1400, y, 100);
            b.g(rel, CMMI, 1480, y, 100);
            b.g("0", CMR, 1560, y, 100);
        }
    }
    b.assemble(true)
}

#[test]
fn 真ん中の行が総和で始まる_3_行の_cases_の中身を_cases_の外に出さない() {
    // cmex10 の ∑ の字形は、ベースラインが行のベースラインより 7.5 pt 上にある（PR #101 のレビュー）。
    let sum = |b: &mut B| {
        b.g("P", CMEX, 1080, 1000, 100);
        b.g("a", CMMI, 1190, 1075, 100);
    };
    assert_eq!(
        three_row_cases(true, sum).as_deref(),
        Ok("f = \\begin{cases} 1 & x > 0 \\\\ \\sum a & x = 0 \\\\ 0 & x < 0 \\end{cases}")
    );
    // 条件の列がなくても同じ。
    assert_eq!(
        three_row_cases(false, sum).as_deref(),
        Ok("f = \\begin{cases} 1 \\\\ \\sum a \\\\ 0 \\end{cases}")
    );
}

#[test]
fn 真ん中の行の先頭が字下げされた_3_行の_cases_の条件を_cases_の外に出さない() {
    // 幅の広い下の添字のある演算子のように、真ん中の行の先頭の字が、ほかの行の 1 字目より右から始まる。
    assert_eq!(
        three_row_cases(true, |b| {
            b.g("a", CMMI, 1140, 1075, 100);
        })
        .as_deref(),
        Ok("f = \\begin{cases} 1 & x > 0 \\\\ a & x = 0 \\\\ 0 & x < 0 \\end{cases}")
    );
}

#[test]
fn 行が_2_本の_cases_の_2_行目の途中の大きな総和から右を_cases_の外に出さない() {
    // 2 行目のベースラインは `f =` より 8 pt 下で、∑ の字形は `f =` のベースラインの高さにもかかる（PR #101 のレビュー）。
    let mut b = B::new();
    b.g("f", CMMI, 800, 1075, 100);
    b.g("=", CMR, 880, 1075, 100);
    b.g("(", CMEX, 1000, 960, 100);
    b.g("0", CMR, 1080, 945, 100);
    b.g("1", CMR, 1080, 1155, 100);
    b.g("+", CMR, 1150, 1155, 100);
    b.g("X", CMEX, 1230, 1060, 100);
    b.g("a", CMMI, 1330, 1155, 100);
    assert_eq!(
        b.assemble(true).as_deref(),
        Ok("f = \\begin{cases} 0 \\\\ 1 + \\sum a \\end{cases}")
    );
}
