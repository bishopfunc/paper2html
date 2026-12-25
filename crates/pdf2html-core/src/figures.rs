//! 図の範囲とキャプション、描く画素数の頭打ち（設計書 7 章「図と画像の最適化」の「図の範囲」「描く画素数」）。
//!
//! 担当：図・表・参考文献。
//! キャプションの見分け方と、範囲を打ち切る仕切りの行（本文の段落の行、キャプション、見出し）は、
//! 表（[`crate::tables`]）と共有する。

use crate::lines;
use crate::thresholds;
use crate::types::{ColumnLines, Coord, Input, Line, ReadingOrder, Rect, Region};

/// 図の範囲を求める。段落を作る前に呼ぶ（設計書 7 章「段組みと読み順の復元」の 7）。
///
/// - 入力：検査済みの `input`、読み順 `order`、本文のフォントサイズ `body_size`。
/// - 出力：図の範囲の列（ページの順、ページの中では上から下）。キャプションの行は `Region::caption` に入れる。
///   キャプションの行と範囲の中の字形は、このあと [`remove_region_glyphs`] で読み順から外す。
///   キャプションのない大きな画像も、`number` を `None` にして入れる。
///   描く画素数を元の画素数で頭打ちにする図では `pixel_cap` を入れる（「描く画素数」）。
pub fn find_figures(input: &Input, order: &ReadingOrder, body_size: i32) -> Vec<Region> {
    let mut out = Vec::new();
    for page in 0..input.pages.len() {
        let ctx = PageCtx::new(input, order, page, body_size);
        let reserved = crate::tables::rule_table_rects(input, &ctx);
        let elems: Vec<Elem> = page_elements(input, &ctx)
            .into_iter()
            // Rule だけで求めた表の範囲にある Rule は、図につながない（「図の範囲」）。
            .filter(|e| {
                !(e.kind == ElemKind::Rule && reserved.iter().any(|r| center_in(&e.rect, r)))
            })
            .collect();
        let mut used = vec![false; elems.len()];
        let mut regions: Vec<Region> = Vec::new();
        for (ci, cap) in ctx.captions.iter().enumerate() {
            if cap.kind != CaptionKind::Figure {
                continue;
            }
            let mut dir = Direction::Above;
            let mut found = clipped_elements(&ctx, ci, &elems, &used, dir);
            if found.is_empty() {
                dir = Direction::Below;
                found = clipped_elements(&ctx, ci, &elems, &used, dir);
            }
            let Some(union) = union_of(found.iter().map(|&(_, r)| r)) else {
                continue;
            };
            for &(k, _) in &found {
                if let Some(u) = used.get_mut(k) {
                    *u = true;
                }
            }
            let (Some(range), Some(clip)) = (ctx.search_range(ci, dir), ctx.clip_box(ci, dir))
            else {
                continue;
            };
            let rect = add_label_fragments(&ctx, cap, union, range, &clip, body_size);
            regions.push(Region {
                page,
                rect,
                number: Some(cap.number.clone()),
                caption: cap
                    .lines
                    .iter()
                    .filter_map(|&li| ctx.line(li).cloned())
                    .collect(),
                pixel_cap: None,
            });
        }
        // キャプションと結び付かなかった大きな画像を、キャプションのない図にする（「図の範囲」）。
        for (k, e) in elems.iter().enumerate() {
            if e.kind != ElemKind::Image || used.get(k).copied().unwrap_or(true) {
                continue;
            }
            let big = thresholds::UNCAPTIONED_IMAGE_MIN
                .ge(i64::from(e.rect.w), i64::from(body_size))
                && thresholds::UNCAPTIONED_IMAGE_MIN.ge(i64::from(e.rect.h), i64::from(body_size));
            if !big || regions.iter().any(|r| center_in(&e.rect, &r.rect)) {
                continue;
            }
            regions.push(Region {
                page,
                rect: e.rect,
                number: None,
                caption: Vec::new(),
                pixel_cap: None,
            });
        }
        // キャプションと結び付かなかったグラフの枠も、キャプションのない図にする（「図の範囲」）。
        for frame in &ctx.frames {
            let taken = regions.iter().any(|r| overlaps(frame, &r.rect))
                || reserved.iter().any(|r| overlaps(frame, r))
                || ctx.captions.iter().any(|c| overlaps(frame, &c.rect));
            if !taken {
                regions.push(Region {
                    page,
                    rect: *frame,
                    number: None,
                    caption: Vec::new(),
                    pixel_cap: None,
                });
            }
        }
        for r in &mut regions {
            r.pixel_cap = pixel_cap(input, page, &r.rect, body_size);
        }
        regions.sort_by_key(|r| (r.rect.y, r.rect.x));
        out.extend(regions);
    }
    out
}

/// 図と表の範囲の中にある字形を、読み順から外す。
///
/// - 入力：読み順 `order`（書き換える）、図と表の範囲 `regions`。
/// - 出力：`regions` と同じ長さの列で、範囲ごとに外した字形の数。
///   字形が 2 つ以上の範囲に入るときは、前の範囲で数える。
///   キャプションの行は、[`find_figures`] と [`crate::tables::find_tables`] が `Region::caption` に移したうえで、
///   この関数が範囲の中の字形と同じく読み順から外す（キャプションの字形は数えない）。
///   呼び出し側は、図と画像にする表の範囲の数だけを、除いた字形として数える（設計書 5 章「コアの型」）。
///   HTML の表にした範囲の字形はセルに入るので、除いた字形に数えない。
///   字形がなくなった行と段は消す。
///
/// 字形の外接矩形の中心が範囲の中にあれば外す（[`crate::tables::build_table`] がセルに入れる字形と同じ条件）。
pub fn remove_region_glyphs(
    input: &Input,
    order: &mut ReadingOrder,
    regions: &[Region],
) -> Vec<u64> {
    let mut counts = vec![0u64; regions.len()];
    let mut caption_glyphs: Vec<usize> = regions
        .iter()
        .flat_map(|r| r.caption.iter().flat_map(|l| l.glyphs.iter().copied()))
        .collect();
    caption_glyphs.sort_unstable();
    // 字形ごとに全ページの範囲を見ないよう、ページごとに範囲の位置をまとめる。
    let mut by_page: Vec<Vec<usize>> = vec![Vec::new(); input.pages.len()];
    for (k, r) in regions.iter().enumerate() {
        if let Some(v) = by_page.get_mut(r.page) {
            v.push(k);
        }
    }
    for column in &mut order.columns {
        for line in &mut column.lines {
            let on_page: &[usize] = by_page.get(line.page).map_or(&[], Vec::as_slice);
            line.glyphs.retain(|&gi| {
                if caption_glyphs.binary_search(&gi).is_ok() {
                    return false;
                }
                let Some(g) = input.glyphs.get(gi) else {
                    return true;
                };
                let hit = on_page.iter().copied().find(|&k| {
                    regions
                        .get(k)
                        .is_some_and(|reg| glyph_in(&g.rect(), &reg.rect))
                });
                match hit {
                    Some(k) => {
                        if let Some(c) = counts.get_mut(k) {
                            *c = c.saturating_add(1);
                        }
                        false
                    }
                    None => true,
                }
            });
        }
        column.lines.retain(|l| !l.glyphs.is_empty());
    }
    order.columns.retain(|c| !c.lines.is_empty());
    counts
}

/// 範囲の幅と高さ（1/64 pt）から `data-ratio` の値を作る（設計書 5 章「変換の出力」）。0 は 1 にする。
pub fn ratio(rect: &Rect) -> (u32, u32) {
    let w = u32::try_from(rect.w.max(1)).unwrap_or(1);
    let h = u32::try_from(rect.h.max(1)).unwrap_or(1);
    (w, h)
}

// --- キャプション ---

/// キャプションの種類。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum CaptionKind {
    /// `Figure 番号`、`Fig. 番号`。
    Figure,
    /// `Table 番号`。
    Table,
}

/// キャプションの始まりの語。`true` は語のあとに英字が続いてはならないもの（`Figures` を除くため）。
const CAPTION_WORDS: [(&[u8], CaptionKind, bool); 6] = [
    (b"Figure", CaptionKind::Figure, true),
    (b"FIGURE", CaptionKind::Figure, true),
    (b"Fig.", CaptionKind::Figure, false),
    (b"FIG.", CaptionKind::Figure, false),
    (b"Table", CaptionKind::Table, true),
    (b"TABLE", CaptionKind::Table, true),
];

/// 行頭の `Figure 番号` などを読んだ結果。
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct CaptionHead {
    /// 種類。
    pub kind: CaptionKind,
    /// 番号（`3`、`A.1`）。
    pub number: Vec<u8>,
    /// 番号の直後が区切りの記号か、番号で行が終わるか。
    pub delimited: bool,
    /// `Figure 番号` までの、空白を除いたバイト数（太字の判定で字形と対応づける）。
    pub head_bytes: usize,
}

/// 文字列の先頭が、キャプションの始まりの形か（設計書 7 章「図の範囲」「表の範囲」）。
/// 合字を分けた文字列を渡す。
pub(crate) fn parse_caption_head(text: &[u8]) -> Option<CaptionHead> {
    let (word, kind, word_end) = CAPTION_WORDS
        .iter()
        .find(|(w, _, _)| text.starts_with(w))
        .copied()?;
    let mut i = word.len();
    if word_end && text.get(i).is_some_and(|b| b.is_ascii_alphabetic()) {
        return None;
    }
    while text.get(i) == Some(&b' ') {
        i += 1;
    }
    let rest = text.get(i..)?;
    let n = number_len(rest);
    let number = rest.get(..n)?;
    if n == 0 || !caption_number_ok(number) {
        return None;
    }
    let after = text.get(i + n..).unwrap_or(&[]);
    let trimmed = trim_start_spaces(after);
    let delimited = trimmed.is_empty()
        || matches!(trimmed.first(), Some(b':' | b'.' | b'|'))
        || trimmed.starts_with("—".as_bytes())
        || trimmed.starts_with("–".as_bytes());
    let head_bytes = text
        .get(..i + n)
        .map_or(0, |h| h.iter().filter(|&&b| b != b' ').count());
    Some(CaptionHead {
        kind,
        number: number.to_vec(),
        delimited,
        head_bytes,
    })
}

/// 先頭の番号の形（英数字の並びを 1 つの `.` でつないだもの）の長さ。文末の `.` は含めない。
pub(crate) fn number_len(s: &[u8]) -> usize {
    let mut i = 0;
    loop {
        let start = i;
        while s.get(i).is_some_and(|b| b.is_ascii_alphanumeric()) {
            i += 1;
        }
        if i == start {
            // `.` の直後に英数字がない。直前の `.` は番号に含めない。
            return start.saturating_sub(usize::from(start > 0));
        }
        if s.get(i) == Some(&b'.') && s.get(i + 1).is_some_and(|b| b.is_ascii_alphanumeric()) {
            i += 1;
        } else {
            return i;
        }
    }
}

/// キャプションの番号として許す形か：数字を含むか、ローマ数字だけでできている（設計書 7 章「図の範囲」）。
pub(crate) fn caption_number_ok(number: &[u8]) -> bool {
    number.iter().any(u8::is_ascii_digit) || is_roman(number)
}

/// ローマ数字の大文字だけでできているか。
pub(crate) fn is_roman(s: &[u8]) -> bool {
    !s.is_empty()
        && s.iter()
            .all(|b| matches!(b, b'I' | b'V' | b'X' | b'L' | b'C'))
}

fn trim_start_spaces(s: &[u8]) -> &[u8] {
    let n = s.iter().take_while(|&&b| b == b' ').count();
    s.get(n..).unwrap_or(&[])
}

/// 合字（U+FB00〜U+FB06）を構成する文字に分ける（設計書 7 章「段組みと読み順の復元」の最後の箇条）。
pub(crate) fn decompose_ligatures(s: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(s.len());
    let mut i = 0;
    while let Some(&b) = s.get(i) {
        if b == 0xEF && s.get(i + 1) == Some(&0xAC) {
            let rep: Option<&[u8]> = match s.get(i + 2) {
                Some(0x80) => Some(b"ff"),
                Some(0x81) => Some(b"fi"),
                Some(0x82) => Some(b"fl"),
                Some(0x83) => Some(b"ffi"),
                Some(0x84) => Some(b"ffl"),
                Some(0x85 | 0x86) => Some(b"st"),
                _ => None,
            };
            if let Some(r) = rep {
                out.extend_from_slice(r);
                i += 3;
                continue;
            }
        }
        out.push(b);
        i += 1;
    }
    out
}

/// 行の文字列を、合字を分けて返す。
pub(crate) fn line_text_normalized(input: &Input, line: &Line) -> Vec<u8> {
    decompose_ligatures(&lines::line_text(input, line))
}

/// 行がキャプションの始まりなら、種類と番号を返す。
///
/// 番号の直後が区切りの記号でも行末でもなければ、`Figure 番号` までの字形がすべて太字で、
/// その次の字形が太字でないときだけキャプションにする（設計書 7 章「図の範囲」）。
pub(crate) fn caption_start(input: &Input, line: &Line) -> Option<(CaptionKind, Vec<u8>)> {
    let text = line_text_normalized(input, line);
    let head = parse_caption_head(&text)?;
    if head.delimited || bold_head_then_regular(input, line, head.head_bytes) {
        Some((head.kind, head.number))
    } else {
        None
    }
}

/// 行の先頭から、空白を除いて `head_bytes` バイトぶんの字形がすべて太字で、次の字形が太字でないか。
/// 空白だけの字形は数えも太字の判定もしない（抽出 Worker は空白を字形にしないが、念のため読み飛ばす）。
fn bold_head_then_regular(input: &Input, line: &Line, head_bytes: usize) -> bool {
    let mut count = 0usize;
    let mut glyphs = line
        .glyphs
        .iter()
        .copied()
        .filter(|&gi| !blank_glyph(input, gi));
    while count < head_bytes {
        let Some(gi) = glyphs.next() else {
            return false;
        };
        if !input.glyph_font(gi).is_some_and(|f| f.bold()) {
            return false;
        }
        let t = decompose_ligatures(input.glyph_text(gi));
        count = count.saturating_add(t.iter().filter(|&&b| b != b' ').count());
    }
    if count != head_bytes {
        return false;
    }
    match glyphs.next() {
        Some(gi) => !input.glyph_font(gi).is_some_and(|f| f.bold()),
        None => false,
    }
}

/// 空白だけの字形（空の字形を含む）か。
fn blank_glyph(input: &Input, gi: usize) -> bool {
    input.glyph_text(gi).iter().all(|&b| b == b' ')
}

// --- ページの行と仕切りの行 ---

/// ページの 1 行と、その行の分類。
pub(crate) struct LineInfo<'a> {
    /// 行。
    pub line: &'a Line,
    /// 仕切りの行（本文の段落の行の続き、キャプション、見出し）か。
    pub barrier: bool,
    /// キャプションの行なら、[`PageCtx::captions`] の中の位置。
    pub caption: Option<usize>,
}

/// キャプション（始まりの行と続く行）。
pub(crate) struct Caption {
    /// 種類。
    pub kind: CaptionKind,
    /// 番号。
    pub number: Vec<u8>,
    /// 行（[`PageCtx::lines`] の中の位置）。
    pub lines: Vec<usize>,
    /// 行の外接矩形をまとめた矩形。
    pub rect: Rect,
    /// 最後の行のベースライン。キャプションの下はここから探す（字形の深さの中に Rule が来ることがあるため）。
    pub baseline: Coord,
    /// 要素（ImageRef、Rule、PathBox）、足す行の断片、仕切りの行を探す横の範囲の左端。
    /// 読み順の段の左端（全幅の段ならページの左端）と、段の行の左端の小さいほう。
    pub span_left: Coord,
    /// 探す横の範囲の右端。読み順の段の右端（全幅の段ならページの右端）と、段の行の右端の大きいほう。
    pub span_right: Coord,
    /// キャプションのある段（[`PageCtx::columns`] の中の位置）。
    pub column: usize,
}

/// ページの読み順の段の 1 つの、行の広がり。図の要素を切る矩形の横の範囲を決めるのに使う（設計書 7 章「図の範囲」）。
pub(crate) struct ColumnExtent {
    /// 全幅の段か。
    pub full_width: bool,
    /// 段の行の左端の最小。
    pub left: Coord,
    /// 段の行の右端の最大。
    pub right: Coord,
    /// 段の行の上端の最小。
    pub top: Coord,
    /// 段の行の下端の最大。
    pub bottom: Coord,
}

/// 1 ページの行の分類とキャプション。図と表の範囲を求めるときに共有する。
pub(crate) struct PageCtx<'a> {
    /// ページの番号。
    pub page: usize,
    /// ページの幅。
    pub width: Coord,
    /// ページの高さ。
    pub height: Coord,
    /// 本文のフォントサイズ。
    pub body_size: Coord,
    /// ページの行（読み順の段の順、段の中では上から下）。
    pub lines: Vec<LineInfo<'a>>,
    /// キャプション（読み順の順）。
    pub captions: Vec<Caption>,
    /// 読み順の段の行の広がり（読み順の順）。
    pub columns: Vec<ColumnExtent>,
    /// ヘッダー、フッター、ページ番号として除いた、このページの字形の外接矩形。
    pub furniture: Vec<Rect>,
    /// グラフの枠（[`chart_frames`]）。
    pub frames: Vec<Rect>,
}

impl<'a> PageCtx<'a> {
    /// 読み順の中の、ページ `page` の段から作る。
    pub(crate) fn new(
        input: &Input,
        order: &'a ReadingOrder,
        page: usize,
        body_size: Coord,
    ) -> PageCtx<'a> {
        let height = input.pages.get(page).map_or(0, |p| p.height);
        let width = input.pages.get(page).map_or(0, |p| p.width);
        let glyph_range = input.pages.get(page).map(|p| p.glyphs.range());
        let furniture = order
            .furniture
            .iter()
            .filter(|&gi| glyph_range.as_ref().is_some_and(|r| r.contains(gi)))
            .filter_map(|&gi| input.glyphs.get(gi).map(|g| g.rect()))
            .collect();
        let mut ctx = PageCtx {
            page,
            width,
            height,
            body_size,
            lines: Vec::new(),
            captions: Vec::new(),
            columns: Vec::new(),
            furniture,
            frames: chart_frames(input, page, body_size),
        };
        // 本文の段落のある PathBox（ページの背景や、文章を囲む枠）は、グラフの枠にしない。
        let body_lines: Vec<Rect> = order
            .columns
            .iter()
            .filter(|c| c.page == page)
            .flat_map(|column| {
                column
                    .lines
                    .iter()
                    .zip(body_run(input, &column.lines, body_size))
                    .filter(|(_, body)| *body)
                    .map(|(l, _)| l.bbox)
            })
            .collect();
        ctx.frames.retain(|f| {
            !body_lines.iter().any(|l| center_in(l, f))
                && !order
                    .columns
                    .iter()
                    .filter(|c| c.page == page)
                    .any(|c| holds_prose(input, &c.lines, f))
        });
        for column in order.columns.iter().filter(|c| c.page == page) {
            ctx.push_column(input, column);
        }
        ctx
    }

    fn push_column(&mut self, input: &Input, column: &'a ColumnLines) {
        let col: &'a [Line] = &column.lines;
        let page = self.page;
        let Some(left) = col.iter().map(|l| l.bbox.x).min() else {
            return;
        };
        let right = col.iter().map(|l| l.bbox.right()).max().unwrap_or(left);
        // 要素を探す横の範囲は、行の端でなく読み順の段の端まで広げる。
        // 図だけのページや全幅の図では段の行が短いキャプションだけになり、行の端で探すと、
        // キャプションより横に広い図の要素（中央の画像、左右 2 枚のパネル）を取りこぼすため。
        // 段の端が決まっていない（`x_min >= x_max`）ときは、行の端だけを使う。
        let (col_left, col_right) = if column.full_width {
            (0, self.width)
        } else if column.x_min < column.x_max {
            (column.x_min, column.x_max)
        } else {
            (left, right)
        };
        let span_left = left.min(col_left);
        let span_right = right.max(col_right);
        let column_index = self.columns.len();
        self.columns.push(ColumnExtent {
            full_width: column.full_width,
            left,
            right,
            top: col.iter().map(|l| l.bbox.y).min().unwrap_or(0),
            bottom: col.iter().map(|l| l.bbox.bottom()).max().unwrap_or(0),
        });
        let base = self.lines.len();
        let body = body_run(input, col, self.body_size);
        let spacing = median_spacing(col);
        // 行 `prev` と次の行 `next` の行間が、段落にまとめるときの条件に合うか。
        let close = |prev: &Line, next: &Line| close_lines(spacing, prev, next);
        // 行が段の左端から字下げして始まるか。
        let indented = |l: &Line| indented_from(left, l);
        for (k, line) in col.iter().enumerate() {
            // グラフの中の太字の文字（軸の目盛りの `76` など）を見出しと取り違えると、図の範囲がそこで切れるため。
            let heading = heading_like(input, line, self.body_size, left)
                && !self.frames.iter().any(|f| center_in(&line.bbox, f));
            self.lines.push(LineInfo {
                line,
                barrier: body.get(k).copied().unwrap_or(false) || heading,
                caption: None,
            });
        }
        // キャプションの始まりの行から、段落と同じ条件で続く行までをキャプションにする（「図の範囲」）。
        let rules: Vec<Rect> = input
            .pages
            .get(page)
            .and_then(|p| input.rules.get(p.rules.range()))
            .unwrap_or(&[])
            .iter()
            .map(|r| r.rect)
            .filter(|r| r.w > r.h)
            .collect();
        let mut k = 0;
        while k < col.len() {
            let Some(start) = col.get(k) else { break };
            let Some((kind, number)) = caption_start(input, start) else {
                k += 1;
                continue;
            };
            let size = mode_size(input, start);
            let mut members = vec![k];
            let mut last = k;
            let mut j = k + 1;
            // 本文を横に回り込ませた表や図（`wraptable`）のキャプションは、回り込んだ本文の行と交互に並ぶ。
            // キャプションの始まりの行と横に重ならない行は飛ばし、飛ばしたあとは、キャプションと横に重なる行の
            // 行間と、キャプションの始まりの行の左端で続きを決める（設計書 7 章「図の範囲」）。
            let beside =
                |l: &Line| l.bbox.right() <= start.bbox.x || l.bbox.x >= start.bbox.right();
            let overlapping: Vec<Line> = col.iter().filter(|l| !beside(l)).cloned().collect();
            let wrapped_spacing = median_spacing(&overlapping);
            let mut skipped = false;
            while let (Some(prev), Some(next)) = (col.get(last), col.get(j)) {
                if beside(next) {
                    skipped = true;
                    j += 1;
                    continue;
                }
                // 行と次の行の間に水平の Rule があれば止める（表の見出しの行をキャプションに入れないため）。
                let ruled = rules.iter().any(|r| {
                    let cy = center_y(r);
                    cy > prev.baseline && cy < next.bbox.y && r.x < right && r.right() > left
                });
                let (near, indent) = if skipped {
                    let gap = i64::from(next.baseline) - i64::from(prev.baseline);
                    let near = wrapped_spacing.is_some_and(|s| {
                        gap > 0 && thresholds::PARAGRAPH_LINE_SPACING.le(gap, i64::from(s))
                    });
                    let indent = thresholds::PARAGRAPH_INDENT.ge(
                        i64::from(next.bbox.x) - i64::from(start.bbox.x),
                        i64::from(next.size),
                    );
                    (near, indent)
                } else {
                    // 段の行の多くが小さい字の表のとき、行間の中央値は表の行間になる。フォントサイズの 1.5 倍以内の行間は、
                    // 中央値によらず続きとみなす（Nemotron-Cascade、arXiv 2512.13607v2 の表 21、2026-12-26）。
                    let gap = i64::from(next.baseline) - i64::from(prev.baseline);
                    let tight = gap > 0
                        && size.is_some_and(|s| {
                            thresholds::CAPTION_LINE_SPACING.le(gap, i64::from(s))
                        });
                    (close(prev, next) || tight, indented(next))
                };
                if !near
                    || ruled
                    || indent
                    || mode_size(input, next) != size
                    || caption_start(input, next).is_some()
                {
                    break;
                }
                members.push(j);
                last = j;
                j += 1;
            }
            let j = last + 1;
            let ci = self.captions.len();
            let mut rect = start.bbox;
            for &m in &members {
                if let Some(info) = self.lines.get_mut(base + m) {
                    info.caption = Some(ci);
                    info.barrier = true;
                    rect = rect.union(&info.line.bbox);
                }
            }
            self.captions.push(Caption {
                kind,
                number,
                lines: members.iter().map(|m| base + m).collect(),
                rect,
                baseline: members
                    .last()
                    .and_then(|&m| col.get(m))
                    .map_or(start.baseline, |l| l.baseline),
                span_left,
                span_right,
                column: column_index,
            });
            k = j;
        }
    }

    /// 位置 `i` の行。
    pub(crate) fn line(&self, i: usize) -> Option<&'a Line> {
        self.lines.get(i).map(|l| l.line)
    }

    /// 横の範囲 `left`〜`right`（キャプションの要素を探す横の範囲）と横に重なる仕切りの行のうち、`y` より上で最も近い行の縦の中心。
    /// なければ `Coord::MIN`。キャプション `skip` の行は数えない。
    /// 中心でなく重なりで決めるのは、2 段組みのページの全幅の行（概要、全幅のキャプション）の中心は段間にあり、
    /// 中心で決めると左右どちらの段の仕切りにもならないため。
    pub(crate) fn barrier_above(&self, left: Coord, right: Coord, y: Coord, skip: usize) -> Coord {
        self.barriers(left, right, skip)
            .map(center_y)
            .filter(|&cy| cy < y)
            .max()
            .unwrap_or(Coord::MIN)
    }

    /// [`PageCtx::barrier_above`] の下向き。なければ `Coord::MAX`。
    pub(crate) fn barrier_below(&self, left: Coord, right: Coord, y: Coord, skip: usize) -> Coord {
        self.barriers(left, right, skip)
            .map(center_y)
            .filter(|&cy| cy > y)
            .min()
            .unwrap_or(Coord::MAX)
    }

    /// 横の範囲 `left`〜`right` と横に重なる仕切りの行の外接矩形。キャプション `skip` の行は除く。
    fn barriers(&self, left: Coord, right: Coord, skip: usize) -> impl Iterator<Item = &Rect> {
        self.lines
            .iter()
            .filter(move |l| l.barrier && l.caption != Some(skip))
            .map(|l| &l.line.bbox)
            .filter(move |b| b.x < right && b.right() > left)
    }

    /// キャプション `ci` から方向 `dir` に探した図の要素を、合わせる前に切る矩形（設計書 7 章「図の範囲」）。
    ///
    /// 縦は、要素を探した縦の範囲を決めた仕切りの行の端とキャプションの端の間で、
    /// ヘッダーとフッターとして除いた字形（上端と下端から高さの 12% の範囲に中心があるもの）の内側。
    /// 横は、全幅の段ならページの端まで、そうでなければ、切る矩形かキャプションの段と縦に重なる左右の段の行の手前まで
    /// （なければページの端まで）。
    /// キャプションの段の行の端では切らない（段より少し広い図を切り落とさないため）。
    pub(crate) fn clip_box(&self, ci: usize, dir: Direction) -> Option<Rect> {
        let cap = self.captions.get(ci)?;
        let (lo, hi) = self.search_range(ci, dir)?;
        let barriers = || self.barriers(cap.span_left, cap.span_right, ci);
        let margin = thresholds::FIGURE_CLIP_TEXT_MARGIN.of(self.body_size);
        let (mut top, mut bottom) = match dir {
            // 範囲の端を決めた行（縦の中心が `lo` か `hi` の行）の外接矩形の端まで。
            Direction::Above => (
                barriers()
                    .filter(|b| center_y(b) == lo)
                    .map(Rect::bottom)
                    .max()
                    .unwrap_or(0),
                clip_coord(i64::from(cap.rect.y) - margin),
            ),
            Direction::Below => (
                cap.rect.bottom(),
                barriers()
                    .filter(|b| center_y(b) == hi)
                    .map(|b| clip_coord(i64::from(b.y) - margin))
                    .min()
                    .unwrap_or(self.height),
            ),
        };
        // 横の範囲を先に、ヘッダーとフッターで切る前の縦の範囲で決め、ヘッダーとフッターの行はその横の範囲に重なるものだけで切る。
        // ページの横の余白にある行番号（数字だけの行）も furniture に入るので（order.rs）、
        // 隣の段の横の行番号で、この段の図の上端か下端を切らないため。
        let (h_left, h_right) = self.horizontal_clip(cap.column, top, bottom)?;
        let band = thresholds::FURNITURE_BAND.of(self.height);
        for f in &self.furniture {
            if f.x >= h_right || f.right() <= h_left {
                continue;
            }
            let cy = i64::from(center_y(f));
            if cy < band {
                top = top.max(f.bottom());
            } else if cy > i64::from(self.height) - band {
                bottom = bottom.min(f.y);
            }
        }
        let top = top.max(0);
        let bottom = bottom.min(self.height).max(top);
        let (left, right) = self.horizontal_clip(cap.column, top, bottom)?;
        Some(Rect {
            x: left,
            y: top,
            w: right - left,
            h: bottom - top,
        })
    }

    /// 段 `column` の図の範囲の横の端。縦の範囲 `top`〜`bottom` とその段を合わせた縦の範囲に重なる、隣の段の行の端までにする。
    /// 段が全幅なら、ページの幅いっぱい。
    fn horizontal_clip(&self, column: usize, top: Coord, bottom: Coord) -> Option<(Coord, Coord)> {
        let (mut left, mut right) = (0, self.width);
        let own = self.columns.get(column)?;
        if !own.full_width {
            // 縦に重なるかは、切る矩形とキャプションの段を合わせた縦の範囲で見る。
            // 段の上の図では、隣の段の行が図の高さより下から始まることがあり（隣の段の上にも図があるとき）、
            // 切る矩形だけで見ると隣の段の図まで範囲に入るため。
            let (v_top, v_bottom) = (top.min(own.top), bottom.max(own.bottom));
            for (k, c) in self.columns.iter().enumerate() {
                if k == column || c.full_width || c.top >= v_bottom || c.bottom <= v_top {
                    continue;
                }
                if c.right <= own.left {
                    left = left.max(c.right);
                } else if c.left >= own.right {
                    right = right.min(c.left);
                }
            }
        }
        Some((left, right.max(left)))
    }

    /// 縦の中心がヘッダーとフッターの範囲（ページの上端と下端から高さの 6%）にあるか。
    pub(crate) fn in_header_footer(&self, rect: &Rect) -> bool {
        let band = thresholds::HEADER_FOOTER_BAND.of(self.height);
        let cy = i64::from(center_y(rect));
        cy < band || cy > i64::from(self.height) - band
    }

    /// キャプション `ci` から見て、方向 `dir` で仕切りの行を越えない縦の範囲（両端を含まない）。
    pub(crate) fn search_range(&self, ci: usize, dir: Direction) -> Option<(Coord, Coord)> {
        let cap = self.captions.get(ci)?;
        Some(match dir {
            Direction::Above => (
                self.barrier_above(cap.span_left, cap.span_right, cap.rect.y, ci),
                cap.rect.y,
            ),
            Direction::Below => (
                cap.baseline,
                self.barrier_below(cap.span_left, cap.span_right, cap.baseline, ci),
            ),
        })
    }
}

/// キャプションから見た探す向き。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Direction {
    /// キャプションの上。
    Above,
    /// キャプションの下。
    Below,
}

/// 行の字形のフォントサイズの最頻値（同じ数なら小さいほう）。
pub(crate) fn mode_size(input: &Input, line: &Line) -> Option<Coord> {
    let mut sizes: Vec<Coord> = line
        .glyphs
        .iter()
        .filter_map(|&gi| input.glyphs.get(gi).map(|g| g.size))
        .collect();
    sizes.sort_unstable();
    let mut best: Option<(Coord, usize)> = None;
    let mut i = 0;
    while let Some(&s) = sizes.get(i) {
        let n = sizes.iter().skip(i).take_while(|&&t| t == s).count();
        if best.is_none_or(|(_, bn)| n > bn) {
            best = Some((s, n));
        }
        i += n.max(1);
    }
    best.map(|(s, _)| s)
}

/// 行の字形の間に、表の列の境とみなす隙間（フォントサイズの 1.0 倍を超える隙間）があるか。
/// 本文のフォントサイズで段の幅いっぱいに組んだ表の行を、本文の段落の行に数えないために使う（設計書 7 章「表の範囲」）。
/// 両端揃えの本文の語の間は、フォントサイズの 1.0 倍まで広がらない。
pub(crate) fn has_column_gap(input: &Input, line: &Line) -> bool {
    let mut right: Option<Coord> = None;
    for &gi in &line.glyphs {
        let Some(g) = input.glyphs.get(gi) else {
            continue;
        };
        if input.glyph_text(gi).iter().all(|&b| b == b' ') {
            continue;
        }
        if let Some(r) = right {
            let gap = i64::from(g.x) - i64::from(r);
            if !thresholds::BODY_LINE_MAX_GAP.le(gap, i64::from(g.size)) {
                return true;
            }
        }
        let end = g.x.saturating_add(g.w);
        right = Some(right.map_or(end, |r| r.max(end)));
    }
    false
}

/// 行 `prev` と次の行 `next` の行間が、段落にまとめるときの条件に合うか。`spacing` は段の行間の中央値。
fn close_lines(spacing: Option<Coord>, prev: &Line, next: &Line) -> bool {
    let gap = i64::from(next.baseline) - i64::from(prev.baseline);
    spacing.is_some_and(|s| gap > 0 && thresholds::PARAGRAPH_LINE_SPACING.le(gap, i64::from(s)))
}

/// 行が段の左端 `left` から字下げして始まるか。
fn indented_from(left: Coord, l: &Line) -> bool {
    thresholds::PARAGRAPH_INDENT.ge(i64::from(l.bbox.x) - i64::from(left), i64::from(l.size))
}

/// 段の行ごとの、本文の段落とみなせる行の続きに入るか：本文のフォントサイズで段の幅の 90% 以上の行が
/// 2 行以上続く（「図の範囲」）。
fn body_run(input: &Input, col: &[Line], body_size: Coord) -> Vec<bool> {
    let left = col.iter().map(|l| l.bbox.x).min().unwrap_or(0);
    let right = col.iter().map(|l| l.bbox.right()).max().unwrap_or(left);
    let width = right.saturating_sub(left);
    let wide: Vec<bool> = col
        .iter()
        .map(|l| {
            width > 0
                && mode_size(input, l) == Some(body_size)
                && thresholds::BODY_LINE_WIDTH.ge(i64::from(l.bbox.w), i64::from(width))
                && !has_column_gap(input, l)
        })
        .collect();
    let spacing = median_spacing(col);
    let mut body = vec![false; col.len()];
    let mut i = 0;
    while i < col.len() {
        let mut j = i;
        while wide.get(j).copied().unwrap_or(false) {
            j += 1;
        }
        if j - i >= thresholds::BODY_LINE_MIN_RUN {
            // 続きのすぐ下の、字下げせずに同じ行間で続く本文のフォントサイズの行は、段落の最後の短い行として含める。
            // 図のすぐ上の段落の最後の行を、クリップの外まで広がる外接矩形が図に取り込まないため（「図の範囲」）。
            let last_line = match (col.get(j.wrapping_sub(1)), col.get(j)) {
                (Some(prev), Some(next)) => {
                    mode_size(input, next) == Some(body_size)
                        && close_lines(spacing, prev, next)
                        && !indented_from(left, next)
                }
                _ => false,
            };
            let end = if last_line { j + 1 } else { j };
            for b in body.iter_mut().take(end).skip(i) {
                *b = true;
            }
        }
        i = j.max(i + 1);
    }
    body
}

/// 枠 `frame` の中に、文章の行が 2 行以上続くか。文章の行は、幅が枠の幅の 50% 以上で、大きな空きのない行とする。
///
/// 付録のプロンプトの例を囲む枠は、本文より小さい文字や、段の幅より短い行で組まれるので、[`body_run`] では
/// 文章と分からない（Nemotron-Cascade、arXiv 2512.13607v2 の 44 ページ、2026-12-26）。
/// グラフの中の横に長い行は軸の目盛りか凡例で、語の間が大きく空く。
fn holds_prose(input: &Input, col: &[Line], frame: &Rect) -> bool {
    let mut run = 0;
    for l in col {
        let prose = center_in(&l.bbox, frame)
            && thresholds::PROSE_LINE_WIDTH.ge(i64::from(l.bbox.w), i64::from(frame.w))
            && !has_column_gap(input, l);
        run = if prose { run + 1 } else { 0 };
        if run >= thresholds::BODY_LINE_MIN_RUN {
            return true;
        }
    }
    false
}

/// 段の行のベースラインの差（正のもの）の中央値。差がなければ `None`。
fn median_spacing(col: &[Line]) -> Option<Coord> {
    let mut d: Vec<Coord> = col
        .windows(2)
        .filter_map(|w| match w {
            [a, b] => Some(b.baseline.saturating_sub(a.baseline)),
            _ => None,
        })
        .filter(|&v| v > 0)
        .collect();
    d.sort_unstable();
    d.get(d.len() / 2).copied()
}

/// 番号のない見出しの名前の一覧（設計書 7 章「見出しの候補」）。小文字で比べる。
const HEADING_NAMES: [&[u8]; 8] = [
    b"abstract",
    b"acknowledgments",
    b"acknowledgements",
    b"acknowledgment",
    b"references",
    b"bibliography",
    "参考文献".as_bytes(),
    b"appendix",
];

/// 見出しの判定より前に使う、見出しらしい行か（設計書 7 章「図の範囲」）。
/// 太字か本文より 1 pt 以上大きい行で、番号の形か名前の一覧に合うもの。
/// または、すべて太字で本文より 1 pt 以上大きく、段の左端 `left` から字下げせずに始まる行。
///
/// 後者は、付録の `Attention Visualizations` のような番号のない見出しのすぐ下の図で、
/// 見出しを図の範囲に取り込まないため（Transformer の論文の 13 ページ、2026-12-07）。
/// 段の左端から始まる条件を置くのは、グラフの上の中央に寄せた太字の題を仕切りの行にしないためである。
fn heading_like(input: &Input, line: &Line, body_size: Coord, left: Coord) -> bool {
    // 空白だけの字形は太字の判定から外す（[`bold_head_then_regular`] と同じ）。
    let mut visible = line
        .glyphs
        .iter()
        .filter(|&&gi| !blank_glyph(input, gi))
        .peekable();
    let all_bold = visible.peek().is_some()
        && visible.all(|&gi| input.glyph_font(gi).is_some_and(|f| f.bold()));
    let size = mode_size(input, line);
    let bigger = size.is_some_and(|s| s.saturating_sub(body_size) >= thresholds::HEADING_SIZE_DIFF);
    // 本文より 1 pt 以上小さい太字は見出しにしない。表の中の小さい太字の `A B C D` が仕切りの行になり、
    // 表の範囲が作れなかったため（Nemotron-Cascade、arXiv 2512.13607v2 の表 21、2026-12-26）。
    if size.is_some_and(|s| body_size.saturating_sub(s) >= thresholds::HEADING_SIZE_DIFF) {
        return false;
    }
    let flush_left = !thresholds::PARAGRAPH_INDENT.ge(
        i64::from(line.bbox.x) - i64::from(left),
        i64::from(line.size),
    );
    if all_bold && bigger && flush_left {
        return true;
    }
    if !(all_bold || bigger) {
        return false;
    }
    let text = line_text_normalized(input, line);
    heading_number_form(&text) || {
        let lower = text.trim_ascii().to_ascii_lowercase();
        HEADING_NAMES.iter().any(|n| lower == *n)
    }
}

/// 見出しの番号の形（`3 `、`3.2 `、`IV. `、`A `、`A.1 `）で始まるか。
fn heading_number_form(text: &[u8]) -> bool {
    let digits = text.iter().take_while(|b| b.is_ascii_digit()).count();
    if digits > 0 {
        let n = number_len(text);
        // `3D view`、`10ms` のような数字で始まる語を見出しの番号にしない。
        if !text
            .get(..n)
            .unwrap_or(&[])
            .iter()
            .all(|b| b.is_ascii_digit() || *b == b'.')
        {
            return false;
        }
        let rest = text.get(n..).unwrap_or(&[]);
        let rest = rest.strip_prefix(b".").unwrap_or(rest);
        return rest.first() == Some(&b' ');
    }
    let roman = text.iter().take_while(|b| is_roman(&[**b])).count();
    if roman > 0 && text.get(roman) == Some(&b'.') && text.get(roman + 1) == Some(&b' ') {
        return true;
    }
    if text.first().is_some_and(u8::is_ascii_uppercase) {
        let n = number_len(text);
        let number = text.get(..n).unwrap_or(&[]);
        // `A`、`A.1` の形だけ（`About` のような語は除く）。
        let ok = number.len() == 1
            || (number.get(1) == Some(&b'.')
                && number
                    .iter()
                    .skip(2)
                    .all(|b| *b == b'.' || b.is_ascii_digit()));
        let rest = text.get(n..).unwrap_or(&[]);
        let rest = rest.strip_prefix(b".").unwrap_or(rest);
        return ok && rest.first() == Some(&b' ');
    }
    false
}

/// グラフの枠の候補：幅と高さが本文のフォントサイズの 3 倍以上の PathBox のうち、中に Rule と PathBox の中心が
/// [`thresholds::CHART_FRAME_MIN_ELEMENTS`] 個以上あるもの。ページの外へはみ出す部分は切る。大きいものから並べ、
/// 前の枠に中心が入る枠は除く（設計書 7 章「図の範囲」）。
fn chart_frames(input: &Input, page: usize, body_size: Coord) -> Vec<Rect> {
    let Some(info) = input.pages.get(page) else {
        return Vec::new();
    };
    let sheet = Rect {
        x: 0,
        y: 0,
        w: info.width,
        h: info.height,
    };
    let rules = input.rules.get(info.rules.range()).unwrap_or(&[]);
    let paths = input.paths.get(info.paths.range()).unwrap_or(&[]);
    if rules.len().saturating_add(paths.len()) < thresholds::CHART_FRAME_MIN_ELEMENTS {
        return Vec::new();
    }
    let min = thresholds::UNCAPTIONED_IMAGE_MIN;
    let mut boxes: Vec<Rect> = paths
        .iter()
        .filter_map(|p| clip_rect(&p.rect, &sheet))
        .filter(|r| {
            min.ge(i64::from(r.w), i64::from(body_size))
                && min.ge(i64::from(r.h), i64::from(body_size))
        })
        .collect();
    boxes.sort_by_key(|r| {
        (
            core::cmp::Reverse(i64::from(r.w).saturating_mul(i64::from(r.h))),
            r.y,
            r.x,
        )
    });
    boxes.truncate(thresholds::CHART_FRAME_MAX_BOXES);
    let mut out: Vec<Rect> = Vec::new();
    for b in boxes {
        if out.iter().any(|o| center_in(&b, o)) {
            continue;
        }
        let inside = rules
            .iter()
            .map(|r| r.rect)
            .chain(paths.iter().map(|p| p.rect))
            .filter(|r| center_in(r, &b))
            .take(thresholds::CHART_FRAME_MIN_ELEMENTS + 1)
            .count();
        // 枠そのものの PathBox も数えるので、1 つ多く求める。
        if inside > thresholds::CHART_FRAME_MIN_ELEMENTS {
            out.push(b);
        }
    }
    out
}

// --- 図の要素 ---

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ElemKind {
    Image,
    Rule,
    Path,
}

#[derive(Clone, Copy, Debug)]
struct Elem {
    kind: ElemKind,
    rect: Rect,
}

/// ページの ImageRef、Rule、PathBox のうち、ヘッダーとフッターの範囲にないもの。
fn page_elements(input: &Input, ctx: &PageCtx<'_>) -> Vec<Elem> {
    let Some(info) = input.pages.get(ctx.page) else {
        return Vec::new();
    };
    let images = input
        .images
        .get(info.images.range())
        .unwrap_or(&[])
        .iter()
        .map(|i| Elem {
            kind: ElemKind::Image,
            rect: i.rect,
        });
    let rules = input
        .rules
        .get(info.rules.range())
        .unwrap_or(&[])
        .iter()
        .map(|r| Elem {
            kind: ElemKind::Rule,
            rect: r.rect,
        });
    let paths = input
        .paths
        .get(info.paths.range())
        .unwrap_or(&[])
        .iter()
        .map(|p| Elem {
            kind: ElemKind::Path,
            rect: p.rect,
        });
    images
        .chain(rules)
        .chain(paths)
        .filter(|e| !ctx.in_header_footer(&e.rect))
        .collect()
}

/// キャプション `ci` の段にあり、仕切りの行を越えずに `dir` の向きにある、まだ使っていない要素。
fn collect_elements(
    ctx: &PageCtx<'_>,
    ci: usize,
    elems: &[Elem],
    used: &[bool],
    dir: Direction,
) -> Vec<usize> {
    let (Some(cap), Some((lo, hi))) = (ctx.captions.get(ci), ctx.search_range(ci, dir)) else {
        return Vec::new();
    };
    elems
        .iter()
        .enumerate()
        .filter(|(k, _)| !used.get(*k).copied().unwrap_or(true))
        .filter(|(_, e)| in_range(center_x(&e.rect), cap.span_left, cap.span_right))
        .filter(|(_, e)| {
            let cy = center_y(&e.rect);
            cy > lo && cy < hi
        })
        .map(|(k, _)| k)
        .collect()
}

/// [`collect_elements`] で集めた要素の外接矩形を、[`PageCtx::clip_box`] で切ったもの（要素の位置と、切った矩形）。
/// 切る矩形と重ならない要素は除く。
/// 抽出 Worker は PathBox をクリップのパスで切らないので、外接矩形がヘッダー、キャプション、隣の段の本文、
/// 上の見出しまで広がり、切らずに合わせると、それらの字形を図に取り込むため（設計書 7 章「図の範囲」）。
fn clipped_elements(
    ctx: &PageCtx<'_>,
    ci: usize,
    elems: &[Elem],
    used: &[bool],
    dir: Direction,
) -> Vec<(usize, Rect)> {
    let Some(clip) = ctx.clip_box(ci, dir) else {
        return Vec::new();
    };
    collect_elements(ctx, ci, elems, used, dir)
        .into_iter()
        .filter_map(|k| {
            let e = elems.get(k)?;
            clip_rect(&e.rect, &clip).map(|r| (k, r))
        })
        .collect()
}

/// 外接矩形の左右と上と、キャプションとの間にある、隙間が本文のフォントサイズの 1.0 倍以内の行を足す。
/// 足すのは 2 回までで、2 回目は 1 回目に足した行まで含めた矩形との隙間で決める（設計書 7 章「図の範囲」）。
/// `range` は要素を探した縦の範囲（[`PageCtx::search_range`]）で、行の縦の中心がその中にあるものだけを足す。
/// キャプションの向こうと、最も近い仕切りの行の向こうへは広げない。
/// 横は、要素を切った矩形 `clip` の外（隣の段の行）にある行を足さない。
fn add_label_fragments(
    ctx: &PageCtx<'_>,
    cap: &Caption,
    union: Rect,
    range: (Coord, Coord),
    clip: &Rect,
    body_size: Coord,
) -> Rect {
    let limit = thresholds::FIGURE_LABEL_GAP.of(body_size);
    let left = cap.span_left.min(union.x).max(clip.x);
    let right = cap.span_right.max(union.right()).min(clip.right());
    let mut rect = union;
    let mut added = vec![false; ctx.lines.len()];
    for _ in 0..thresholds::FIGURE_LABEL_PASSES {
        let base = rect;
        for (k, info) in ctx.lines.iter().enumerate() {
            if info.barrier || info.caption.is_some() || added.get(k).copied().unwrap_or(true) {
                continue;
            }
            let b = info.line.bbox;
            if !in_range(center_x(&b), left, right) {
                continue;
            }
            let cy = center_y(&b);
            if cy > range.0 && cy < range.1 && rect_gap(&b, &base) <= limit {
                rect = rect.union(&b);
                if let Some(a) = added.get_mut(k) {
                    *a = true;
                }
            }
        }
    }
    rect
}

/// 描く画素数を元の画素数で頭打ちにする図なら、元の画素数を返す（設計書 7 章「描く画素数」）。
pub(crate) fn pixel_cap(
    input: &Input,
    page: usize,
    rect: &Rect,
    body_size: Coord,
) -> Option<(i32, i32)> {
    let info = input.pages.get(page)?;
    let images: Vec<_> = input
        .images
        .get(info.images.range())?
        .iter()
        .filter(|i| overlaps(&i.rect, rect))
        .collect();
    let [image] = images.as_slice() else {
        return None;
    };
    let has_rule = input
        .rules
        .get(info.rules.range())?
        .iter()
        .any(|r| overlaps(&r.rect, rect));
    let has_path = input
        .paths
        .get(info.paths.range())?
        .iter()
        .any(|p| overlaps(&p.rect, rect));
    let has_glyph = input
        .glyphs
        .get(info.glyphs.range())?
        .iter()
        .any(|g| glyph_in(&g.rect(), rect));
    if has_rule || has_path || has_glyph {
        return None;
    }
    let tol = thresholds::IMAGE_FIT_TOLERANCE.of(body_size);
    let diffs = [
        i64::from(image.rect.x) - i64::from(rect.x),
        i64::from(image.rect.y) - i64::from(rect.y),
        i64::from(rect.right()) - i64::from(image.rect.right()),
        i64::from(rect.bottom()) - i64::from(image.rect.bottom()),
    ];
    if diffs.iter().any(|d| d.abs() > tol) || image.pixel_width <= 0 || image.pixel_height <= 0 {
        return None;
    }
    Some((image.pixel_width, image.pixel_height))
}

// --- 矩形の計算 ---

pub(crate) fn center_x(r: &Rect) -> Coord {
    r.x.saturating_add(r.w / 2)
}

pub(crate) fn center_y(r: &Rect) -> Coord {
    r.y.saturating_add(r.h / 2)
}

pub(crate) fn in_range(v: Coord, lo: Coord, hi: Coord) -> bool {
    v >= lo && v <= hi
}

/// `a` の中心が `b` の中（端を含む）にあるか。
pub(crate) fn center_in(a: &Rect, b: &Rect) -> bool {
    b.contains_point(center_x(a), center_y(a))
}

/// 字形の外接矩形の中心が範囲の中にあるか（範囲の中の字形の定義）。
pub(crate) fn glyph_in(glyph: &Rect, region: &Rect) -> bool {
    center_in(glyph, region)
}

/// 2 つの矩形が面積をもって重なるか。
pub(crate) fn overlaps(a: &Rect, b: &Rect) -> bool {
    a.x < b.right() && b.x < a.right() && a.y < b.bottom() && b.y < a.bottom()
}

/// 2 つの矩形の隙間（横と縦の隙間の大きいほう。重なれば 0）。
fn rect_gap(a: &Rect, b: &Rect) -> i64 {
    let dx = (i64::from(b.x) - i64::from(a.right()))
        .max(i64::from(a.x) - i64::from(b.right()))
        .max(0);
    let dy = (i64::from(b.y) - i64::from(a.bottom()))
        .max(i64::from(a.y) - i64::from(b.bottom()))
        .max(0);
    dx.max(dy)
}

/// `i64` の座標を `Coord` に収める（範囲の外なら端の値にする）。
fn clip_coord(v: i64) -> Coord {
    Coord::try_from(v).unwrap_or(if v < 0 { Coord::MIN } else { Coord::MAX })
}

/// 矩形 `r` を矩形 `clip` に切る。重ならなければ `None`。
/// 幅か高さのある矩形は、その向きに幅か高さをもって重なるときだけ重なるとする（辺で接するだけの要素を合わせないため）。
fn clip_rect(r: &Rect, clip: &Rect) -> Option<Rect> {
    let x = r.x.max(clip.x);
    let x_end = r.right().min(clip.right());
    let y = r.y.max(clip.y);
    let y_end = r.bottom().min(clip.bottom());
    let apart = |start: Coord, end: Coord, size: Coord| start > end || (start == end && size > 0);
    if apart(x, x_end, r.w) || apart(y, y_end, r.h) {
        return None;
    }
    Some(Rect {
        x,
        y,
        w: x_end - x,
        h: y_end - y,
    })
}

/// 矩形の列を覆う最小の矩形。列が空なら `None`。
pub(crate) fn union_of(mut rects: impl Iterator<Item = Rect>) -> Option<Rect> {
    let first = rects.next()?;
    Some(rects.fold(first, |acc, r| acc.union(&r)))
}

#[cfg(test)]
pub(crate) mod test_page;

#[cfg(test)]
mod tests;
