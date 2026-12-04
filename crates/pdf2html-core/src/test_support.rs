// コアの単体テストで共有する入力の組み立て（docs/dev/testing.md「書き方」）。

use crate::types::{Font, Glyph, Input, PT, PageInfo, Span};
use proptest::prelude::*;

/// A4 の 1 ページに、10 pt の字形 `a` を 1 つ置いた入力。
pub fn one_page_input() -> Input {
    let mut input = Input {
        pages: vec![PageInfo {
            index: 0,
            width: 595 * PT,
            height: 842 * PT,
            ..PageInfo::default()
        }],
        fonts: vec![Font::default()],
        ..Input::default()
    };
    push_glyph(&mut input, "a", 0, 100 * PT);
    input.pages[0].glyphs = Span {
        start: 0,
        len: input.glyphs.len(),
    };
    input
}

/// 10 pt、幅 5 pt、高さ 7 pt、深さ 2 pt の字形を足す。ページの範囲は呼び出し側が直す。
pub fn push_glyph(input: &mut Input, text: &str, x: i32, y: i32) {
    let start = input.text.len();
    input.text.extend_from_slice(text.as_bytes());
    input.glyphs.push(Glyph {
        text: Span {
            start,
            len: text.len(),
        },
        x,
        y,
        w: 5 * PT,
        h: 7 * PT,
        depth: 2 * PT,
        font_id: 0,
        size: 10 * PT,
    });
}

/// 検査を通る形の、無作為な入力（ページの外の字形を含む）。
pub fn arbitrary_input() -> impl Strategy<Value = Input> {
    prop::collection::vec(
        prop::collection::vec(
            (
                -50i32..700,
                -50i32..900,
                1i32..20,
                "[a-z<>&\"' \u{202E}]{1,3}",
            ),
            0..30,
        ),
        1..4,
    )
    .prop_map(|pages| {
        let mut input = Input {
            fonts: vec![Font::default()],
            ..Input::default()
        };
        for (pi, glyphs) in pages.into_iter().enumerate() {
            let start = input.glyphs.len();
            for (x, y, size, text) in glyphs {
                push_glyph(&mut input, &text, x * PT, y * PT);
                if let Some(g) = input.glyphs.last_mut() {
                    g.size = size * PT;
                }
            }
            input.pages.push(PageInfo {
                index: pi,
                width: 595 * PT,
                height: 842 * PT,
                glyphs: Span {
                    start,
                    len: input.glyphs.len() - start,
                },
                ..PageInfo::default()
            });
        }
        input
    })
}
