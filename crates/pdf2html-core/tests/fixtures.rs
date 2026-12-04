//! fixtures の PDF から抽出した受け渡しの型で、読み順、段落、見出し、題名、著者、概要を確かめる
//! （設計書 14 章「読み順と段落」「見出しと目次」）。
//! 入力の JSON は scripts/extract-fixtures.ts が fixtures/pdf/ から作る（fixtures/README.md）。

// 補助の関数でも panic を許すため、テストの中だけでコンパイルするモジュールに入れる（clippy.toml）。
#[cfg(test)]
mod tests {
    use pdf2html_core::types::{
        Font, Glyph, ImageRef, MathClass, PageInfo, PathBox, Rect, Rule, Span,
    };
    use pdf2html_core::{ConvertOutput, Input, convert};

    /// JSON の `"key":[…]` の整数の列を読む。並べ方は scripts/extract-fixtures.ts の書き方に限る。
    fn ints(json: &str, key: &str) -> Vec<i64> {
        let pat = format!("\"{key}\":[");
        let start = json.find(&pat).map(|p| p + pat.len()).unwrap_or_else(|| {
            panic!("JSON に {key} がない");
        });
        let end = json[start..].find(']').map(|p| start + p).unwrap_or(start);
        json[start..end]
            .split(',')
            .filter(|s| !s.is_empty())
            .map(|s| {
                s.trim()
                    .parse::<i64>()
                    .unwrap_or_else(|_| panic!("{key} に整数でない値"))
            })
            .collect()
    }

    fn i(v: i64) -> i32 {
        i32::try_from(v).unwrap_or_else(|_| panic!("i32 に収まらない"))
    }

    fn u(v: i64) -> usize {
        usize::try_from(v).unwrap_or_else(|_| panic!("usize に収まらない"))
    }

    /// `extracted` の並べ方（設計書 6 章「`extracted` の並べ方」）の JSON を、コアの入力に詰め替える。
    fn decode(json: &str) -> Input {
        let pages = ints(json, "pages");
        let glyphs = ints(json, "glyphs");
        let rules = ints(json, "rules");
        let paths = ints(json, "paths");
        let images = ints(json, "images");
        let fonts = ints(json, "fonts");
        let strings: Vec<u8> = ints(json, "strings")
            .into_iter()
            .map(|b| u8::try_from(b).unwrap_or_else(|_| panic!("バイトでない値")))
            .collect();
        let offsets: Vec<usize> = ints(json, "offsets").into_iter().map(u).collect();
        let n_glyphs = glyphs.len() / 7;
        let rect = |v: &[i64]| Rect {
            x: i(v[0]),
            y: i(v[1]),
            w: i(v[2]),
            h: i(v[3]),
        };
        Input {
            pages: pages
                .chunks(12)
                .map(|p| PageInfo {
                    index: u(p[0]),
                    width: i(p[1]),
                    height: i(p[2]),
                    skipped: u32::try_from(p[3]).unwrap_or(0),
                    glyphs: Span {
                        start: u(p[4]),
                        len: u(p[5]),
                    },
                    rules: Span {
                        start: u(p[6]),
                        len: u(p[7]),
                    },
                    paths: Span {
                        start: u(p[8]),
                        len: u(p[9]),
                    },
                    images: Span {
                        start: u(p[10]),
                        len: u(p[11]),
                    },
                })
                .collect(),
            glyphs: glyphs
                .chunks(7)
                .enumerate()
                .map(|(k, g)| Glyph {
                    text: Span {
                        start: offsets[k],
                        len: offsets[k + 1] - offsets[k],
                    },
                    x: i(g[0]),
                    y: i(g[1]),
                    w: i(g[2]),
                    h: i(g[3]),
                    depth: i(g[4]),
                    font_id: u(g[5]),
                    size: i(g[6]),
                })
                .collect(),
            rules: rules.chunks(4).map(|r| Rule { rect: rect(r) }).collect(),
            paths: paths.chunks(4).map(|r| PathBox { rect: rect(r) }).collect(),
            images: images
                .chunks(7)
                .map(|m| ImageRef {
                    id: i(m[0]),
                    rect: rect(&m[1..5]),
                    pixel_width: i(m[5]),
                    pixel_height: i(m[6]),
                })
                .collect(),
            fonts: fonts
                .chunks(3)
                .enumerate()
                .map(|(k, f)| Font {
                    name: strings[offsets[n_glyphs + k]..offsets[n_glyphs + k + 1]].to_vec(),
                    flags: u32::try_from(f[1]).unwrap_or(0),
                    math_class: MathClass::from_i32(i(f[2])).unwrap_or_default(),
                })
                .collect(),
            text: strings[..offsets[n_glyphs]].to_vec(),
        }
    }

    fn run(name: &str, json: &str) -> ConvertOutput {
        convert(&decode(json)).unwrap_or_else(|e| panic!("{name} を変換できない: {e:?}"))
    }

    /// HTML の要素を、タグの名前と、中の文字列（タグを除き、`&amp;` などを戻したもの）の列にする。
    /// 見るのは段落と見出しだけ。
    fn elements(html: &str) -> Vec<(String, String)> {
        let mut out = Vec::new();
        let mut rest = html;
        while let Some(p) = rest.find('<') {
            rest = &rest[p + 1..];
            let name: String = rest
                .chars()
                .take_while(|c| c.is_ascii_alphanumeric())
                .collect();
            if !matches!(name.as_str(), "p" | "h2" | "h3" | "h4") {
                continue;
            }
            let close = format!("</{name}>");
            let Some(body_start) = rest.find('>').map(|q| q + 1) else {
                break;
            };
            let Some(end) = rest.find(&close) else { break };
            out.push((name.clone(), strip_tags(&rest[body_start..end])));
            rest = &rest[end + close.len()..];
        }
        out
    }

    fn strip_tags(s: &str) -> String {
        let mut out = String::new();
        let mut in_tag = false;
        for c in s.chars() {
            match c {
                '<' => in_tag = true,
                '>' => in_tag = false,
                _ if !in_tag => out.push(c),
                _ => {}
            }
        }
        out.replace("&lt;", "<")
            .replace("&gt;", ">")
            .replace("&quot;", "\"")
            .replace("&#39;", "'")
            .replace("&amp;", "&")
    }

    /// 段落の最初の 5 語。
    fn first_words(text: &str) -> String {
        text.split_whitespace()
            .take(5)
            .collect::<Vec<_>>()
            .join(" ")
    }

    /// 「Paragraph 番号」で始まる段落の、最初の 5 語の列。
    fn paragraph_starts(out: &ConvertOutput) -> Vec<String> {
        let html = String::from_utf8(out.html.clone()).unwrap_or_default();
        elements(&html)
            .into_iter()
            .filter(|(n, t)| n == "p" && t.starts_with("Paragraph "))
            .map(|(_, t)| first_words(&t))
            .collect()
    }

    fn expected_starts(n: usize) -> Vec<String> {
        (1..=n)
            .map(|k| format!("Paragraph {k} begins here and"))
            .collect()
    }

    /// 見出しの一覧（タグ、番号と見出しの文字列）。
    fn headings(out: &ConvertOutput) -> Vec<(String, String)> {
        let html = String::from_utf8(out.html.clone()).unwrap_or_default();
        elements(&html)
            .into_iter()
            .filter(|(n, _)| n != "p")
            .collect()
    }

    fn h(tag: &str, text: &str) -> (String, String) {
        (tag.to_string(), text.to_string())
    }

    fn all_text(out: &ConvertOutput) -> String {
        let html = String::from_utf8(out.html.clone()).unwrap_or_default();
        strip_tags(&html)
    }

    const ONECOL: &str = include_str!("../../../fixtures/extracted/onecol.json");
    const TWOCOL: &str = include_str!("../../../fixtures/extracted/twocol.json");
    const PAPER: &str = include_str!("../../../fixtures/extracted/paper.json");

    #[test]
    fn 一段組みの段落をソースの順に読む() {
        let out = run("onecol", ONECOL);
        assert_eq!(paragraph_starts(&out), expected_starts(9));
    }

    #[test]
    fn 一段組みの見出しはソースの節と小節と小小節に一致する() {
        let out = run("onecol", ONECOL);
        assert_eq!(
            headings(&out),
            vec![
                h("h2", "1 Introduction"),
                h("h2", "2 Method"),
                h("h3", "2.1 Data"),
                h("h3", "2.2 Model"),
                h("h4", "2.2.1 Loss"),
                h("h2", "3 Results"),
                h("h2", "Acknowledgments"),
            ]
        );
    }

    #[test]
    fn 一段組みの題名と著者と概要を見つけ番号つきの箇条書きと脚注とページ番号を本文の見出しにしない()
     {
        let out = run("onecol", ONECOL);
        assert_eq!(out.title, b"Reading Order in a Single Column".to_vec());
        assert_eq!(out.authors, b"Alice Example Bob Example".to_vec());
        let html = String::from_utf8(out.html.clone()).unwrap_or_default();
        assert!(html.starts_with(
            "<section class=\"abstract\"><p data-testid=\"viewer-paragraph\">This fixture checks"
        ));
        let text = all_text(&out);
        assert!(text.contains("First item of a numbered list"));
        assert!(text.contains("This footnote must not become a heading."));
    }

    #[test]
    fn 一段組みの目次は深さ_1_と_2_の見出しを出す() {
        let out = run("onecol", ONECOL);
        let toc: Vec<(u8, String)> = out
            .toc
            .iter()
            .map(|t| (t.level, String::from_utf8(t.id.clone()).unwrap_or_default()))
            .collect();
        assert_eq!(
            toc,
            vec![
                (1, "sec-1".to_string()),
                (1, "sec-2".to_string()),
                (2, "sec-2-1".to_string()),
                (2, "sec-2-2".to_string()),
                (1, "sec-3".to_string()),
                (1, "sec-acknowledgments".to_string()),
            ]
        );
    }

    #[test]
    fn 二段組みの段落をソースの順に読みヘッダーとページ番号を本文に入れない() {
        let out = run("twocol", TWOCOL);
        assert_eq!(paragraph_starts(&out), expected_starts(23));
        let text = all_text(&out);
        assert!(!text.contains("Even Page Header"));
        assert!(!text.contains("Odd Page Header"));
    }

    #[test]
    fn 二段組みの見出しはソースの節と小節に一致する() {
        let out = run("twocol", TWOCOL);
        assert_eq!(
            headings(&out),
            vec![
                h("h2", "1 Introduction"),
                h("h2", "2 Related Work"),
                h("h3", "2.1 Layout Analysis"),
                h("h3", "2.2 Text Extraction"),
                h("h2", "3 Method"),
                h("h3", "3.1 Columns"),
                h("h3", "3.2 Headers"),
                h("h2", "4 Experiments"),
                h("h2", "5 Conclusion"),
            ]
        );
    }

    #[test]
    fn 二段組みの全幅の題名と著者と概要を見つける() {
        let out = run("twocol", TWOCOL);
        assert_eq!(out.title, b"Reading Order in Two Columns".to_vec());
        // 著者の行は \qquad の空きで左右の段の範囲に分かれ、題名とも概要ともフォントサイズが違うので全幅の帯に入らない。
        // 2 つのブロックになった著者は「, 」でつなぐ。
        assert_eq!(out.authors, b"Alice Example, Bob Example".to_vec());
        let html = String::from_utf8(out.html.clone()).unwrap_or_default();
        assert!(html.starts_with("<section class=\"abstract\"><p data-testid=\"viewer-paragraph\">This fixture checks the reading order of a two column paper."));
    }

    #[test]
    fn 二段組みの行末で分けた語のハイフンを除き行の途中に現れる語のハイフンを残す() {
        let out = run("twocol", TWOCOL);
        let text = all_text(&out);
        // 本文の語は `-` で行の途中に区切られないので、行末で分けた語が残れば「- 」が現れる。
        assert!(!text.contains("- "));
        assert!(text.contains("self-supervised keep their hyphen"));
    }

    #[test]
    fn 二段組みの全幅の図のキャプションは分かれずに図の前後の段落の間に出る() {
        let out = run("twocol", TWOCOL);
        let text = all_text(&out);
        let caption = "Figure 1: A wide figure whose caption spans both columns of the page.";
        // `Option` の比べ方では `None` が最も小さいので、どれも見つかったことを先に確かめてから位置を比べる。
        let (Some(before), Some(at), Some(after)) = (
            text.find("Paragraph 8 begins"),
            text.find(caption),
            text.find("Paragraph 9 begins"),
        ) else {
            panic!("キャプションか前後の段落が見つからない");
        };
        assert!(before < at && at < after);
    }

    // paper.tex は標準の article の 2 段組みで、段間が 10 pt と本文のフォントサイズに等しい。
    // 著者は `\and` で横に並ぶ。期待値は e2e/paper.spec.ts と同じく paper.tex のソースから書いた。

    #[test]
    fn 段間が本文のフォントサイズと同じ二段組みでも左右の段の段落を分けて読む() {
        let out = run("paper", PAPER);
        let html = String::from_utf8(out.html.clone()).unwrap_or_default();
        let paragraphs: Vec<String> = elements(&html)
            .into_iter()
            .filter(|(n, _)| n == "p")
            .map(|(_, t)| t)
            .collect();
        // 1 ページ目の左の段、1 ページ目の右の段、2 ページ目の順に並ぶ段落の書き出し（数式を含まないもの）。
        let starts = [
            "Cheap sensors are everywhere",
            "Earlier notes on this problem",
            "This section defines the average and the reset rule.",
            "We recorded a thermometer next to a window",
            "The reset rule lowered the error",
            "A local average with a reset rule",
        ];
        let positions: Vec<Option<usize>> = starts
            .iter()
            .map(|s| paragraphs.iter().position(|p| p.starts_with(s)))
            .collect();
        assert!(positions.iter().all(Option::is_some), "{positions:?}");
        let mut sorted = positions.clone();
        sorted.sort();
        assert_eq!(sorted, positions);
    }

    #[test]
    fn 段間が本文のフォントサイズと同じ二段組みの見出しはソースの節と小節に一致する() {
        let out = run("paper", PAPER);
        assert_eq!(
            headings(&out),
            vec![
                h("h2", "1 Introduction"),
                h("h2", "2 Method"),
                h("h3", "2.1 Model"),
                h("h3", "2.2 Reset Rule"),
                h("h2", "3 Experiments"),
                h("h2", "4 Conclusion"),
                h("h2", "References"),
            ]
        );
    }

    #[test]
    fn 横に並べた著者は左右の段に分けずに著者にする() {
        let out = run("paper", PAPER);
        assert_eq!(
            String::from_utf8_lossy(&out.title),
            "Smoothing Noisy Sensor Readings with Local Averages"
        );
        assert_eq!(
            String::from_utf8_lossy(&out.authors),
            "Alice Example Bob Example"
        );
    }
}
