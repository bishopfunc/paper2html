// 文字の流れ（行、段、読み順、段落、見出し）の単体テストで共有する入力の組み立て（docs/dev/testing.md「書き方」）。

use crate::types::{
    DraftBlock, FONT_BOLD, FONT_ITALIC, Font, Glyph, ImageRef, Input, PT, PageInfo, PathBox,
    ReadingOrder, Rect, Rule, Span,
};
use crate::{layout, lines, order, paragraph};
use proptest::prelude::*;

/// Font の番号：普通の字形。
pub const REGULAR: usize = 0;
/// Font の番号：太字。
pub const BOLD: usize = 1;
/// Font の番号：斜体。
pub const ITALIC: usize = 2;

/// ページごとに字形を積んで [`Input`] を組み立てる。
pub struct Doc {
    input: Input,
    open: Option<PageInfo>,
}

impl Doc {
    /// 普通、太字、斜体の 3 つの Font を持つ、ページのない文書。
    pub fn new() -> Doc {
        Doc {
            input: Input {
                fonts: vec![
                    Font::default(),
                    Font {
                        flags: FONT_BOLD,
                        ..Font::default()
                    },
                    Font {
                        flags: FONT_ITALIC,
                        ..Font::default()
                    },
                ],
                ..Input::default()
            },
            open: None,
        }
    }

    /// ページを始める（前のページを閉じる）。幅と高さは pt。
    pub fn page(&mut self, width: i32, height: i32) -> &mut Doc {
        self.close();
        self.open = Some(PageInfo {
            index: self.input.pages.len(),
            width: width * PT,
            height: height * PT,
            glyphs: Span {
                start: self.input.glyphs.len(),
                len: 0,
            },
            rules: Span {
                start: self.input.rules.len(),
                len: 0,
            },
            paths: Span {
                start: self.input.paths.len(),
                len: 0,
            },
            images: Span {
                start: self.input.images.len(),
                len: 0,
            },
            ..PageInfo::default()
        });
        self
    }

    /// 10 pt の普通の字形で `s` を置く。`x` は左端、`y` はベースライン（pt）。
    pub fn text(&mut self, s: &str, x: i32, y: i32) -> &mut Doc {
        self.styled(s, x * PT, y * PT, 10 * PT, REGULAR)
    }

    /// フォントサイズ `size`（1/64 pt）、Font `font` の字形で `s` を置く。`x`、`y` は 1/64 pt。
    /// 1 文字の幅はフォントサイズの半分、高さは 0.7 倍、深さは 0.2 倍にする。空白は字形にせず、幅だけ進める。
    pub fn styled(&mut self, s: &str, x: i32, y: i32, size: i32, font: usize) -> &mut Doc {
        let w = size / 2;
        for (i, ch) in s.chars().enumerate() {
            if ch == ' ' {
                continue;
            }
            let start = self.input.text.len();
            let mut buf = [0u8; 4];
            self.input
                .text
                .extend_from_slice(ch.encode_utf8(&mut buf).as_bytes());
            self.input.glyphs.push(Glyph {
                text: Span {
                    start,
                    len: ch.len_utf8(),
                },
                x: x + i as i32 * w,
                y,
                w,
                h: size * 7 / 10,
                depth: size / 5,
                font_id: font,
                size,
            });
        }
        self
    }

    /// 横長の Rule（pt）。
    pub fn rule(&mut self, x: i32, y: i32, w: i32) -> &mut Doc {
        self.input.rules.push(Rule {
            rect: Rect {
                x: x * PT,
                y: y * PT,
                w: w * PT,
                h: PT / 2,
            },
        });
        self
    }

    /// PathBox（pt）。
    pub fn path(&mut self, x: i32, y: i32, w: i32, h: i32) -> &mut Doc {
        self.input.paths.push(PathBox {
            rect: Rect {
                x: x * PT,
                y: y * PT,
                w: w * PT,
                h: h * PT,
            },
        });
        self
    }

    /// ImageRef（pt）。画素数は外接矩形の幅と高さの pt の値にする。
    pub fn image(&mut self, x: i32, y: i32, w: i32, h: i32) -> &mut Doc {
        let id = i32::try_from(self.input.images.len()).unwrap_or(i32::MAX);
        self.input.images.push(ImageRef {
            id,
            rect: Rect {
                x: x * PT,
                y: y * PT,
                w: w * PT,
                h: h * PT,
            },
            pixel_width: w,
            pixel_height: h,
        });
        self
    }

    fn close(&mut self) {
        if let Some(mut p) = self.open.take() {
            p.glyphs.len = self.input.glyphs.len() - p.glyphs.start;
            p.rules.len = self.input.rules.len() - p.rules.start;
            p.paths.len = self.input.paths.len() - p.paths.start;
            p.images.len = self.input.images.len() - p.images.start;
            self.input.pages.push(p);
        }
    }

    /// 組み立てた入力。
    pub fn build(&mut self) -> Input {
        self.close();
        core::mem::take(&mut self.input)
    }
}

/// 図と表のない入力で、行から読み順までを流す。
pub fn reading_order(input: &Input) -> ReadingOrder {
    let body = lines::body_font_size(input);
    let mut pages = Vec::new();
    for p in 0..input.pages.len() {
        let (ls, outside) = lines::build_page_lines(input, p);
        pages.push(layout::layout_page(input, p, ls, outside, body));
    }
    order::reading_order(input, pages)
}

/// 図と表のない入力で、段落の候補までを流す。
pub fn blocks(input: &Input) -> Vec<DraftBlock> {
    let body = lines::body_font_size(input);
    let order = reading_order(input);
    paragraph::group_blocks(input, &order, &[], &[], body)
}

/// 読み順の段ごとの、行の文字列の列。
pub fn column_texts(input: &Input, order: &ReadingOrder) -> Vec<Vec<String>> {
    order
        .columns
        .iter()
        .map(|c| {
            c.lines
                .iter()
                .map(|l| String::from_utf8(lines::line_text(input, l)).unwrap_or_default())
                .collect()
        })
        .collect()
}

/// 段落の候補ごとの文字列（図と表は `[figure 番号]` などにする）。
pub fn block_texts(input: &Input, blocks: &[DraftBlock]) -> Vec<String> {
    blocks
        .iter()
        .map(|b| match b {
            DraftBlock::Lines(g) => {
                String::from_utf8(paragraph::group_text(input, g)).unwrap_or_default()
            }
            DraftBlock::DisplayMath(_) => "[math]".to_string(),
            DraftBlock::Figure(k) => format!("[figure {k}]"),
            DraftBlock::Table(k) => format!("[table {k}]"),
            DraftBlock::Footnote(f) => format!(
                "[note {}] {}",
                String::from_utf8_lossy(&f.label),
                String::from_utf8(paragraph::group_text(input, &f.group)).unwrap_or_default()
            ),
        })
        .collect()
}

/// 検査を通る形の、Rule、PathBox、画像を含む無作為な入力。
pub fn arbitrary_input_with_rects() -> impl Strategy<Value = Input> {
    let rect = (0i32..595, 0i32..842, 0i32..300, 0i32..40).prop_map(|(x, y, w, h)| Rect {
        x: x * PT,
        y: y * PT,
        w: w * PT,
        h: h * PT,
    });
    (
        crate::test_support::arbitrary_input(),
        prop::collection::vec(rect.clone(), 0..6),
        prop::collection::vec(rect, 0..4),
    )
        .prop_map(|(mut input, rules, rects)| {
            // Rule と PathBox と画像はすべて最初のページに置く。
            let n_rules = rules.len();
            input.rules = rules.into_iter().map(|rect| Rule { rect }).collect();
            input.paths = rects.iter().map(|&rect| PathBox { rect }).collect();
            input.images = rects
                .iter()
                .enumerate()
                .map(|(i, &rect)| ImageRef {
                    id: i as i32,
                    rect,
                    pixel_width: 10,
                    pixel_height: 10,
                })
                .collect();
            let n_rects = input.paths.len();
            let first = |n: usize| Span { start: 0, len: n };
            let rest = |n: usize| Span { start: n, len: 0 };
            for (p, page) in input.pages.iter_mut().enumerate() {
                page.rules = if p == 0 {
                    first(n_rules)
                } else {
                    rest(n_rules)
                };
                page.paths = if p == 0 {
                    first(n_rects)
                } else {
                    rest(n_rects)
                };
                page.images = if p == 0 {
                    first(n_rects)
                } else {
                    rest(n_rects)
                };
            }
            input
        })
}
