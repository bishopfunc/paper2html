// 読み順とヘッダー、フッター、ページ番号の除去（設計書 7 章「段組みと読み順の復元」の 5、6、14 章「読み順と段落」）。

use super::*;
use crate::test_flow::{self, Doc, column_texts};
use crate::{layout, lines};
use proptest::prelude::*;

/// 本文の行を 1 行持つ、高さ 400 pt のページを `n` ページ作る。`header(p)` がページ `p` のヘッダーの文字列。
fn pages_with_header(n: usize, header: impl Fn(usize) -> Option<String>) -> Input {
    let mut d = Doc::new();
    for p in 0..n {
        d.page(400, 400);
        if let Some(h) = header(p) {
            // 上端から 6%（24 pt）の範囲に入るベースライン。
            d.text(&h, 40, 16);
        }
        d.text(&format!("body text on page {}", p + 1), 40, 200);
        // ページ番号（下端から 6% の範囲）。
        d.text(&format!("{}", p + 1), 200, 390);
    }
    d.build()
}

fn all_texts(input: &Input) -> Vec<String> {
    let order = test_flow::reading_order(input);
    column_texts(input, &order).into_iter().flatten().collect()
}

#[test]
fn 数字だけのページ番号の行を除く() {
    let input = pages_with_header(1, |_| None);
    assert_eq!(all_texts(&input), vec!["body text on page 1"]);
}

#[test]
fn 半分以上のページに同じ文字列で現れるヘッダーを数字を記号にそろえて除く() {
    let input = pages_with_header(3, |p| Some(format!("Journal of Tests, vol. {}", p + 7)));
    assert_eq!(
        all_texts(&input),
        vec![
            "body text on page 1",
            "body text on page 2",
            "body text on page 3"
        ]
    );
}

#[test]
fn 偶数のページと奇数のページで違うヘッダーをそれぞれ除く() {
    // 刷られたページ番号で 1 ページ目にはヘッダーがなく、偶数のページと奇数のページでヘッダーが違う（twoside）。
    let input = pages_with_header(5, |p| match p {
        0 => None,
        p if p % 2 == 1 => Some("Even Page Header".to_string()),
        _ => Some("Odd Page Header".to_string()),
    });
    assert_eq!(
        all_texts(&input),
        (1..=5)
            .map(|p| format!("body text on page {p}"))
            .collect::<Vec<_>>()
    );
}

#[test]
fn 一部のページにしか現れない上端の行は除かない() {
    let input = pages_with_header(4, |p| (p == 0).then(|| "Preprint notice".to_string()));
    assert_eq!(all_texts(&input)[0], "Preprint notice");
}

#[test]
fn 一ページだけの文書では上端の文字の行を除かない() {
    let input = pages_with_header(1, |_| Some("A Title Near the Top".to_string()));
    assert_eq!(
        all_texts(&input),
        vec!["A Title Near the Top", "body text on page 1"]
    );
}

#[test]
fn 上端から_6_パーセントを超え_12_パーセント以内にあり繰り返すランニングヘッダーを除く() {
    let mut d = Doc::new();
    for p in 0..3 {
        d.page(400, 400);
        // ベースライン 40 pt（外接矩形の中心は上端から約 9%）。acmart のヘッダーの位置にあたる。
        d.text(&format!("Journal of Tests, Article {}", p + 2), 40, 40);
        d.text(&format!("body text on page {}", p + 1), 40, 200);
        // フッター（中心は下端から約 11%）。
        d.text("Journal of Tests, Vol. 1", 40, 358);
    }
    let input = d.build();
    assert_eq!(
        all_texts(&input),
        vec![
            "body text on page 1",
            "body text on page 2",
            "body text on page 3"
        ]
    );
}

#[test]
fn 上端から_12_パーセント以内でも繰り返さない行は除かない() {
    let input = {
        let mut d = Doc::new();
        // 数字を記号にそろえても、ページごとに違う文字列。
        for first in [
            "Alpha opens the page",
            "Beta opens the page",
            "Gamma opens the page",
        ] {
            d.page(400, 400);
            d.text(first, 40, 40);
            d.text("body text", 40, 200);
        }
        d.build()
    };
    let texts = all_texts(&input);
    assert_eq!(texts[0], "Alpha opens the page");
    assert_eq!(texts.len(), 6);
}

#[test]
fn 下端から_12_パーセント以内で繰り返す行でもページの最も下の行でなければ除かない() {
    let mut d = Doc::new();
    for p in 0..3 {
        d.page(400, 400);
        d.text(&format!("body text on page {}", p + 1), 40, 200);
        // 段の最後の短い行（中心は下端から約 11%）。その下にページ番号がある。
        d.text("of a line.", 40, 358);
        d.text(&format!("{}", p + 1), 200, 390);
    }
    let input = d.build();
    let texts = all_texts(&input);
    assert_eq!(
        texts.iter().filter(|t| *t == "of a line.").count(),
        3,
        "{texts:?}"
    );
}

#[test]
fn 下端から_6_パーセントを超え_12_パーセント以内で_1_回だけ現れる版面の中の数字だけの最も下の行は除かない()
 {
    let mut d = Doc::new();
    for p in 0..2 {
        d.page(400, 400);
        for r in 0..4 {
            d.text("body text of the page goes here", 40, 150 + r * 12);
        }
        if p == 0 {
            // 下端に置いた数字の表の最後の行（中心は下端から約 8%）。このページの最も下の行になる。
            d.text("2019 128 7", 60, 370);
        }
    }
    let input = d.build();
    let texts = all_texts(&input);
    assert!(texts.iter().any(|t| t == "2019 128 7"), "{texts:?}");
}

#[test]
fn 下端から_6_パーセントを超え_12_パーセント以内で繰り返すページ番号は除く() {
    let mut d = Doc::new();
    for p in 0..3 {
        d.page(400, 400);
        d.text(&format!("body text on page {}", p + 1), 40, 200);
        // ページ番号（中心は下端から約 8%）。数字を記号にそろえると、どのページでも同じ文字列になる。
        d.text(&format!("{}", p + 1), 200, 370);
    }
    let input = d.build();
    assert_eq!(
        all_texts(&input),
        vec![
            "body text on page 1",
            "body text on page 2",
            "body text on page 3"
        ]
    );
}

#[test]
fn 版面の左右の外にある数字だけの行はページの途中でも除く() {
    let mut d = Doc::new();
    d.page(400, 400);
    for r in 0..4 {
        d.text("body text of the page goes here", 40, 150 + r * 12);
    }
    // 右の余白の論文番号のタブ（本文より大きい 12 pt）。
    d.styled(
        "28",
        370 * crate::types::PT,
        170 * crate::types::PT,
        12 * crate::types::PT,
        test_flow::REGULAR,
    );
    // 版面の中にある数字だけの行（表のセルなど）は残す。
    d.text("2026", 60, 230);
    let input = d.build();
    let texts = all_texts(&input);
    assert!(!texts.iter().any(|t| t.contains("28")), "{texts:?}");
    assert!(texts.iter().any(|t| t == "2026"), "{texts:?}");
}

#[test]
fn 文字を含む行が短い列見出しだけのときは版面の外とみなさず数字の列を残す() {
    // 罫線もキャプションもない数字の表。文字を含む行は列見出しの `N` だけで、版面はその幅に縮む。
    // 右寄せした `123` と `456` は `N` より右から始まるが、本文の数字なので消さない（Codex のレビュー、PR #25）。
    let mut d = Doc::new();
    d.page(400, 400);
    // 数字は版面の右端（185 pt）から本文のフォントサイズ（10 pt）より離れた 200 pt に置き、隙間の規則では外になるようにする。
    d.text("N", 180, 150);
    d.text("123", 200, 170);
    d.text("456", 200, 190);
    let input = d.build();
    let texts = all_texts(&input);
    assert!(texts.iter().any(|t| t.contains("123")), "{texts:?}");
    assert!(texts.iter().any(|t| t.contains("456")), "{texts:?}");
}

#[test]
fn 文字の行より右にある空白で区切った数字だけの行は残す() {
    // 文字の行が短い覚え書きの、見出しのない数字の表。表の行は文字のどの行よりも右にあるが、本文なので消さない。
    let mut d = Doc::new();
    d.page(400, 400);
    d.text("the counts per site are listed here", 40, 150);
    d.text("12 30 45", 260, 170);
    d.text("7 81 92", 260, 190);
    let input = d.build();
    let texts = all_texts(&input);
    assert!(texts.iter().any(|t| t == "12 30 45"), "{texts:?}");
    assert!(texts.iter().any(|t| t == "7 81 92"), "{texts:?}");
}

#[test]
fn 版面の端のすぐ外にはみ出した数字だけの行は残す() {
    // 版面は 40 pt から本文の行の右端（31 字 × 5 pt で 195 pt）まで。
    // 右寄せした数字の列が、版面の右端より本文のフォントサイズ（10 pt）未満の 2 pt だけ外から始まる。
    let mut d = Doc::new();
    d.page(400, 400);
    for r in 0..4 {
        d.text("body text of the page goes here", 40, 150 + r * 12);
    }
    d.styled(
        "77",
        197 * crate::types::PT,
        230 * crate::types::PT,
        10 * crate::types::PT,
        test_flow::REGULAR,
    );
    let input = d.build();
    let texts = all_texts(&input);
    assert!(texts.iter().any(|t| t == "77"), "{texts:?}");
}

#[test]
fn 本文のフォントサイズの行が片方の段だけにあってももう片方の段の数字だけの行は残す() {
    // 左の段（50〜280 pt）は 10 pt の本文、右の段（315〜543 pt）は 8 pt の参考文献。
    // 8 pt の字形が最も多く、本文のフォントサイズは 8 pt になる。
    // 版面を 8 pt の行だけで決めると右の段になり、左の段の数字だけの表の行が版面の外として消える。
    let mut d = Doc::new();
    d.page(595, 842);
    for r in 0..6 {
        d.text(&format!("{:x<46}", "body"), 50, 200 + r * 12);
    }
    d.text("2019 128 7", 50, 290);
    for r in 0..14 {
        d.styled(
            &format!("{:y<57}", "ref"),
            315 * crate::types::PT,
            (200 + r * 10) * crate::types::PT,
            8 * crate::types::PT,
            test_flow::REGULAR,
        );
    }
    let input = d.build();
    assert_eq!(crate::lines::body_font_size(&input), 8 * crate::types::PT);
    let texts = all_texts(&input);
    assert!(texts.iter().any(|t| t == "2019 128 7"), "{texts:?}");
}

#[test]
fn 下端から_12_パーセントを超え_20_パーセント以内で繰り返す最も下のページ番号は除く() {
    // 標準の article の 1 段組みのページ番号は、下端から約 16.5% にある（tables.tex、math-cm.tex）。
    let mut d = Doc::new();
    for p in 0..2 {
        d.page(400, 400);
        for r in 0..4 {
            d.text("body text of the page goes here", 40, 150 + r * 12);
        }
        // 中心は下端から約 17%。
        d.text(&format!("{}", p + 1), 200, 335);
    }
    let input = d.build();
    let texts = all_texts(&input);
    assert!(!texts.iter().any(|t| t == "1" || t == "2"), "{texts:?}");
}

#[test]
fn 下端から_12_パーセントを超え_20_パーセント以内でも_1_回だけ現れる数字だけの行は除かない() {
    let mut d = Doc::new();
    for p in 0..2 {
        d.page(400, 400);
        for r in 0..4 {
            d.text("body text of the page goes here", 40, 150 + r * 12);
        }
        if p == 0 {
            d.text("2019 128 7", 60, 335);
        }
    }
    let input = d.build();
    let texts = all_texts(&input);
    assert!(texts.iter().any(|t| t == "2019 128 7"), "{texts:?}");
}

#[test]
fn 一ページだけの文書ではページの中央に置いた_1_つの数字の最も下の行をページ番号として除く() {
    let mut d = Doc::new();
    d.page(400, 400);
    for r in 0..4 {
        d.text("body text of the page goes here", 40, 150 + r * 12);
    }
    // 横の中央（200 pt）に置いた「1」。字形の幅は 5 pt。
    d.text("1", 198, 335);
    let input = d.build();
    let texts = all_texts(&input);
    assert!(!texts.iter().any(|t| t == "1"), "{texts:?}");
}

#[test]
fn 一ページだけの文書でも左に寄せた数字と空白で区切った数字の列は除かない() {
    for row in ["2019 128 7", "7"] {
        let mut d = Doc::new();
        d.page(400, 400);
        for r in 0..4 {
            d.text("body text of the page goes here", 40, 150 + r * 12);
        }
        d.text(row, 60, 335);
        let input = d.build();
        let texts = all_texts(&input);
        assert!(texts.iter().any(|t| t == row), "{texts:?}");
    }
}

/// 6 pt の普通の字形で `s` を置く（著作権の行やランニングヘッダーのような、本文より小さい行）。`x`、`y` は pt。
fn small(d: &mut Doc, s: &str, x: i32, y: i32) {
    use crate::types::PT;
    d.styled(s, x * PT, y * PT, 6 * PT, test_flow::REGULAR);
}

/// 10 pt の本文の行を 4 行置く。
fn body_lines(d: &mut Doc) {
    for r in 0..4 {
        d.text("body text of the page goes here", 40, 150 + r * 12);
    }
}

#[test]
fn 下端に重なった本文より小さい行は_12_パーセントより内側で最も下の行でなくても繰り返せば除く() {
    let mut d = Doc::new();
    for _ in 0..3 {
        d.page(400, 400);
        body_lines(&mut d);
        // 中心は下端から約 12.4%。下にもう 1 行あるので、ページの最も下の行でもない。
        small(&mut d, "Notice of the authors", 40, 352);
        // ページの最も下の行（中心は下端から約 10.4%）。
        small(&mut d, "Journal of examples", 40, 360);
    }
    let input = d.build();
    let texts = all_texts(&input);
    assert!(
        texts.iter().all(|t| t == "body text of the page goes here"),
        "{texts:?}"
    );
}

#[test]
fn 下端の重なりで除いた行より外側の行は_1_ページ目にしか現れなくても除く() {
    let mut d = Doc::new();
    for p in 0..3 {
        d.page(400, 400);
        body_lines(&mut d);
        if p == 0 {
            // 1 ページ目だけ 3 行で、2 行目と 3 行目の折り返しがほかのページと違う。
            small(&mut d, "Notice of the authors", 40, 344);
            small(&mut d, "Journal of examples and", 40, 352);
            small(&mut d, "Press only on page one", 40, 360);
        } else {
            small(&mut d, "Notice of the authors", 40, 352);
            small(&mut d, "Journal of examples", 40, 360);
        }
    }
    let input = d.build();
    let texts = all_texts(&input);
    assert!(
        texts.iter().all(|t| t == "body text of the page goes here"),
        "{texts:?}"
    );
}

#[test]
fn 本文のフォントサイズの行は下端の重なりに入れず繰り返しても除かない() {
    let mut d = Doc::new();
    for _ in 0..3 {
        d.page(400, 400);
        body_lines(&mut d);
        // 段の最後の短い本文の行（中心は下端から約 12.4%）のすぐ下に、小さいフッターがある。
        d.text("of a line.", 40, 352);
        small(&mut d, "Journal of examples", 40, 360);
    }
    let input = d.build();
    let texts = all_texts(&input);
    assert_eq!(
        texts.iter().filter(|t| *t == "of a line.").count(),
        3,
        "{texts:?}"
    );
    assert!(
        !texts.iter().any(|t| t == "Journal of examples"),
        "{texts:?}"
    );
}

#[test]
fn 一ページ目の題名より上にある上端の重なりの行は繰り返さなくても除く() {
    use crate::types::PT;
    let mut d = Doc::new();
    d.page(400, 400);
    // 学会の名前と巻と号のランニングヘッダー（中心は上端から約 4.6% と 6.6%）。
    small(&mut d, "CONF 2026 Guest Editors", 40, 20);
    small(&mut d, "Volume 1 Number 1", 40, 28);
    d.styled(
        "A Title of the Paper",
        40 * PT,
        60 * PT,
        20 * PT,
        test_flow::REGULAR,
    );
    body_lines(&mut d);
    d.page(400, 400);
    body_lines(&mut d);
    let input = d.build();
    let texts = all_texts(&input);
    assert_eq!(texts[0], "A Title of the Paper", "{texts:?}");
    assert!(
        !texts
            .iter()
            .any(|t| t.starts_with("CONF") || t.starts_with("Volume")),
        "{texts:?}"
    );
}

#[test]
fn 一ページ目の題名より上にある本文より大きい行は最も上の行でも除かない() {
    use crate::types::PT;
    let mut d = Doc::new();
    d.page(400, 400);
    // 題名の上の 12 pt の許諾の文（Attention Is All You Need）。1 行目の中心は上端から約 6.5%。
    for (r, s) in [
        "Permission is granted to reproduce",
        "the tables in this paper.",
    ]
    .iter()
    .enumerate()
    {
        d.styled(
            s,
            40 * PT,
            (30 + 14 * r as i32) * PT,
            12 * PT,
            test_flow::REGULAR,
        );
    }
    d.styled(
        "A Title of the Paper",
        40 * PT,
        80 * PT,
        20 * PT,
        test_flow::REGULAR,
    );
    body_lines(&mut d);
    d.page(400, 400);
    body_lines(&mut d);
    let input = d.build();
    let texts = all_texts(&input);
    assert_eq!(
        &texts[..3],
        &[
            "Permission is granted to reproduce",
            "the tables in this paper.",
            "A Title of the Paper"
        ],
        "{texts:?}"
    );
}

#[test]
fn 題名が一ページ目の最も上の行なら題名の下の小さい行は除かない() {
    use crate::types::PT;
    let mut d = Doc::new();
    d.page(400, 400);
    d.styled(
        "A Title of the Paper",
        40 * PT,
        30 * PT,
        20 * PT,
        test_flow::REGULAR,
    );
    small(&mut d, "Alice Example", 40, 40);
    body_lines(&mut d);
    d.page(400, 400);
    body_lines(&mut d);
    let input = d.build();
    let texts = all_texts(&input);
    assert_eq!(
        &texts[..2],
        &[
            "A Title of the Paper".to_string(),
            "Alice Example".to_string()
        ],
        "{texts:?}"
    );
}

#[test]
fn ヘッダーを除いたあとの段の左端は残った行から求め直す() {
    let mut d = Doc::new();
    for p in 0..2 {
        d.page(400, 400);
        // 本文より左に突き出たヘッダー。
        d.text("Running Head", 10, 16);
        d.text(&format!("body text on page {}", p + 1), 40, 200);
    }
    let input = d.build();
    let order = test_flow::reading_order(&input);
    assert_eq!(order.columns[0].x_min, 40 * crate::types::PT);
}

#[test]
fn 除いたヘッダーとページ番号の字形を_furniture_に入れる() {
    let input = pages_with_header(2, |_| Some("Head".to_string()));
    let order = test_flow::reading_order(&input);
    // 「Head」4 字形 × 2 ページと、ページ番号 1 字形 × 2 ページ。
    assert_eq!(order.furniture.len(), 10);
}

proptest! {
    // ADR-0006 の証明の候補 3、設計書 14 章「読み順と段落」。
    #[test]
    fn 読み順と除いた字形を合わせると入力の字形の番号をちょうど_1_回ずつ含む(input in test_flow::arbitrary_input_with_rects()) {
        prop_assert_eq!(crate::validate::validate(&input).err().filter(|e| *e != crate::ConvertError::NoText), None);
        let body = lines::body_font_size(&input);
        let mut pages = Vec::new();
        for p in 0..input.pages.len() {
            let (ls, outside) = lines::build_page_lines(&input, p);
            pages.push(layout::layout_page(&input, p, ls, outside, body));
        }
        let order = reading_order(&input, pages);
        let (read, excluded) = glyph_partition(&order);
        let mut all: Vec<usize> = read.into_iter().chain(excluded).collect();
        all.sort_unstable();
        let expected: Vec<usize> = (0..input.glyphs.len()).collect();
        prop_assert_eq!(all, expected);
    }
}
