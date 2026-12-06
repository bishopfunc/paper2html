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
    const ACM_FRONT: &str = include_str!("../../../fixtures/extracted/acm-front.json");
    const ACM_HYPHEN: &str = include_str!("../../../fixtures/extracted/acm-hyphen.json");
    const ACM_COLUMNS: &str = include_str!("../../../fixtures/extracted/acm-columns.json");

    #[test]
    fn 一段組みの段落をソースの順に読む() {
        let out = run("onecol", ONECOL);
        assert_eq!(paragraph_starts(&out), expected_starts(9));
    }

    #[test]
    fn 図も表もない一段組みでは_キャプションと表のフォントサイズを出さない() {
        let out = run("onecol", ONECOL);
        assert_eq!(out.font_sizes.caption, None);
        assert_eq!(out.font_sizes.table, None);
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
    fn 段落の前のほうに数式がある行でも行末で分けた語のハイフンを除く() {
        // paper.tex の `let $k$ be the window length` は、2 段組みで `win-` と `dow` の行に分かれる。
        let out = run("paper", PAPER);
        let text = all_text(&out);
        assert!(text.contains("be the window length"), "{text}");
        assert!(!text.contains("win- dow"), "{text}");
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

    // acm-front.tex は acmart の journal 形式（acmtog）で、概要に見出しがなく、概要と最初の見出しの間に
    // CCS Concepts、キーワード、助成の脚注、著作権の欄、ACM Reference Format がはさまる。期待値はソースから書いた。

    /// HTML のうち、概要の節（`<section class="abstract">`）の中身。
    fn abstract_section(out: &ConvertOutput) -> String {
        let html = String::from_utf8(out.html.clone()).unwrap_or_default();
        let open = "<section class=\"abstract\">";
        let start = html.find(open).unwrap_or_else(|| panic!("概要の節がない"));
        let rest = &html[start..];
        let end = rest.find("</section>").unwrap_or(rest.len());
        rest[..end].to_string()
    }

    #[test]
    fn acmart_の見出しのない概要で著者は題名の直後の行だけにする() {
        let out = run("acm-front", ACM_FRONT);
        assert_eq!(
            String::from_utf8_lossy(&out.title),
            "Front Matter Without an Abstract Heading"
        );
        let authors = String::from_utf8_lossy(&out.authors).into_owned();
        assert!(authors.starts_with("ALICE EXAMPLE"), "{authors}");
        for s in [
            "Abstract sentence one",
            "CCS Concepts",
            "Permission to make",
        ] {
            assert!(!authors.contains(s), "{s} が著者に入った：{authors}");
        }
    }

    #[test]
    fn acmart_の見出しのない概要は_ccs_concepts_の手前までにする() {
        let out = run("acm-front", ACM_FRONT);
        let html = String::from_utf8(out.html.clone()).unwrap_or_default();
        assert!(
            html.starts_with("<section class=\"abstract\"><p data-testid=\"viewer-paragraph\">Abstract sentence one begins the abstract."),
            "{}",
            &html[..html.len().min(300)]
        );
        let section = abstract_section(&out);
        assert!(!section.contains("CCS Concepts"), "{section}");
        assert!(!section.contains("ACM Reference Format"), "{section}");
    }

    #[test]
    fn acmart_の_ccs_concepts_と著作権の欄は見出しのない節の段落に残す() {
        let out = run("acm-front", ACM_FRONT);
        let html = String::from_utf8(out.html.clone()).unwrap_or_default();
        let paragraphs: Vec<String> = elements(&html)
            .into_iter()
            .filter(|(n, _)| n == "p")
            .map(|(_, t)| t)
            .collect();
        for s in ["CCS Concepts", "Permission to make"] {
            let n = paragraphs.iter().filter(|p| p.contains(s)).count();
            assert_eq!(n, 1, "{s} を含む段落の数");
        }
        assert_eq!(
            headings(&out),
            vec![
                h("h2", "1 Introduction"),
                h("h3", "1.1 Motivation"),
                h("h2", "2 Method"),
            ]
        );
        assert_eq!(paragraph_starts(&out), expected_starts(3));
    }

    // acm-hyphen.tex は acmart の journal 形式（acmtog）で、題名と所属と本文の段落の行末に、
    // 行末で分けた語（\newline と \linebreak で分ける位置を決めたもの）を置く。期待値はソースから書いた。

    #[test]
    fn acmart_の題名と著者の行末で分けた語のハイフンを除く() {
        let out = run("acm-hyphen", ACM_HYPHEN);
        let title = String::from_utf8_lossy(&out.title).into_owned();
        assert_eq!(
            title,
            "Joining Words That Were Split at the End of a Line in a Long Hyphenated Title"
        );
        let authors = String::from_utf8_lossy(&out.authors).into_owned();
        assert!(authors.contains("Department of Typography"), "{authors}");
        assert!(!authors.contains("Depart-"), "{authors}");
    }

    #[test]
    fn acmart_の段落で同じ行の前のほうに数式があっても行末で分けた語のハイフンを除く() {
        let out = run("acm-hyphen", ACM_HYPHEN);
        let text = all_text(&out);
        for s in [
            "be the number of samples in each window of the signal.",
            "and then splits the word separately at the end of the line.",
        ] {
            assert!(text.contains(s), "{s} がない：{text}");
        }
        assert!(!text.contains("win- dow"), "{text}");
        assert!(!text.contains("sepa- rately"), "{text}");
    }

    #[test]
    fn acmart_の段落で行末のハイフンが数式の字形ならつなぎ直さない() {
        // `$x$-` は、ハイフンを含めて 1 つのインライン数式になる。数式の後ろには空白を入れて次の行の語を続ける。
        let out = run("acm-hyphen", ACM_HYPHEN);
        let html = String::from_utf8(out.html.clone()).unwrap_or_default();
        assert!(
            html.contains("data-testid=\"viewer-math\"></span> axis and must stay as it is."),
            "{html}"
        );
    }

    // acm-columns.tex は acmart の journal 形式（acmtog）の 2 段組みで、段の中の図の外接矩形が段間や隣の段にはみ出す。
    // ランニングヘッダーとフッターは上端と下端から 6% より内側にあり、1 ページ目の右の余白に論文番号の 42 を刷る。
    // 期待値はソースから書いた。

    /// HTML の `<figcaption>` の中身（タグを除いたもの）の列。
    fn figcaptions(out: &ConvertOutput) -> Vec<String> {
        let html = String::from_utf8(out.html.clone()).unwrap_or_default();
        html.split("<figcaption>")
            .skip(1)
            .map(|rest| strip_tags(rest.split("</figcaption>").next().unwrap_or("")))
            .collect()
    }

    #[test]
    fn acmart_の段の中の図のパスが段間や隣の段にはみ出しても段落をソースの順に読む() {
        let out = run("acm-columns", ACM_COLUMNS);
        assert_eq!(paragraph_starts(&out), expected_starts(35));
    }

    #[test]
    fn acmart_の見出しはソースの節と小節に一致し隣の段の図の高さにある見出しも落とさない() {
        let out = run("acm-columns", ACM_COLUMNS);
        assert_eq!(
            headings(&out),
            vec![
                h("h2", "1 Introduction"),
                h("h2", "2 Clipped Drawings"),
                h("h3", "2.1 Spilling Frames"),
                h("h3", "2.2 More Text"),
                h("h2", "3 Side by Side"),
                h("h2", "4 Conclusion"),
            ]
        );
    }

    #[test]
    fn acmart_のランニングヘッダーとフッターと余白の論文番号を本文と見出しと目次に入れない() {
        let out = run("acm-columns", ACM_COLUMNS);
        let text = all_text(&out);
        for s in [
            "42:2 •",
            "42:4 •",
            "Spill Over • 42:3",
            "Spill Over • 42:5",
            "Publication date",
        ] {
            assert!(!text.contains(s), "{s} が本文に残った");
        }
        assert!(
            headings(&out).iter().all(|(_, t)| t != "42"),
            "{:?}",
            headings(&out)
        );
        assert!(
            out.toc
                .iter()
                .all(|t| t.number != b"42" && t.id != b"sec-42"),
            "論文番号が目次に入った"
        );
    }

    #[test]
    fn acmart_の段の中の図と左右に並んだ図と_2_段にわたる図のキャプションはそれぞれの図になる() {
        let out = run("acm-columns", ACM_COLUMNS);
        assert_eq!(
            figcaptions(&out),
            vec![
                "Fig. 1. A clipped curve whose path runs far into both columns.",
                "Fig. 2. A wide drawing that spans both columns of the page.",
                "Fig. 3. An ellipse that is one em wider than the column.",
                "Fig. 4. The left drawing of a pair beside each other.",
                "Fig. 5. The right drawing of a pair beside each other.",
            ]
        );
    }

    // memo.tex は、題名と著者の後ろに節の見出しのない両端揃えの段落だけが 2 ページ続く文書で、
    // 1 ページ目の最も下の行に、下端から 6〜12% の範囲で 1 回だけ現れる数字だけの表の行（`2019 128 7`）を置く。
    const MEMO: &str = include_str!("../../../fixtures/extracted/memo.json");

    #[test]
    fn 見出しのない文書では本文の段落を概要に入れない() {
        let out = run("memo", MEMO);
        let html = String::from_utf8(out.html.clone()).unwrap_or_default();
        assert!(
            !html.contains("<section class=\"abstract\">"),
            "{}",
            &html[..html.len().min(300)]
        );
        assert_eq!(paragraph_starts(&out), expected_starts(4));
    }

    #[test]
    fn 下端から_6_から_12_パーセントの範囲で_1_回だけ現れる数字だけの最も下の行は除かない() {
        let out = run("memo", MEMO);
        let html = String::from_utf8(out.html.clone()).unwrap_or_default();
        // 段落ごとに語に分けて探す。タグを除いただけの文字列では、隣の段落の語とつながるため。
        let found = elements(&html).iter().any(|(_, t)| {
            let words: Vec<&str> = t.split_whitespace().collect();
            words.windows(3).any(|w| w == ["2019", "128", "7"])
        });
        assert!(found, "{}", all_text(&out));
    }

    // acm-figures.tex は acmart の journal 形式（acmtog）の 2 段組みで、図はどれもクリップした曲線だけで文字を含まない。
    // 曲線の制御点はクリップの矩形の上下の遠くにあり、PathBox はランニングヘッダー、キャプション、左右の段の本文、上の見出しまで広がる。
    // 期待値はソースから書いた。
    const ACM_FIGURES: &str = include_str!("../../../fixtures/extracted/acm-figures.json");

    /// 図ごとに、範囲の中に中心がある字形の文字列（図の番号の順）。
    fn glyphs_in_figures(input: &Input, out: &ConvertOutput) -> Vec<String> {
        out.figures
            .iter()
            .map(|f| {
                let page = &input.pages[f.page as usize];
                input.glyphs[page.glyphs.range()]
                    .iter()
                    .filter(|g| {
                        let r = g.rect();
                        f.rect.contains_point(r.x + r.w / 2, r.y + r.h / 2)
                    })
                    .map(|g| String::from_utf8_lossy(&input.text[g.text.range()]).into_owned())
                    .collect()
            })
            .collect()
    }

    #[test]
    fn acmart_の図の外接矩形が図の外の文字まで広がっても段落と見出しを図に取り込まない() {
        let out = run("acm-figures", ACM_FIGURES);
        assert_eq!(paragraph_starts(&out), expected_starts(41));
        let html = String::from_utf8(out.html.clone()).unwrap_or_default();
        let els = elements(&html);
        // 図のすぐ上の小節の見出しは、次のブロックが図なので見出しの候補にならない（設計書 7 章「見出しの候補」）。
        // ここでは、見出しの行が図に取り込まれず、1 つのブロックとして残ることだけを確かめる。
        assert!(
            els.iter().any(|(_, t)| t == "2.1 A Figure Right Below"),
            "{els:?}"
        );
        let h2: Vec<(String, String)> = headings(&out)
            .into_iter()
            .filter(|(n, _)| n == "h2")
            .collect();
        assert_eq!(
            h2,
            vec![
                h("h2", "1 Introduction"),
                h("h2", "2 Curves Under Headings"),
                h("h2", "3 Conclusion"),
            ]
        );
    }

    #[test]
    fn acmart_の図の範囲にはランニングヘッダーとキャプションと本文と見出しの字形を入れない() {
        let input = decode(ACM_FIGURES);
        let out = run("acm-figures", ACM_FIGURES);
        assert_eq!(
            figcaptions(&out),
            vec![
                "Fig. 1. A curve whose control points reach the text above and below.",
                "Fig. 2. A wide curve whose control points reach the header and both columns.",
                "Fig. 3. A curve whose control points reach above the heading.",
            ]
        );
        assert_eq!(glyphs_in_figures(&input, &out), vec![String::new(); 3]);
    }

    #[test]
    fn acmart_の段より少し広い図はキャプションの段の行の端で切り落とさない() {
        // acm-columns.tex の図 3 は、段の幅より 1 em 広い楕円で、右の段間にはみ出す。
        let input = decode(ACM_COLUMNS);
        let out = run("acm-columns", ACM_COLUMNS);
        let fig = out
            .figures
            .iter()
            .find(|f| f.alt.starts_with(b"Fig. 3."))
            .expect("図 3");
        let page = &input.pages[fig.page as usize];
        let paths: Vec<Rect> = input.paths[page.paths.range()]
            .iter()
            .map(|p| p.rect)
            .filter(|r| fig.rect.contains_point(r.x + r.w / 2, r.y + r.h / 2))
            .collect();
        assert!(!paths.is_empty());
        for r in paths {
            assert!(
                fig.rect.x <= r.x && fig.rect.right() >= r.right(),
                "楕円 {r:?} が図の範囲 {:?} で欠けた",
                fig.rect
            );
        }
    }

    // acm-float-refs.tex は acmart の journal 形式（acmtog）の 2 段組みで、結論の節の終わりに置いた 2 段にわたる図と段の中の図が、
    // 参考文献が始まった後のページの上に刷られる。参考文献は架空の項目が 44 個ある。期待値はソースから書いた。
    const ACM_FLOAT_REFS: &str = include_str!("../../../fixtures/extracted/acm-float-refs.json");

    #[test]
    fn acmart_の参考文献が始まった後のページの上の図は参考文献の見出しより前に出す() {
        let out = run("acm-float-refs", ACM_FLOAT_REFS);
        let html = String::from_utf8(out.html.clone()).unwrap_or_default();
        let references = html
            .find(">References</h2>")
            .unwrap_or_else(|| panic!("参考文献の見出しがない：{html}"));
        for id in ["fig-1", "fig-2"] {
            let at = html
                .find(&format!("<figure id=\"{id}\""))
                .unwrap_or_else(|| panic!("{id} がない：{html}"));
            assert!(at < references, "{id} が参考文献の見出しの後ろにある");
        }
        assert_eq!(html.matches("data-testid=\"viewer-reference\"").count(), 44);
        assert!(!html.contains("<figure id=\"fig-3\""), "{html}");
    }

    // 以下の 4 つは、E2E の文字の並びの検査（e2e/layout-checks.ts の「断片の段落」）が落ちた fixtures。
    // 期待値はどれもソースから書いた（設計書 7 章「段組みと読み順の復元」の 2、3、6、8、9、「題名、著者、概要」、「別行数式とインライン数式」）。
    const TABLES: &str = include_str!("../../../fixtures/extracted/tables.json");
    const MATH_CM: &str = include_str!("../../../fixtures/extracted/math-cm.json");
    const MATH_PTM: &str = include_str!("../../../fixtures/extracted/math-ptm.json");
    const LARGE: &str = include_str!("../../../fixtures/extracted/large.json");

    #[test]
    fn 標準の_article_の表の論文では_キャプションと表のフォントサイズは本文と同じ_10_pt() {
        // tables.tex は article の既定の 10pt で、\caption と tabular の字は \normalsize のまま（設計書 5 章「変換の出力」の fontSizes）。
        // cmr10 の大きさは 9.9626 pt なので、1/64 pt で 10 pt の前後 0.1 pt に入ることを確かめる。
        let out = run("tables", TABLES);
        let fs = out.font_sizes;
        assert!(
            (fs.body - 10 * 64).abs() <= 7,
            "本文のフォントサイズ: {}",
            fs.body
        );
        assert_eq!(fs.caption, Some(fs.body));
        assert_eq!(fs.table, Some(fs.body));
    }

    /// 段落の文字列の列。
    fn paragraphs(out: &ConvertOutput) -> Vec<String> {
        let html = String::from_utf8(out.html.clone()).unwrap_or_default();
        elements(&html)
            .into_iter()
            .filter(|(n, _)| n == "p")
            .map(|(_, t)| t)
            .collect()
    }

    /// 数字と空白だけの段落（ページ番号や添字が段落になったもの）。
    fn digit_paragraphs(out: &ConvertOutput) -> Vec<String> {
        paragraphs(out)
            .into_iter()
            .filter(|t| {
                !t.trim().is_empty() && t.chars().all(|c| c.is_ascii_digit() || c.is_whitespace())
            })
            .collect()
    }

    /// 数式の TeX（読み順）と、別行数式か。組み立てに失敗した数式は `!` にする。
    fn math_tex(out: &ConvertOutput) -> Vec<(bool, String)> {
        out.math
            .iter()
            .map(|m| {
                let tex = m
                    .tex
                    .as_ref()
                    .map_or("!".to_string(), |t| String::from_utf8_lossy(t).to_string());
                (m.display, tex)
            })
            .collect()
    }

    #[test]
    fn 概要のない_1_段組みの論文は著者を見つけ_1_段組みのページ番号を本文に入れない() {
        let out = run("tables", TABLES);
        assert_eq!(out.authors, b"Alice Example".to_vec());
        assert_eq!(digit_paragraphs(&out), Vec::<String>::new());
        // 1 段組みのページを 2 段組みと誤らないので、表の行が本文の段落にならず、5 つの表がどれも HTML の表になる。
        let html = String::from_utf8(out.html.clone()).unwrap_or_default();
        assert_eq!(
            html.matches("data-testid=\"viewer-table\"").count(),
            5,
            "{html}"
        );
    }

    #[test]
    fn 一段組みのページの別行数式を段の左右の端で見つけ添字と式の番号を段落にしない() {
        let out = run("math-cm", MATH_CM);
        assert_eq!(
            out.authors,
            "Alice Example∗ Bob Example".as_bytes().to_vec()
        );
        assert_eq!(digit_paragraphs(&out), Vec::<String>::new());
        let math = math_tex(&out);
        // math-cm.tex の別行数式は 13 個（\[ \] が 11 個、equation、align*）。
        assert_eq!(math.iter().filter(|(d, _)| *d).count(), 13, "{math:?}");
        // 本文の字形と縦の範囲が半分も重ならない添字も、インライン数式に入る。
        assert!(
            math.contains(&(false, "e^{-x^{2}}".to_string())),
            "{math:?}"
        );
        assert!(
            math.contains(&(false, "\\int_{0}^{1}g".to_string())),
            "{math:?}"
        );
        assert!(
            math.contains(&(true, "y = \\frac{a + b}{c + d}".to_string())),
            "{math:?}"
        );
    }

    #[test]
    fn 一ページだけの文書でもページの中央の_1_つの数字はページ番号として除く() {
        let out = run("math-ptm", MATH_PTM);
        assert_eq!(out.authors, b"Alice Example* Bob Example".to_vec());
        // 別行数式の ∫ の右の `f` は、まだ数式から漏れて段落に残る（mathptmx の別行数式の判定、設計書 15 章 U3）。
        // ここではページ番号の `1` だけを確かめる。
        let paras = paragraphs(&out);
        assert!(!paras.iter().any(|p| p.trim() == "1"), "{paras:?}");
    }

    #[test]
    fn 行と行の間の高さにある式の番号と本文の行の間の上付きの添字を段落にしない() {
        let out = run("large", LARGE);
        let html = String::from_utf8(out.html.clone()).unwrap_or_default();
        let paras = paragraphs(&out);
        // aligned の別行数式の式の番号（節ごとに 3 番目の式）。
        assert!(!paras.iter().any(|p| p == "(3)"), "{paras:?}");
        assert!(html.contains("id=\"eq-3\""), "{html}");
        assert!(
            html.contains("<span class=\"equation-number\">(3)</span>"),
            "{html}"
        );
        // `e^{-x^2}` の `2`。
        assert_eq!(digit_paragraphs(&out), Vec::<String>::new());
        assert!(
            paras.iter().any(
                |p| p.contains("update simplifies, and the tail decays like")
                    && p.starts_with("The cost of one update")
            ),
            "{paras:?}"
        );
    }

    // math-limits.tex は Times と mathptm の 2 段組みで、大きな記号の真下の添字、argmin の真下の添字、`\overset`、cases、
    // 指数の中の分数の添字を別行数式に置く（設計書 7 章「別行数式とインライン数式」「TeX の組み立て」の 1、2、7、8）。
    const MATH_LIMITS: &str = include_str!("../../../fixtures/extracted/math-limits.json");
    const MATH_LIMITS_DISPLAY: &str = include_str!("../../../fixtures/tex/math-limits.display.txt");

    #[test]
    fn 大きな記号と_argmin_の真下の添字と_cases_の行を別行数式にまとめ段落に残さない() {
        let out = run("math-limits", MATH_LIMITS);
        let want: Vec<String> = MATH_LIMITS_DISPLAY
            .lines()
            .filter(|l| !l.is_empty() && !l.starts_with('%'))
            .map(str::to_string)
            .collect();
        let got: Vec<String> = math_tex(&out)
            .into_iter()
            .filter(|(d, _)| *d)
            .map(|(_, t)| t)
            .collect();
        assert_eq!(got, want);
        // 添字の断片（`a∈S` など）、argmin の下の `u`、cases の 2 行目、式の番号が段落に残らない。
        let paras = paragraphs(&out);
        for p in &paras {
            let t = p.trim();
            assert!(
                !t.contains('∈') && t != "u" && !t.contains("otherwise") && !t.starts_with('('),
                "{paras:?}"
            );
        }
        // 式の番号は 4 つとも別行数式の番号になる。
        let html = String::from_utf8(out.html.clone()).unwrap_or_default();
        for n in 1..=4 {
            assert!(html.contains(&format!("id=\"eq-{n}\"")), "{html}");
        }
    }

    // acm-notes.tex は acmart の journal 形式（acmtog）の 2 段組みで、段をまたぐ段落の前半に脚注を付け、
    // itemize の各項目を 2 行以上にする。期待値はソースから書いた（設計書 7 章「段組みと読み順の復元」の 8、9）。
    const ACM_NOTES: &str = include_str!("../../../fixtures/extracted/acm-notes.json");

    #[test]
    fn acmart_の段の下端の脚注をはさんでも段をまたぐ段落をつなぎ脚注を段落の後ろに置く() {
        let out = run("acm-notes", ACM_NOTES);
        assert_eq!(paragraph_starts(&out), expected_starts(6));
        let paras = paragraphs(&out);
        let at = paras
            .iter()
            .position(|p| p.starts_with("Paragraph 3 begins"))
            .unwrap_or_else(|| panic!("Paragraph 3 がない：{paras:?}"));
        // \filler を 11 回続けた段落で、最後の \filler まで 1 つの段落に入る。
        assert_eq!(
            paras[at].matches("the words after the opening").count(),
            11,
            "{paras:?}"
        );
        assert!(
            paras[at + 1].starts_with("1This footnote was written"),
            "{paras:?}"
        );
        // 小文字で始まる段落（つながらなかった後半）がない。
        assert!(
            !paras.iter().any(|p| p.starts_with("the words")),
            "{paras:?}"
        );
    }

    #[test]
    fn acmart_の箇条書きの項目はぶら下げの字下げの行も同じ項目の段落にまとめる() {
        let out = run("acm-notes", ACM_NOTES);
        let items: Vec<String> = paragraphs(&out)
            .into_iter()
            .filter(|p| p.starts_with("• "))
            .collect();
        assert_eq!(
            items,
            vec![
                "• Rinse the rice in cold water: stir it by hand and pour off the cloudy water until it runs almost clear.",
                "• Soak the rice for half an hour: leave it in a bowl of fresh water so that each grain softens evenly before it is cooked.",
                "• Steam the rice under a tight lid: keep the heat low and do not lift the lid until the timer on the stove has rung.",
            ]
        );
    }

    // cgf-footer.tex は Computer Graphics Forum に似た組み方の 2 段組みで、どのページの下端にも丸で囲んだ c の著作権の行を重ねて刷る。
    // 1 行目（`The Author(s)`）は中心が下端から 12% より内側にあり、最も下の行でもない。1 ページ目だけ 3 行で、2 行目と 3 行目は 1 ページ目にしか現れない。
    // 1 ページ目の題名の上に学会の名前と巻と号のランニングヘッダーを刷り、Abstract の見出しの後ろに太字の CCS Concepts の札を置く。
    // 期待値はソースから書いた。
    const CGF_FOOTER: &str = include_str!("../../../fixtures/extracted/cgf-footer.json");

    #[test]
    fn 下端に重なった著作権の行は_12_パーセントより内側の行も_1_ページ目にだけ現れる行も本文に入れない()
     {
        let out = run("cgf-footer", CGF_FOOTER);
        let text = all_text(&out);
        for s in [
            "The Author(s)",
            "Example Graphics Journal",
            "Published by Example Press",
        ] {
            assert!(!text.contains(s), "{s} が本文に残った：{text}");
        }
    }

    #[test]
    fn 下端の著作権の行をはさんでも段とページをまたぐ段落をつなぐ() {
        let out = run("cgf-footer", CGF_FOOTER);
        assert_eq!(paragraph_starts(&out), expected_starts(18));
        let paras = paragraphs(&out);
        // 小文字で始まる段落（著作権の行で割れた段落の後半）がない。
        let broken: Vec<&String> = paras
            .iter()
            .filter(|p| p.starts_with(|c: char| c.is_ascii_lowercase()))
            .collect();
        assert!(broken.is_empty(), "{broken:?}");
    }

    #[test]
    fn 一ページ目の題名の上にだけ刷られたランニングヘッダーを本文に入れない() {
        let out = run("cgf-footer", CGF_FOOTER);
        let text = all_text(&out);
        for s in ["EXAMPLECONF", "Guest Editors", "Volume 1"] {
            assert!(!text.contains(s), "{s} が本文に残った：{text}");
        }
        assert_eq!(
            String::from_utf8_lossy(&out.title),
            "Furniture at the Foot of Each Page"
        );
        assert_eq!(
            String::from_utf8_lossy(&out.authors),
            "Alice Example and Bob Example"
        );
    }

    #[test]
    fn ccs_concepts_の札のブロックは見出しにも目次にも入れず段落に残す() {
        let out = run("cgf-footer", CGF_FOOTER);
        assert_eq!(
            headings(&out),
            vec![
                h("h2", "1 Introduction"),
                h("h2", "2 Method"),
                h("h2", "3 Results"),
                h("h2", "4 Conclusion"),
            ]
        );
        assert!(
            out.toc
                .iter()
                .all(|t| !String::from_utf8_lossy(&t.text).contains("CCS")),
            "CCS Concepts が目次に入った"
        );
        let n = paragraphs(&out)
            .iter()
            .filter(|p| p.starts_with("CCS Concepts"))
            .count();
        assert_eq!(n, 1, "CCS Concepts で始まる段落の数");
    }

    // footnotes.tex は 1 段組みの論文で、1 ページ目の下端に著者名の \thanks の脚注（∗ と †）、記号のない学会名の行、
    // 序論から番号で指す本文の脚注 1 を刷り、2 ページ目に本文の脚注 2、3、4（4 は語の後ろに空白を置いて付ける）を刷る。
    // 期待値はソースから書いた（設計書 7 章「脚注」）。
    const FOOTNOTES: &str = include_str!("../../../fixtures/extracted/footnotes.json");

    /// `<div class="…">` から対応する `</div>` までの中の、脚注の（ID、文字列）の列。
    fn notes_in(html: &str, class: &str) -> Vec<Vec<(String, String)>> {
        let open = format!("<div class=\"{class}\">");
        let mut out = Vec::new();
        let mut rest = html;
        while let Some(p) = rest.find(&open) {
            rest = &rest[p + open.len()..];
            let end = rest.find("</div>").unwrap_or(rest.len());
            let inner = &rest[..end];
            let mut notes = Vec::new();
            let mut r = inner;
            while let Some(q) = r.find("<p class=\"footnote\" id=\"") {
                r = &r[q + "<p class=\"footnote\" id=\"".len()..];
                let id: String = r.chars().take_while(|&c| c != '"').collect();
                let body_start = r.find('>').map_or(0, |k| k + 1);
                let body_end = r.find("</p>").unwrap_or(r.len());
                notes.push((id, strip_tags(&r[body_start..body_end])));
                r = &r[body_end..];
            }
            out.push(notes);
            rest = &rest[end..];
        }
        out
    }

    fn n(id: &str, text: &str) -> (String, String) {
        (id.to_string(), text.to_string())
    }

    #[test]
    fn 一ページ目の題名の脚注は記号ごとに分けて本文の前に置き本文の節に入れない() {
        let out = run("footnotes", FOOTNOTES);
        let html = String::from_utf8(out.html.clone()).unwrap_or_default();
        assert!(html.starts_with("<div class=\"title-notes\">"), "{html}");
        assert_eq!(
            notes_in(&html, "title-notes"),
            vec![vec![
                n(
                    "fn-1",
                    "∗Equal contribution. The order of the names was decided by a coin."
                ),
                n("fn-2", "†Work done while visiting the Example Lab."),
                n(
                    "fn-3",
                    "Fixture Conference on Page Layout (FCPL 2026), Nowhere."
                ),
            ]]
        );
        let after = &html[html.find("</div>").unwrap_or(0)..];
        for s in ["Equal contribution", "Example Lab", "Fixture Conference"] {
            assert!(!after.contains(s), "{s} が本文に残った：{after}");
        }
    }

    #[test]
    fn 本文の脚注は記号ごとに分けて囲みに入れ右肩の番号から同じ番号の脚注へリンクする() {
        let out = run("footnotes", FOOTNOTES);
        let html = String::from_utf8(out.html.clone()).unwrap_or_default();
        assert_eq!(
            notes_in(&html, "footnotes"),
            vec![
                vec![n(
                    "fn-4",
                    "1The first body note sits on the first page and is pointed to from this sentence."
                )],
                vec![
                    n("fn-5", "2A short note."),
                    n("fn-6", "3Another short note."),
                    n(
                        "fn-7",
                        "4This note is pointed to by a mark that follows a space."
                    ),
                ],
            ]
        );
        for (text, href, label) in [
            ("on the first page", "fn-4", "1"),
            ("one here", "fn-5", "2"),
            ("one there", "fn-6", "3"),
            ("after a space ", "fn-7", "4"),
        ] {
            let link =
                format!("{text}<sup class=\"footnote-ref\"><a href=\"#{href}\">{label}</a></sup>");
            assert!(html.contains(&link), "{link} がない：{html}");
        }
        // 語の後ろに空白を置いた番号も数式にしない。
        assert!(out.math.is_empty(), "{:?}", out.math.len());
    }

    const AUTHORS_GRID: &str = include_str!("../../../fixtures/extracted/authors-grid.json");

    #[test]
    fn 横に並べた著者を段ごとのセルにし名前を太字メールを等幅にする() {
        let out = run("authors-grid", AUTHORS_GRID);
        let s = |b: &[u8]| String::from_utf8_lossy(b).into_owned();
        let rows: Vec<Vec<Vec<String>>> = out
            .author_rows
            .iter()
            .map(|r| {
                r.cells
                    .iter()
                    .map(|c| {
                        c.lines
                            .iter()
                            .map(|l| {
                                let style = format!(
                                    "{}{}{}",
                                    if l.bold { "B" } else { "" },
                                    if l.italic { "I" } else { "" },
                                    if l.mono { "M" } else { "" }
                                );
                                let text: String = l
                                    .parts
                                    .iter()
                                    .map(|p| {
                                        if p.mark {
                                            format!("^{}", s(&p.text))
                                        } else {
                                            s(&p.text)
                                        }
                                    })
                                    .collect();
                                format!("{style}|{text}")
                            })
                            .collect()
                    })
                    .collect()
            })
            .collect();
        let cell = |name: &str, mark: &str, affil: Option<&str>, email: &str| {
            let mut v = vec![format!("B|{name}^{mark}")];
            v.extend(affil.map(|a| format!("|{a}")));
            v.push(format!("M|{email}"));
            v
        };
        assert_eq!(
            rows,
            vec![
                vec![
                    cell(
                        "Alice Example",
                        "∗",
                        Some("Example Lab"),
                        "alice@example.org"
                    ),
                    cell("Bob Sample", "∗", Some("Example Lab"), "bob@example.org"),
                    cell(
                        "Carol Model",
                        "∗",
                        Some("Sample Institute"),
                        "carol@example.net"
                    ),
                    cell(
                        "Dan Pattern",
                        "∗",
                        Some("Sample Institute"),
                        "dan@example.net"
                    ),
                ],
                vec![
                    cell(
                        "Erin Template",
                        "∗",
                        Some("Sample Institute"),
                        "erin@example.net"
                    ),
                    cell(
                        "Frank Figure",
                        "∗†",
                        Some("University of Nowhere"),
                        "frank@nowhere.edu"
                    ),
                    cell(
                        "Grace Instance",
                        "∗",
                        Some("Example Lab"),
                        "grace@example.org"
                    ),
                ],
                vec![cell(
                    "Heidi Specimen",
                    "∗‡",
                    None,
                    "heidi.specimen@example.com"
                )],
            ]
        );
        // 上部のバーの著者の文字列は、これまでどおり行の順につないだものにする。
        assert!(
            s(&out.authors)
                .starts_with("Alice Example∗ Bob Sample∗ Carol Model∗ Dan Pattern∗, Example Lab")
        );
    }
}
