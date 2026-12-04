// 図、表、参考文献の単体テストで共有する、行と要素を置いたページの組み立て（docs/dev/testing.md「書き方」）。
// 座標は pt で受け取り、1/64 pt に直す。字形の幅はフォントサイズの 0.5 倍、高さは 0.7 倍、深さは 0.2 倍にする。

use crate::lines;
use crate::types::{
    ColumnLines, Coord, FONT_BOLD, Font, Glyph, ImageRef, Input, Line, PT, PageInfo, PathBox,
    ReadingOrder, Rect, Rule, Span,
};

/// pt の矩形を 1/64 pt の矩形にする。
pub fn rect_pt(x: i32, y: i32, w: i32, h: i32) -> Rect {
    Rect {
        x: x * PT,
        y: y * PT,
        w: w * PT,
        h: h * PT,
    }
}

/// ページを順に組み立てる。字形は前のページから順に足す（ページの字形の範囲が列を順に分けるため）。
pub struct PageBuilder {
    pub input: Input,
    rules: Vec<Vec<Rule>>,
    paths: Vec<Vec<PathBox>>,
    images: Vec<Vec<ImageRef>>,
    glyph_pages: Vec<usize>,
    columns: Vec<ColumnLines>,
}

/// 通常のフォントの番号。
pub const REGULAR: usize = 0;
/// 太字のフォントの番号。
pub const BOLD: usize = 1;

impl PageBuilder {
    /// A4 の `pages` ページ。
    pub fn new(pages: usize) -> PageBuilder {
        let input = Input {
            pages: (0..pages)
                .map(|index| PageInfo {
                    index,
                    width: 595 * PT,
                    height: 842 * PT,
                    ..PageInfo::default()
                })
                .collect(),
            fonts: vec![
                Font::default(),
                Font {
                    flags: FONT_BOLD,
                    ..Font::default()
                },
            ],
            ..Input::default()
        };
        PageBuilder {
            input,
            rules: vec![Vec::new(); pages],
            paths: vec![Vec::new(); pages],
            images: vec![Vec::new(); pages],
            glyph_pages: Vec::new(),
            columns: Vec::new(),
        }
    }

    /// 1 文字ずつ字形を置いた行を作って返す。空白は字形にせず、フォントサイズの 1/3 だけ進める。
    /// `runs` は（文字列、フォント）の列で、続けて置く。
    pub fn line_runs(
        &mut self,
        page: usize,
        x: i32,
        baseline: i32,
        size: i32,
        runs: &[(&str, usize)],
    ) -> Line {
        assert!(
            self.glyph_pages.last().is_none_or(|&p| p <= page),
            "字形は前のページから順に足す"
        );
        let size = size * PT;
        let mut cx: Coord = x * PT;
        let mut glyphs = Vec::new();
        for (text, font) in runs {
            for ch in text.chars() {
                if ch == ' ' {
                    cx += size / 3;
                    continue;
                }
                let start = self.input.text.len();
                let mut buf = [0u8; 4];
                self.input
                    .text
                    .extend_from_slice(ch.encode_utf8(&mut buf).as_bytes());
                glyphs.push(self.input.glyphs.len());
                self.input.glyphs.push(Glyph {
                    text: Span {
                        start,
                        len: ch.len_utf8(),
                    },
                    x: cx,
                    y: baseline * PT,
                    w: size / 2,
                    h: size * 7 / 10,
                    depth: size / 5,
                    font_id: *font,
                    size,
                });
                self.glyph_pages.push(page);
                cx += size / 2;
            }
        }
        lines::make_line(&self.input, page, glyphs).expect("空でない行")
    }

    /// 通常のフォントの行。
    pub fn line(&mut self, page: usize, x: i32, baseline: i32, size: i32, text: &str) -> Line {
        self.line_runs(page, x, baseline, size, &[(text, REGULAR)])
    }

    /// 段を読み順に足す。
    pub fn column(&mut self, page: usize, lines: Vec<Line>) {
        let x_min = lines.iter().map(|l| l.bbox.x).min().unwrap_or(0);
        let x_max = lines.iter().map(|l| l.bbox.right()).max().unwrap_or(0);
        self.columns.push(ColumnLines {
            page,
            full_width: false,
            x_min,
            x_max,
            lines,
        });
    }

    /// 段の左右の端を pt で与えて、段を読み順に足す（行の端より広い段）。
    pub fn column_span(&mut self, page: usize, lines: Vec<Line>, x_min: i32, x_max: i32) {
        self.columns.push(ColumnLines {
            page,
            full_width: false,
            x_min: x_min * PT,
            x_max: x_max * PT,
            lines,
        });
    }

    /// 全幅の帯の段を読み順に足す（段の左右の端は行の端）。
    pub fn column_full(&mut self, page: usize, lines: Vec<Line>) {
        let x_min = lines.iter().map(|l| l.bbox.x).min().unwrap_or(0);
        let x_max = lines.iter().map(|l| l.bbox.right()).max().unwrap_or(0);
        self.columns.push(ColumnLines {
            page,
            full_width: true,
            x_min,
            x_max,
            lines,
        });
    }

    pub fn rule(&mut self, page: usize, rect: Rect) {
        self.rules[page].push(Rule { rect });
    }

    pub fn path(&mut self, page: usize, rect: Rect) {
        self.paths[page].push(PathBox { rect });
    }

    pub fn image(&mut self, page: usize, rect: Rect, pixel_width: i32, pixel_height: i32) {
        let id = self.images.iter().map(Vec::len).sum::<usize>() as i32;
        self.images[page].push(ImageRef {
            id,
            rect,
            pixel_width,
            pixel_height,
        });
    }

    /// ページの範囲を埋めた入力と読み順を返す。
    pub fn finish(mut self) -> (Input, ReadingOrder) {
        let n = self.input.pages.len();
        let mut g = 0usize;
        for p in 0..n {
            let start = g;
            while self.glyph_pages.get(g) == Some(&p) {
                g += 1;
            }
            self.input.pages[p].glyphs = Span {
                start,
                len: g - start,
            };
            let r = self.input.rules.len();
            self.input.rules.extend(self.rules[p].iter().copied());
            self.input.pages[p].rules = Span {
                start: r,
                len: self.rules[p].len(),
            };
            let q = self.input.paths.len();
            self.input.paths.extend(self.paths[p].iter().copied());
            self.input.pages[p].paths = Span {
                start: q,
                len: self.paths[p].len(),
            };
            let i = self.input.images.len();
            self.input.images.extend(self.images[p].iter().copied());
            self.input.pages[p].images = Span {
                start: i,
                len: self.images[p].len(),
            };
        }
        (
            self.input,
            ReadingOrder {
                columns: self.columns,
                ..ReadingOrder::default()
            },
        )
    }
}

/// 本文の段落の行（10 pt、x = 72 pt から 345 pt 幅に広がる 69 字）。
pub fn body_line(b: &mut PageBuilder, page: usize, baseline: i32) -> Line {
    b.line(page, 72, baseline, 10, &"x".repeat(69))
}

/// 本文の段落の行を、`first` pt から 12 pt おきに `n` 行。
/// 段の行間の中央値が本文の行送り（12 pt）になるよう、テストの段には 5 行ずつ置く。
pub fn body_lines(b: &mut PageBuilder, page: usize, first: i32, n: i32) -> Vec<Line> {
    (0..n).map(|k| body_line(b, page, first + 12 * k)).collect()
}

/// 行の列をつなぐ。
pub fn join(parts: Vec<Vec<Line>>) -> Vec<Line> {
    parts.into_iter().flatten().collect()
}
