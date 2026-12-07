//! 数式のテストで、元の TeX と組み立てた TeX を比べるための正規化と、一致率と適合率の計算（設計書 14 章「数式」）。
//!
//! 正規化では、空白を除き（`\text{…}` の中の空白は 1 つにそろえて残す）、添字の波括弧をそろえ（`x^{2}` と `x^2`）、
//! 同じ意味の書き方を 1 つにそろえる（`\le` と `\leq`、`\dfrac` と `\frac`、`x'` と `x^{\prime}`、`x_i^2` と `x^2_i`）。
//! 区切りの大きさの指定（`\left`、`\right`、`\Bigl` など）は除く。
//! 区切りの対を Inner の原子にする `\mathinner{…}` も、コマンドと波括弧を除く（空白だけが変わり、`\left` と `\right` の対と同じ形に描くため）。
//! 空の波括弧（`{}`）は除く。テストだけで使う。

/// 正規化の途中の字句。
#[derive(Clone, Debug, PartialEq)]
enum Tok {
    Cmd(String),
    Char(char),
    Open,
    Close,
    Prime,
}

#[derive(Clone, Debug, PartialEq)]
enum Base {
    Cmd(String),
    Char(char),
    Group(Vec<Atom>),
    Text(String),
    Empty,
}

#[derive(Clone, Debug, PartialEq)]
struct Atom {
    base: Base,
    sub: Vec<Atom>,
    sup: Vec<Atom>,
}

fn synonym(name: &str) -> &str {
    match name {
        "le" => "leq",
        "ge" => "geq",
        "ne" => "neq",
        "dfrac" | "tfrac" => "frac",
        "rightarrow" => "to",
        "lbrace" => "{",
        "rbrace" => "}",
        other => other,
    }
}

fn is_delimiter_size(name: &str) -> bool {
    matches!(
        name,
        "left"
            | "right"
            | "big"
            | "Big"
            | "bigg"
            | "Bigg"
            | "bigl"
            | "bigr"
            | "Bigl"
            | "Bigr"
            | "biggl"
            | "biggr"
            | "Biggl"
            | "Biggr"
    )
}

fn tokenize(s: &str) -> Vec<Tok> {
    let chars: Vec<char> = s.chars().collect();
    let mut out = Vec::new();
    // 開いた波括弧ごとに、`\mathinner` の引数として除くか。
    let mut braces: Vec<bool> = Vec::new();
    let mut drop_next_brace = false;
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        if c == '\\' {
            let mut j = i + 1;
            while j < chars.len() && chars[j].is_ascii_alphabetic() {
                j += 1;
            }
            if j > i + 1 {
                let name: String = chars[i + 1..j].iter().collect();
                if name == "text" {
                    // \text{…} の中身は空白を 1 つにそろえて 1 つの字句にする。
                    let mut k = j;
                    while k < chars.len() && chars[k].is_whitespace() {
                        k += 1;
                    }
                    if k < chars.len() && chars[k] == '{' {
                        let mut depth = 0;
                        let mut m = k;
                        let mut content = String::new();
                        while m < chars.len() {
                            if chars[m] == '{' {
                                depth += 1;
                                if depth > 1 {
                                    content.push('{');
                                }
                            } else if chars[m] == '}' {
                                depth -= 1;
                                if depth == 0 {
                                    break;
                                }
                                content.push('}');
                            } else {
                                content.push(chars[m]);
                            }
                            m += 1;
                        }
                        let collapsed = content.split_whitespace().collect::<Vec<_>>().join(" ");
                        out.push(Tok::Cmd(format!("text:{collapsed}")));
                        i = m + 1;
                        continue;
                    }
                }
                // 区切りの大きさの指定（`\left`、`\Bigl` など）は、PDF の区切りの大きさが同じなら描いた結果が同じなので比べない。
                // 組み立ては大きさの分かる CMEX の区切りを `\Bigl(` のように書き、元の TeX は `\left(` と書くことがあるため。
                if name == "mathinner" {
                    drop_next_brace = true;
                } else if !is_delimiter_size(&name) {
                    out.push(Tok::Cmd(synonym(&name).to_string()));
                }
                i = j;
            } else if i + 1 < chars.len() {
                out.push(Tok::Cmd(chars[i + 1].to_string()));
                i += 2;
            } else {
                i += 1;
            }
        } else if c == '{' {
            braces.push(drop_next_brace);
            if !drop_next_brace {
                out.push(Tok::Open);
            }
            drop_next_brace = false;
            i += 1;
        } else if c == '}' {
            if !braces.pop().unwrap_or(false) {
                out.push(Tok::Close);
            }
            i += 1;
        } else if c == '\'' {
            out.push(Tok::Prime);
            i += 1;
        } else if c.is_whitespace() {
            i += 1;
        } else {
            out.push(Tok::Char(c));
            i += 1;
        }
    }
    out
}

fn parse_seq(toks: &[Tok], pos: &mut usize) -> Vec<Atom> {
    let mut atoms: Vec<Atom> = Vec::new();
    while *pos < toks.len() {
        let t = toks[*pos].clone();
        *pos += 1;
        match t {
            Tok::Close => break,
            Tok::Open => {
                let inner = parse_seq(toks, pos);
                if !inner.is_empty() {
                    atoms.push(Atom {
                        base: Base::Group(inner),
                        sub: Vec::new(),
                        sup: Vec::new(),
                    });
                }
            }
            Tok::Char('^') | Tok::Char('_') => {
                let arg = parse_arg(toks, pos);
                if atoms.is_empty() {
                    atoms.push(Atom {
                        base: Base::Empty,
                        sub: Vec::new(),
                        sup: Vec::new(),
                    });
                }
                if let Some(last) = atoms.last_mut() {
                    if t == Tok::Char('^') {
                        last.sup.extend(arg);
                    } else {
                        last.sub.extend(arg);
                    }
                }
            }
            Tok::Prime => {
                if atoms.is_empty() {
                    atoms.push(Atom {
                        base: Base::Empty,
                        sub: Vec::new(),
                        sup: Vec::new(),
                    });
                }
                if let Some(last) = atoms.last_mut() {
                    last.sup.push(Atom {
                        base: Base::Cmd("prime".into()),
                        sub: Vec::new(),
                        sup: Vec::new(),
                    });
                }
            }
            Tok::Cmd(name) => {
                let base = match name.strip_prefix("text:") {
                    Some(t) => Base::Text(t.to_string()),
                    None => Base::Cmd(name),
                };
                atoms.push(Atom {
                    base,
                    sub: Vec::new(),
                    sup: Vec::new(),
                });
            }
            Tok::Char(c) => atoms.push(Atom {
                base: Base::Char(c),
                sub: Vec::new(),
                sup: Vec::new(),
            }),
        }
    }
    atoms
}

/// 添字の引数（1 つの字句か、波括弧のグループ）を読む。
fn parse_arg(toks: &[Tok], pos: &mut usize) -> Vec<Atom> {
    match toks.get(*pos).cloned() {
        Some(Tok::Open) => {
            *pos += 1;
            parse_seq(toks, pos)
        }
        Some(Tok::Cmd(name)) => {
            *pos += 1;
            vec![Atom {
                base: Base::Cmd(name),
                sub: Vec::new(),
                sup: Vec::new(),
            }]
        }
        Some(Tok::Char(c)) => {
            *pos += 1;
            vec![Atom {
                base: Base::Char(c),
                sub: Vec::new(),
                sup: Vec::new(),
            }]
        }
        _ => Vec::new(),
    }
}

fn write_seq(atoms: &[Atom], out: &mut String) {
    for a in atoms {
        match &a.base {
            Base::Cmd(n) => {
                out.push('\\');
                out.push_str(n);
                out.push(' ');
            }
            Base::Char(c) => out.push(*c),
            Base::Group(inner) => {
                out.push('{');
                write_seq(inner, out);
                out.push('}');
            }
            Base::Text(t) => {
                out.push_str("\\text{");
                out.push_str(t);
                out.push('}');
            }
            Base::Empty => {}
        }
        if !a.sub.is_empty() {
            out.push_str("_{");
            write_seq(&a.sub, out);
            out.push('}');
        }
        if !a.sup.is_empty() {
            out.push_str("^{");
            write_seq(&a.sup, out);
            out.push('}');
        }
    }
}

/// TeX を正規化する。
pub fn normalize(tex: &str) -> String {
    let toks = tokenize(tex);
    let mut pos = 0;
    let mut atoms = Vec::new();
    while pos < toks.len() {
        atoms.extend(parse_seq(&toks, &mut pos));
    }
    let mut out = String::new();
    write_seq(&atoms, &mut out);
    out
}

/// 期待する一覧と出力の一覧の、最長共通部分列の長さ（正規化した文字列で比べる）。
pub fn matched(expected: &[String], output: &[String]) -> usize {
    let n = expected.len();
    let m = output.len();
    let mut dp = vec![vec![0usize; m + 1]; n + 1];
    for i in 1..=n {
        for j in 1..=m {
            dp[i][j] = if expected[i - 1] == output[j - 1] {
                dp[i - 1][j - 1] + 1
            } else {
                dp[i - 1][j].max(dp[i][j - 1])
            };
        }
    }
    dp[n][m]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn 添字の波括弧と順序と同じ意味の書き方をそろえる() {
        assert_eq!(normalize("x^{2}"), normalize("x^2"));
        assert_eq!(normalize("x_i^2"), normalize("x^2_i"));
        assert_eq!(normalize("a \\le b"), normalize("a\\leq b"));
        assert_eq!(normalize("\\dfrac{a}{b}"), normalize("\\frac{a}{b}"));
        assert_eq!(normalize("x'"), normalize("x^{\\prime}"));
        assert_eq!(normalize("x'^2"), normalize("x^{\\prime 2}"));
        assert_eq!(normalize("\\\\ {}[0, 1]"), normalize("\\\\ [0,1]"));
    }

    #[test]
    fn mathinner_とその波括弧は区切りの大きさの指定と同じく除く() {
        assert_eq!(
            normalize("a\\mathinner{\\Bigl(b\\Bigr)}c"),
            normalize("a\\left(b\\right)c")
        );
        assert_eq!(
            normalize("\\mathinner{\\Bigl(\\frac{a}{b}\\Bigr)} + x"),
            normalize("\\left(\\frac{a}{b}\\right) + x")
        );
    }

    #[test]
    fn text_の中の空白は_1_つにそろえて残す() {
        assert_eq!(normalize("\\text{a   b}"), "\\text{a b}");
        assert_ne!(normalize("\\text{ab}"), normalize("\\text{a b}"));
    }

    #[test]
    fn 違う数式は違う文字列にする() {
        assert_ne!(normalize("x^{2}"), normalize("x_{2}"));
        assert_ne!(normalize("\\frac{a}{b}"), normalize("\\frac{b}{a}"));
    }

    #[test]
    fn 最長共通部分列で漏れと余分を飛ばして対応づける() {
        let e: Vec<String> = ["a", "b", "c"].iter().map(|s| s.to_string()).collect();
        let o: Vec<String> = ["a", "x", "c", "y"].iter().map(|s| s.to_string()).collect();
        assert_eq!(matched(&e, &o), 2);
    }
}
