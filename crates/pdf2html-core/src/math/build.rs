//! 1 つの数式の字形と Rule を箱（[`Tree`]）に組み上げる（設計書 7 章「TeX の組み立て」の 0〜10）。
//!
//! 分子、分母、添字、根号の中身には、再帰の呼び出しではなく、明示的なスタック（[`Job`] の列）で同じ手順を当てる。
//! 細工した PDF の深い入れ子で、スタックをあふれさせないため（docs/dev/security.md「読み込む PDF の中身」）。
//! 証明の対象ではないので、普通の safe Rust で書く（設計書 4 章「コアの書き方」、15 章 U14）。
//! 書き出しと検査は [`crate::math::tex`] が行う。

use crate::limits;
use crate::math::MathError;
use crate::math::detect::{self, G};
use crate::math::symbols::{self, DelimSize, FontKind, Sym};
use crate::math::tex::{self, Delim, Node, Tree};
use crate::thresholds;
use crate::types::{Coord, Input, MathSpan, Rect};
use std::collections::BTreeSet;

/// 箱に組む前の要素。
#[derive(Clone, Copy, Debug)]
enum Kind {
    /// 字形（[`Builder::glyphs`] の中の位置）。
    Glyph(usize),
    /// Rule。
    Rule,
    /// 組み上げた箱（[`Tree::nodes`] の中の位置）。
    Boxed(usize),
}

#[derive(Clone, Copy, Debug)]
struct Item {
    kind: Kind,
    rect: Rect,
    /// ベースライン。CMEX の字形は、字形の y がフォントの決まりで本文のベースラインからずれるので、下端を使う。
    baseline: Coord,
    size: Coord,
    /// 添字の基準にしない箱（すでに添字か上下の添字を持つもの）。二重の添字を作らないため。
    closed: bool,
}

impl Item {
    fn center_x(&self) -> Coord {
        detect::mid(self.rect.x, self.rect.right())
    }
}

/// スタックに積む仕事：要素の列を 1 つの箱に組み、`target` の位置に入れる。
struct Job {
    items: Vec<Item>,
    target: usize,
    depth: usize,
    /// 数式の全体か（別行数式で複数の行に分けるのは全体だけ）。
    top: bool,
    /// `aligned` の行か（最初の関係の記号の前に `&` を入れる）。
    align: bool,
}

struct Builder<'a> {
    glyphs: Vec<G<'a>>,
    /// 等幅のフォントの字形の番号（`Input::glyphs` の中の位置）。
    mono: BTreeSet<usize>,
    /// 部品を積んだ縦線の区切り（[`merge_bar_stacks`]）の、`glyphs` の中の位置と区切り（種類、左か）。
    bars: Vec<(usize, Delim, bool)>,
    rules: Vec<Rect>,
    tree: Tree,
    body: Coord,
    display: bool,
    stack: Vec<Job>,
}

/// 1 つの数式の字形と Rule から箱の木を組む。
pub(crate) fn build(
    input: &Input,
    span: &MathSpan,
    display: bool,
    body: Coord,
) -> Result<Tree, MathError> {
    // Rule も字形と同じく組み立ての手間を増やすので、合わせて上限で数える（設計書 6 章「上限」）。
    if span.glyphs.len().saturating_add(span.rules.len()) > limits::MAX_MATH_GLYPHS {
        return Err(MathError::TooManyGlyphs);
    }
    let glyphs: Vec<G<'_>> = span
        .glyphs
        .iter()
        .filter_map(|&id| detect::glyph(input, id))
        .filter(|g| !g.is_space() && !g.text.is_empty())
        .collect();
    let (glyphs, bars) = merge_bar_stacks(merge_brace_stacks(glyphs, body), body);
    let rules: Vec<Rect> = span
        .rules
        .iter()
        .filter_map(|&r| input.rules.get(r).map(|rule| rule.rect))
        .collect();
    let body = if body > 0 {
        body
    } else {
        10 * crate::types::PT
    };
    let mono: BTreeSet<usize> = glyphs
        .iter()
        .filter(|g| {
            input
                .glyph_font(g.id)
                .is_some_and(|f| crate::authors::mono_font(&f.name))
        })
        .map(|g| g.id)
        .collect();
    let mut b = Builder {
        glyphs,
        mono,
        bars,
        rules,
        tree: Tree {
            nodes: vec![Node::Empty],
            root: 0,
        },
        body,
        display,
        stack: Vec::new(),
    };
    b.check_delimiter_stacks()?;
    let mut items = Vec::new();
    for k in 0..b.glyphs.len() {
        items.push(b.glyph_item(k));
    }
    for r in &b.rules {
        items.push(Item {
            kind: Kind::Rule,
            rect: *r,
            baseline: r.y,
            size: 0,
            closed: false,
        });
    }
    if items.is_empty() {
        return Err(MathError::Unsupported);
    }
    b.stack.push(Job {
        items,
        target: 0,
        depth: 0,
        top: true,
        align: false,
    });
    while let Some(job) = b.stack.pop() {
        if job.depth > limits::MAX_MATH_DEPTH {
            return Err(MathError::TooDeep);
        }
        b.process(job)?;
    }
    left_align_rows_without_relation(&mut b.tree);
    if !display {
        keep_leading_binary_space(&mut b);
        wrap_script_only_inline(&mut b, span);
    }
    // 仕事の深さは仕事を積んだ時点の値で、あとで同じ仕事の中で箱をさらに箱で包む（根号の中の根号、
    // アクセントの付いた箱の添字など）と増えない。そこで、組み上げた木の深さを数え直して上限と比べる。
    if tree_depth(&b.tree) > limits::MAX_MATH_DEPTH {
        return Err(MathError::TooDeep);
    }
    Ok(b.tree)
}

/// インライン数式の先頭の字形が演算の記号（`+`、`-`、`−`、`×`、`·`、`±`）で、次の字形との隙間がフォントサイズの 0.15 倍を
/// 超えれば（演算の記号の空白があれば）、先頭に空の要素（`{}`）を置く。KaTeX は数式の先頭の演算の記号を単項の記号として
/// 空白を入れずに描き、`input length $+ 50$` の `+ 50` が `+50` と詰まったため（Attention の 6.1 節、2026-12-07）。
fn keep_leading_binary_space(b: &mut Builder<'_>) {
    let mut gs: Vec<&G<'_>> = b.glyphs.iter().collect();
    gs.sort_by_key(|g| (g.x, g.id));
    let (Some(first), Some(second)) = (gs.first(), gs.get(1)) else {
        return;
    };
    let binary = first
        .ch
        .is_some_and(|c| matches!(c, '+' | '-' | '−' | '×' | '·' | '±'));
    let gap = i64::from(second.x) - i64::from(first.right);
    if !binary || gap <= thresholds::SPACE_GAP.of(first.size) {
        return;
    }
    let root = b.tree.root;
    let empty = b.alloc(Node::Empty);
    if let Some(Node::Row(children)) = b.tree.nodes.get_mut(root) {
        children.insert(0, empty);
    }
}

/// インライン数式の字形がすべて、行の基準のベースライン（`span.baseline_from_bottom`）に対して同じ側の添字の位置にあれば、
/// 数式の全体を空の基準の添字（`{}_{2}`）にする。本文の語の右下の添字（`tCO$_2$eq` の 2）だけの数式が、
/// 本文の大きさの `2` として描かれたため（LLaMA の 6 章、2026-12-07）。
fn wrap_script_only_inline(b: &mut Builder<'_>, span: &MathSpan) {
    // 範囲の決まっていない数式（範囲の高さが 0）では、行の基準のベースラインが分からないので当てない。
    if span.rect.h <= 0 {
        return;
    }
    let line_base = span.rect.bottom().saturating_sub(span.baseline_from_bottom);
    let mut side: Option<bool> = None;
    for g in &b.glyphs {
        match detect::script_position(g, line_base, b.body) {
            Some(s) if side.is_none_or(|v| v == s) => side = Some(s),
            _ => return,
        }
    }
    let Some(up) = side else { return };
    let base = b.alloc(Node::Empty);
    let root = b.tree.root;
    let node = if up {
        Node::Scripts(base, None, Some(root))
    } else {
        Node::Scripts(base, Some(root), None)
    };
    b.tree.root = b.alloc(node);
}

/// 「TeX の組み立て」の 2 の但し書き：`aligned` の行のどれかに関係の記号がなければ（`&` がなければ）、
/// どの行も `&` を行の先頭に置き、左端でそろえる。
/// 関係の記号のない行は `&` の左の右揃えの列にすべて入り、1 行目の `\nabla L =` が 2 行目の右端の先に描かれたため
/// （DPO の 4 章の勾配の式、2026-12-07）。
fn left_align_rows_without_relation(tree: &mut Tree) {
    let aligned: Vec<Vec<usize>> = tree
        .nodes
        .iter()
        .filter_map(|n| match n {
            Node::Aligned(rows) => Some(rows.clone()),
            _ => None,
        })
        .collect();
    for rows in aligned {
        let has_mark = |id: usize, tree: &Tree| match tree.nodes.get(id) {
            Some(Node::Row(children)) => children
                .iter()
                .any(|&c| matches!(tree.nodes.get(c), Some(Node::AlignMark))),
            _ => false,
        };
        if rows.iter().all(|&r| has_mark(r, tree)) {
            continue;
        }
        for &r in &rows {
            let Some(Node::Row(children)) = tree.nodes.get(r) else {
                continue;
            };
            let mut kept: Vec<usize> = children
                .iter()
                .copied()
                .filter(|&c| !matches!(tree.nodes.get(c), Some(Node::AlignMark)))
                .collect();
            tree.nodes.push(Node::AlignMark);
            kept.insert(0, tree.nodes.len() - 1);
            if let Some(slot) = tree.nodes.get_mut(r) {
                *slot = Node::Row(kept);
            }
        }
    }
}

/// 箱の木の深さ（根から葉までの道で、[`Node::Row`] を除いた箱の数の最大）。
/// [`Node::Row`] を数えないのは、行は書き出す TeX の入れ子を増やさないため。
/// 再帰せず、明示的なスタックで数える。同じ箱を 2 回以上訪れたら（輪があれば）`usize::MAX` を返す。
fn tree_depth(tree: &Tree) -> usize {
    let mut max = 0usize;
    let mut visits = 0usize;
    let mut stack: Vec<(usize, usize)> = vec![(tree.root, 0)];
    while let Some((id, d)) = stack.pop() {
        visits += 1;
        if visits > tree.nodes.len() {
            return usize::MAX;
        }
        let Some(node) = tree.nodes.get(id) else {
            continue;
        };
        let here = if matches!(node, Node::Row(_)) {
            d
        } else {
            d + 1
        };
        max = max.max(here);
        match node {
            Node::Row(children) | Node::Aligned(children) | Node::Cases(children) => {
                stack.extend(children.iter().map(|&c| (c, here)));
            }
            Node::Group(_, c) | Node::LeftRight(_, c, _) => stack.push((*c, here)),
            Node::Frac(a, c) | Node::Root(a, c) | Node::Overset(a, c) => {
                stack.push((*a, here));
                stack.push((*c, here));
            }
            Node::Scripts(base, sub, sup) => {
                stack.push((*base, here));
                stack.extend(sub.iter().chain(sup.iter()).map(|&c| (c, here)));
            }
            Node::Empty
            | Node::Char(_)
            | Node::Cmd(_)
            | Node::Escaped(_)
            | Node::Text(_)
            | Node::Mono(_)
            | Node::Sized(..)
            | Node::AlignMark => {}
        }
    }
    max
}

fn vertical_gap(a: &Rect, b: &Rect) -> i64 {
    if a.bottom() <= b.y {
        i64::from(b.y) - i64::from(a.bottom())
    } else if b.bottom() <= a.y {
        i64::from(a.y) - i64::from(b.bottom())
    } else {
        0
    }
}

fn union_all(items: &[Item]) -> Option<Rect> {
    let mut r: Option<Rect> = None;
    for it in items {
        r = Some(r.map_or(it.rect, |b| b.union(&it.rect)));
    }
    r
}

impl<'a> Builder<'a> {
    fn of(&self, ratio: thresholds::Ratio, v: Coord) -> Coord {
        Coord::try_from(ratio.of(v)).unwrap_or(Coord::MAX)
    }

    fn glyph_item(&self, k: usize) -> Item {
        let Some(g) = self.glyphs.get(k) else {
            return Item {
                kind: Kind::Glyph(k),
                rect: Rect::default(),
                baseline: 0,
                size: 0,
                closed: false,
            };
        };
        Item {
            kind: Kind::Glyph(k),
            rect: g.rect(),
            baseline: if g.kind == FontKind::LargeSymbol {
                g.bottom
            } else {
                g.y
            },
            size: g.size,
            closed: false,
        }
    }

    fn sym(&self, it: &Item) -> Option<Sym> {
        match it.kind {
            Kind::Glyph(k) => {
                if let Some(&(_, d, left)) = self.bars.iter().find(|(i, _, _)| *i == k) {
                    return Some(Sym::Delim(d, left, DelimSize::Big2));
                }
                self.glyphs.get(k).map(|g| symbols::lookup(g.kind, g.text))
            }
            _ => None,
        }
    }

    fn glyph_of(&self, it: &Item) -> Option<&G<'a>> {
        match it.kind {
            Kind::Glyph(k) => self.glyphs.get(k),
            _ => None,
        }
    }

    fn alloc(&mut self, node: Node) -> usize {
        self.tree.nodes.push(node);
        self.tree.nodes.len() - 1
    }

    fn set(&mut self, id: usize, node: Node) {
        if let Some(slot) = self.tree.nodes.get_mut(id) {
            *slot = node;
        }
    }

    fn cmd(&mut self, name: &[u8]) -> Result<usize, MathError> {
        let idx = tex::command_index(name).ok_or(MathError::Unsupported)?;
        Ok(self.alloc(Node::Cmd(idx)))
    }

    /// 要素の列を子の箱にする仕事を積み、その箱の位置を返す。
    fn child(&mut self, items: Vec<Item>, depth: usize) -> usize {
        let id = self.alloc(Node::Empty);
        if !items.is_empty() {
            self.stack.push(Job {
                items,
                target: id,
                depth: depth + 1,
                top: false,
                align: false,
            });
        }
        id
    }

    /// 組み上げた箱を要素にする。ベースラインとフォントサイズは、中の字形から決める。
    fn boxed(&self, id: usize, parts: &[Item], baseline: Option<Coord>, closed: bool) -> Item {
        let rect = union_all(parts).unwrap_or_default();
        let size = parts.iter().map(|p| p.size).max().unwrap_or(self.body);
        let gs: Vec<G<'a>> = parts
            .iter()
            .filter_map(|p| self.glyph_of(p).copied())
            .collect();
        let base = baseline
            .or_else(|| detect::reference_baseline(&gs).map(|(y, _)| y))
            .or_else(|| parts.iter().map(|p| p.baseline).max())
            .unwrap_or(rect.bottom());
        Item {
            kind: Kind::Boxed(id),
            rect,
            baseline: base,
            size,
            closed,
        }
    }

    /// 「TeX の組み立て」の 0（区切りの部品）：x の範囲がほぼ同じで縦に積まれた CMEX の字形。
    /// 部品の文字の組は確かめておらず（U3 の続き）、補正表にないので、その数式の組み立てを打ち切る（ADR-0004）。
    fn check_delimiter_stacks(&self) -> Result<(), MathError> {
        let dx = thresholds::DELIM_STACK_DX.of(self.body);
        let dy = thresholds::DELIM_STACK_DY.of(self.body);
        let cmex: Vec<&G<'a>> = self
            .glyphs
            .iter()
            .filter(|g| g.kind == FontKind::LargeSymbol)
            .collect();
        for (i, a) in cmex.iter().enumerate() {
            for b in cmex.iter().skip(i + 1) {
                let ddx = (i64::from(a.x) - i64::from(b.x)).abs();
                let ddy = (i64::from(a.y) - i64::from(b.y)).abs();
                if ddx <= dx && ddy > 0 && ddy <= dy {
                    return Err(MathError::Unsupported);
                }
            }
        }
        Ok(())
    }

    fn process(&mut self, job: Job) -> Result<(), MathError> {
        let mut items = job.items;
        self.take_braces(&mut items, job.depth)?;
        self.take_roots(&mut items, job.depth)?;
        self.take_fractions(&mut items, job.depth);
        self.take_overlines(&mut items, job.depth);
        items.retain(|it| !matches!(it.kind, Kind::Rule));
        if items.is_empty() {
            self.set(job.target, Node::Empty);
            return Ok(());
        }
        if job.top && self.display {
            if self.take_cases(&items, job.target, job.depth)? {
                return Ok(());
            }
            let rows = self.split_rows(&items);
            if rows.len() > 1 {
                // 背の高い区切りと、ベースラインの違う 2 本以上の行があれば、行列か cases とみなす（「TeX の組み立て」の 2）。
                // ただし、文字コードから大きさの分かる CMEX の区切りは、cmex10 の字形の深さから縦の範囲を求め、
                // どの区切りの縦の範囲も 1 本の行の基準のベースラインにしかかからなければ、行ごとに組む。
                // 1 行目が `\nabla L =` だけで 2 行目に `\Big[ … \Big]` のある式が画像になったため（DPO の 4 章の勾配の式、2026-12-07）。
                let row_bases: Vec<Coord> = rows.iter().map(|r| self.reference(r).0).collect();
                let tall = items.iter().any(|it| {
                    if !matches!(self.sym(it), Some(Sym::Delim(..))) {
                        return false;
                    }
                    let Some(g) = self.glyph_of(it) else {
                        return true;
                    };
                    let Some(t) = symbols::cmex_delim_depth_tenths(g.text) else {
                        return true;
                    };
                    let top = i64::from(g.y) - i64::from(g.size) / 10;
                    let bottom = i64::from(g.y) + i64::from(g.size) * t / 10;
                    row_bases
                        .iter()
                        .filter(|&&y| i64::from(y) >= top && i64::from(y) <= bottom)
                        .count()
                        >= 2
                });
                if tall {
                    return Err(MathError::Unsupported);
                }
                let mut ids = Vec::with_capacity(rows.len());
                for row in rows {
                    let id = self.alloc(Node::Empty);
                    self.stack.push(Job {
                        items: row,
                        target: id,
                        depth: job.depth,
                        top: false,
                        align: true,
                    });
                    ids.push(id);
                }
                self.set(job.target, Node::Aligned(ids));
                return Ok(());
            }
        }
        self.process_row(items, job.target, job.depth, job.align)
    }

    /// 2 の但し書き（cases）：対になる右の区切りのない CMEX の左の `\{` の右の要素が、ベースラインの違う 2 本以上の行に
    /// 分かれるなら、`\begin{cases}` にする。各行は、本文のフォントサイズの 0.8 倍以上の横の隙間で 2 つの列に分ける。
    /// `\{` より左の要素は cases の前に、cases の右に続く要素（[`Builder::split_cases_tail`]）は後ろに置く。
    /// cases にしたら真を返す。
    fn take_cases(
        &mut self,
        items: &[Item],
        target: usize,
        depth: usize,
    ) -> Result<bool, MathError> {
        let brace = items.iter().position(|it| {
            matches!(self.sym(it), Some(Sym::Delim(Delim::Brace, true, _)))
                && self
                    .glyph_of(it)
                    .is_some_and(|g| g.kind == FontKind::LargeSymbol)
        });
        let Some(bi) = brace else { return Ok(false) };
        let Some(open) = items.get(bi).copied() else {
            return Ok(false);
        };
        let closed = items.iter().any(|it| {
            matches!(self.sym(it), Some(Sym::Delim(_, false, _))) && it.rect.x > open.rect.x
        });
        if closed {
            return Ok(false);
        }
        let mut head: Vec<Item> = Vec::new();
        let mut inside: Vec<Item> = Vec::new();
        for (j, it) in items.iter().enumerate() {
            if j == bi {
                continue;
            }
            if it.center_x() > open.rect.right() {
                inside.push(*it);
            } else {
                head.push(*it);
            }
        }
        let tail = self.split_cases_tail(&head, &mut inside);
        // 区切りの中の区切りは、行ごとの対を確かめていないので扱わない（失敗にする）。
        if inside
            .iter()
            .any(|it| matches!(self.sym(it), Some(Sym::Delim(..))))
        {
            return Err(MathError::Unsupported);
        }
        let rows = self.split_rows(&inside);
        if rows.len() < 2 {
            return Ok(false);
        }
        let gap = thresholds::CASES_COLUMN_GAP.of(self.body);
        let mut row_ids = Vec::with_capacity(rows.len());
        for mut row in rows {
            row.sort_by_key(|it| (it.rect.x, it.rect.y));
            // 列の境目：それまでの右端の最大から、次の要素の左端までが 0.8 倍以上離れた最初の位置。
            let mut split = row.len();
            let mut right: Option<Coord> = None;
            for (k, it) in row.iter().enumerate() {
                if let Some(r) = right
                    && i64::from(it.rect.x) - i64::from(r) >= gap
                {
                    split = k;
                    break;
                }
                right = Some(right.map_or(it.rect.right(), |r| r.max(it.rect.right())));
            }
            let second: Vec<Item> = row.split_off(split);
            let first_id = self.child(row, depth);
            let mut cells = vec![first_id];
            if !second.is_empty() {
                cells.push(self.alloc(Node::AlignMark));
                cells.push(self.child(second, depth));
            }
            row_ids.push(self.alloc(Node::Row(cells)));
        }
        let cases = self.alloc(Node::Cases(row_ids));
        let mut children = Vec::with_capacity(2);
        if !head.is_empty() {
            children.push(self.child(head, depth));
        }
        children.push(cases);
        if !tail.is_empty() {
            children.push(self.child(tail, depth));
        }
        self.set(target, Node::Row(children));
        Ok(true)
    }

    /// cases の波括弧より右の要素 `inside` から、cases の右に続く式の要素を外して返す。
    ///
    /// cases の右の式は、波括弧の左の要素 `head` と同じベースラインに並ぶ。行が偶数本の cases では、そのベースラインに行がない。
    /// そこで、そのベースラインにある、添字でない最も左の要素（字形か、分数などの箱）から右を、cases の右の式とする。
    /// 行が奇数本なら真ん中の行が波括弧のすぐ右から始まり、左に 2 本以上の行が残らないので、外さない
    /// （Nemotron-Cascade の 4.4.2 節の `r_i = \begin{cases}…\end{cases}, \text{therein } …`、2026-12-26）。
    fn split_cases_tail(&self, head: &[Item], inside: &mut Vec<Item>) -> Vec<Item> {
        if !head.iter().any(|it| self.glyph_of(it).is_some()) {
            return Vec::new();
        }
        let (base_y, base_size) = self.reference(head);
        let near = thresholds::SUPERSCRIPT_RAISE.of(base_size);
        // cmex10 の ∑ などは、行のベースラインより上から下へ伸びる字形なので、縦の範囲がベースラインにかかるかで見る。
        let on_base = |it: &Item| match (self.sym(it), self.glyph_of(it)) {
            (Some(Sym::LargeOp(_)), Some(g)) if g.kind == FontKind::LargeSymbol => {
                g.y <= base_y && base_y <= g.y.saturating_add(g.size)
            }
            _ => (i64::from(it.baseline) - i64::from(base_y)).abs() < near,
        };
        let cut = inside
            .iter()
            .filter(|it| {
                // 分数と根号の箱は、中の字形が小さくても行の先頭になる（`\frac{1}{2} & x = 0` の行）。
                (self.glyph_of(it).is_none() || !detect::smaller(it.size, base_size)) && on_base(it)
            })
            .map(|it| it.rect.x)
            .min();
        let Some(cut) = cut else { return Vec::new() };
        let (left, right): (Vec<Item>, Vec<Item>) =
            inside.iter().partition(|it| it.center_x() < cut);
        // 外すのは、cases の 2 本以上の行がどれも切れ目の左に収まり、右が 1 本の行のときだけにする。
        // 右に別の行が残るなら、切れ目は cases の中（真ん中の行の途中）にある（PR #101 のレビュー、2026-12-26）。
        let left_ends = left
            .iter()
            .all(|it| i64::from(it.rect.right()) <= i64::from(cut) + near);
        // 右の基準のベースラインも確かめる。2 行目の途中の大きな ∑ は、`f =` の高さにもかかって切れ目に選ばれるため。
        let right_on_base = (i64::from(self.reference(&right).0) - i64::from(base_y)).abs() < near;
        if !right_on_base
            || self.split_rows(&left).len() < 2
            || self.split_rows(&right).len() > 1
            || !left_ends
        {
            return Vec::new();
        }
        *inside = left;
        right
    }

    /// 3 の前（横に置いた波括弧）：CMEX の部品の並び（[`detect::brace_spans`]）を `\underbrace{…}_{…}` か
    /// `\overbrace{…}^{…}` にする。中身は波括弧の横の範囲に中央があり、波括弧の上（`\overbrace` なら下）にある要素を、
    /// 波括弧の近くから縦の隙間が本文のフォントサイズの 0.5 倍以内で続けてたどったもの。説明の文字は、波括弧の下（上）の
    /// 本文のフォントサイズ以内にある要素を、横の隙間が 0.5 倍以内の固まりに分け、中央が波括弧の横の範囲にある固まりとする。
    /// 部品の文字（`|`、`{`、`z`、`}`）を区切りや大きな記号として引く前に当てる。
    fn take_braces(&mut self, items: &mut Vec<Item>, depth: usize) -> Result<(), MathError> {
        let pad = thresholds::FRACTION_RULE_PAD.of(self.body);
        let stack_gap = thresholds::FRACTION_STACK_GAP.of(self.body);
        let reach = thresholds::LARGE_OPERATOR_GAP.of(self.body);
        let neighbor = thresholds::MATH_NEIGHBOR_GAP.of(self.body);
        loop {
            // 要素の中の字形だけを並べ、その位置から要素の位置へ戻す。
            let glyph_items: Vec<usize> = (0..items.len())
                .filter(|&j| {
                    items
                        .get(j)
                        .is_some_and(|it| matches!(it.kind, Kind::Glyph(_)))
                })
                .collect();
            let gs: Vec<G<'a>> = glyph_items
                .iter()
                .filter_map(|&j| items.get(j).and_then(|it| self.glyph_of(it).copied()))
                .collect();
            if gs.len() != glyph_items.len() {
                return Err(MathError::Unsupported);
            }
            let Some(brace) = detect::brace_spans(&gs, self.body).into_iter().next() else {
                return Ok(());
            };
            let pieces: Vec<usize> = brace
                .pieces
                .iter()
                .filter_map(|&k| glyph_items.get(k).copied())
                .collect();
            let x0 = i64::from(brace.x0) - pad;
            let x1 = i64::from(brace.x1) + pad;
            let by = i64::from(brace.y);
            let in_span = |c: i64| c >= x0 && c <= x1;
            // 中身の候補：波括弧の横の範囲に中央があり、ベースラインが波括弧の側（下の波括弧なら上）にある要素。
            let body_side = |it: &Item| {
                if brace.under {
                    i64::from(it.baseline) < by
                } else {
                    i64::from(it.baseline) > by
                }
            };
            let candidates: Vec<usize> = (0..items.len())
                .filter(|j| !pieces.contains(j))
                .filter(|&j| {
                    items.get(j).is_some_and(|it| {
                        in_span(i64::from(it.center_x()))
                            && body_side(it)
                            && !self.is_brace_piece(it)
                    })
                })
                .collect();
            // 波括弧に最も近い要素から、縦の隙間が 0.5 倍以内の要素を続けてたどる。
            let distance = |it: &Item| {
                if brace.under {
                    by - i64::from(it.rect.bottom())
                } else {
                    i64::from(it.rect.y) - by
                }
            };
            let mut chosen: Vec<usize> = Vec::new();
            if let Some(&nearest) = candidates
                .iter()
                .min_by_key(|&&j| items.get(j).map_or(i64::MAX, |it| distance(it).max(0)))
            {
                chosen.push(nearest);
                let mut queue = vec![nearest];
                while let Some(c) = queue.pop() {
                    let Some(cr) = items.get(c).map(|it| it.rect) else {
                        continue;
                    };
                    for &j in &candidates {
                        if chosen.contains(&j) {
                            continue;
                        }
                        if items
                            .get(j)
                            .is_some_and(|it| vertical_gap(&it.rect, &cr) <= stack_gap)
                        {
                            chosen.push(j);
                            queue.push(j);
                        }
                    }
                }
            }
            if chosen.is_empty() {
                return Err(MathError::Unsupported);
            }
            // 説明の文字の候補：ベースラインが波括弧の反対の側にあり、波括弧から本文のフォントサイズ以内の要素。
            let mut notes: Vec<usize> = (0..items.len())
                .filter(|j| !pieces.contains(j) && !chosen.contains(j))
                .filter(|&j| {
                    items.get(j).is_some_and(|it| {
                        let d = if brace.under {
                            i64::from(it.baseline) - by
                        } else {
                            by - i64::from(it.baseline)
                        };
                        d > 0 && d <= reach && !self.is_brace_piece(it)
                    })
                })
                .collect();
            notes.sort_by_key(|&j| items.get(j).map_or(0, |it| it.rect.x));
            // 横の隙間で固まりに分け、中央が波括弧の横の範囲にある固まりだけを残す。
            let mut note: Vec<usize> = Vec::new();
            let mut cluster: Vec<usize> = Vec::new();
            let mut right: Option<i64> = None;
            let flush = |cluster: &mut Vec<usize>, note: &mut Vec<usize>, items: &[Item]| {
                let l = cluster
                    .iter()
                    .filter_map(|&j| items.get(j))
                    .map(|it| it.rect.x)
                    .min();
                let r = cluster
                    .iter()
                    .filter_map(|&j| items.get(j))
                    .map(|it| it.rect.right())
                    .max();
                if let (Some(l), Some(r)) = (l, r)
                    && in_span(i64::from(detect::mid(l, r)))
                {
                    note.append(cluster);
                }
                cluster.clear();
            };
            for &j in &notes {
                let Some(it) = items.get(j) else { continue };
                if right.is_some_and(|r| i64::from(it.rect.x) - r > neighbor) {
                    flush(&mut cluster, &mut note, items);
                }
                cluster.push(j);
                right = Some(right.map_or(i64::from(it.rect.right()), |r| {
                    r.max(i64::from(it.rect.right()))
                }));
            }
            flush(&mut cluster, &mut note, items);
            // 説明の文字の添字（`f(r_\phi, \pi_\text{ref})` の φ と ref）は、波括弧から本文のフォントサイズより離れることがあるので、
            // 選んだ説明の文字と縦の隙間が 0.5 倍以内、横の隙間が 0.5 倍以内の、本文より小さい要素を続けて足す（DPO の式 (10)、2026-12-07）。
            let mut changed = !note.is_empty();
            while changed {
                changed = false;
                for j in 0..items.len() {
                    if pieces.contains(&j) || chosen.contains(&j) || note.contains(&j) {
                        continue;
                    }
                    let Some(it) = items.get(j) else { continue };
                    let far_side = if brace.under {
                        i64::from(it.baseline) > by
                    } else {
                        i64::from(it.baseline) < by
                    };
                    if !far_side || !detect::smaller(it.size, self.body) || self.is_brace_piece(it)
                    {
                        continue;
                    }
                    let near_note = note.iter().filter_map(|&k| items.get(k)).any(|n| {
                        let hgap = (i64::from(it.rect.x) - i64::from(n.rect.right()))
                            .max(i64::from(n.rect.x) - i64::from(it.rect.right()));
                        hgap <= neighbor && vertical_gap(&it.rect, &n.rect) <= stack_gap
                    });
                    if near_note {
                        note.push(j);
                        changed = true;
                    }
                }
            }

            let body_items: Vec<Item> = chosen
                .iter()
                .filter_map(|&j| items.get(j).copied())
                .collect();
            let note_items: Vec<Item> =
                note.iter().filter_map(|&j| items.get(j).copied()).collect();
            let mut parts = body_items.clone();
            parts.extend(note_items.iter().copied());
            parts.extend(pieces.iter().filter_map(|&j| items.get(j).copied()));
            let base = {
                let gs: Vec<G<'a>> = body_items
                    .iter()
                    .filter_map(|p| self.glyph_of(p).copied())
                    .collect();
                detect::reference_baseline(&gs).map(|(y, _)| y)
            };
            let size = body_items.iter().map(|x| x.size).max().unwrap_or(self.body);
            let body_id = self.child(body_items, depth);
            let cmd = tex::command_index(if brace.under {
                b"underbrace"
            } else {
                b"overbrace"
            })
            .ok_or(MathError::Unsupported)?;
            let group = self.alloc(Node::Group(cmd, body_id));
            let id = if note_items.is_empty() {
                group
            } else {
                let note_id = self.child(note_items, depth);
                if brace.under {
                    self.alloc(Node::Scripts(group, Some(note_id), None))
                } else {
                    self.alloc(Node::Scripts(group, None, Some(note_id)))
                }
            };
            let mut boxed = self.boxed(id, &parts, base, true);
            boxed.size = size;
            let mut rest: Vec<Item> = Vec::with_capacity(items.len());
            for (j, x) in items.iter().enumerate() {
                if !pieces.contains(&j) && !chosen.contains(&j) && !note.contains(&j) {
                    rest.push(*x);
                }
            }
            rest.push(boxed);
            *items = rest;
        }
    }

    /// 縦線 `items[k]` を含む、隙間なく続く縦線の列の左右の要素との横の隙間が、どちらも縦線のフォントサイズの 0.15 倍を
    /// 超えるか（両隣があるときだけ）。`\mid\mid`（KL の `||`）は、関係の記号どうしの間に空白が入らず、外側だけが空くため。
    fn spaced(&self, items: &[Item], k: usize) -> bool {
        let Some(it) = items.get(k) else {
            return false;
        };
        let gap = thresholds::SPACE_GAP.of(it.size);
        let bar = |j: usize| {
            items.get(j).is_some_and(|x| {
                self.glyph_of(x)
                    .is_some_and(|g| g.ch == Some('|') && g.kind != FontKind::LargeSymbol)
            })
        };
        let touching = |a: usize, b: usize| match (items.get(a), items.get(b)) {
            (Some(x), Some(y)) => i64::from(y.rect.x) - i64::from(x.rect.right()) <= gap,
            _ => false,
        };
        let mut first = k;
        while first > 0 && bar(first - 1) && touching(first - 1, first) {
            first -= 1;
        }
        let mut last = k;
        while bar(last + 1) && touching(last, last + 1) {
            last += 1;
        }
        let (Some(prev), Some(a), Some(b), Some(next)) = (
            first.checked_sub(1).and_then(|p| items.get(p)),
            items.get(first),
            items.get(last),
            items.get(last + 1),
        ) else {
            return false;
        };
        i64::from(a.rect.x) - i64::from(prev.rect.right()) > gap
            && i64::from(next.rect.x) - i64::from(b.rect.right()) > gap
    }

    /// 区切りの外側（左の区切りなら直前、右の区切りなら直後）の要素との間に、
    /// 本文のフォントサイズの 0.15 倍を超える隙間があるか（設計書 7 章「TeX の組み立て」の 9）。
    /// 隣の要素がなければ隙間はないとする。
    fn outer_gap(&self, items: &[Item], k: usize, left: bool) -> bool {
        let Some(it) = items.get(k) else {
            return false;
        };
        let gap = thresholds::SPACE_GAP.of(it.size);
        if left {
            k.checked_sub(1)
                .and_then(|p| items.get(p))
                .is_some_and(|p| i64::from(it.rect.x) - i64::from(p.rect.right()) > gap)
        } else {
            items
                .get(k + 1)
                .is_some_and(|n| i64::from(n.rect.x) - i64::from(it.rect.right()) > gap)
        }
    }

    /// 区切りの外側の隣が、TeX の Open と Close の原子と Inner の原子とで空白の変わる種類なら、隙間の有無を返す。
    /// TeX の原子の間の空白の表で、左の区切りの前の Ord、Op、Close と、右の区切りの後の Ord、Open、Punct は、
    /// Inner の原子に対してだけ細い空白が入る。関係と演算の記号は、どちらでも同じ空白が入るので見分けに使わない。
    fn outer_side(&self, entries: &[Entry], i: usize) -> Side {
        let Some(Entry::Delim(_, left, _, _, gap)) = entries.get(i) else {
            return Side::Neutral;
        };
        let neighbor = if *left {
            i.checked_sub(1).and_then(|p| entries.get(p))
        } else {
            entries.get(i + 1)
        };
        let differs = match neighbor {
            None => false,
            Some(Entry::Delim(_, open, _, _, _)) => *open != *left,
            Some(Entry::Node(id)) => {
                let class = tex::node_class(&self.tree, *id);
                let punct = matches!(self.tree.nodes.get(*id), Some(Node::Char(b',' | b';')));
                if class != tex::CLASS_ORD {
                    false
                } else if *left {
                    !punct
                } else {
                    !self.is_op_node(*id)
                }
            }
        };
        match (differs, *gap) {
            (false, _) => Side::Neutral,
            (true, true) => Side::Spaced,
            (true, false) => Side::Tight,
        }
    }

    /// 演算子の名前（`\log` など）か大きな演算子（`\sum` など）の箱か。添字を付けたものも含む。
    fn is_op_node(&self, id: usize) -> bool {
        let op_cmd = |c: u16| {
            tex::command_name(c)
                .is_some_and(|n| symbols::is_operator_name(n) || symbols::is_large_op_name(n))
        };
        match self.tree.nodes.get(id) {
            Some(Node::Cmd(c)) => op_cmd(*c),
            Some(Node::Scripts(base, _, _)) => {
                matches!(self.tree.nodes.get(*base), Some(Node::Cmd(c)) if op_cmd(*c))
            }
            _ => false,
        }
    }

    /// 横に置いた波括弧の部品になりうる CMEX の字形か。
    fn is_brace_piece(&self, it: &Item) -> bool {
        self.glyph_of(it).is_some_and(|g| {
            g.kind == FontKind::LargeSymbol
                && g.ch.is_some_and(|c| matches!(c, '|' | '{' | 'z' | '}'))
        })
    }

    /// 3. 根号：根号の字形の右上から始まる Rule の下の字形を中身にする。
    fn take_roots(&mut self, items: &mut Vec<Item>, depth: usize) -> Result<(), MathError> {
        let join = thresholds::ROOT_RULE_JOIN.of(self.body);
        let content_pad = thresholds::ROOT_CONTENT_PAD.of(self.body);
        let pad = thresholds::FRACTION_RULE_PAD.of(self.body);
        let mut k = 0;
        while k < items.len() {
            let Some(it) = items.get(k).copied() else {
                break;
            };
            let Some(g) = self.glyph_of(&it).copied() else {
                k += 1;
                continue;
            };
            if self.sym(&it) != Some(Sym::Radical) {
                k += 1;
                continue;
            }
            let rule = items.iter().position(|r| {
                matches!(r.kind, Kind::Rule)
                    && (i64::from(r.rect.x) - i64::from(g.right)).abs() <= join
                    && i64::from(r.rect.y) >= i64::from(g.top) - join
                    && i64::from(r.rect.y) <= i64::from(g.bottom) + join
            });
            let Some(ri) = rule else {
                k += 1;
                continue;
            };
            let Some(r) = items.get(ri).map(|x| x.rect) else {
                break;
            };
            // 中身の下端は、根号の Rule から根号の字形の高さ（と余裕）までにする。
            // pdf.js の字形の縦の範囲はフォント全体の値なので、根号の字形そのものの範囲では中身が外れる（実測、2026-12-04）。
            // CMEX の根号は字形の範囲が実際よりずっと小さいので、本文のフォントサイズの 3 倍まで見る。
            let height = if g.kind == FontKind::LargeSymbol {
                3 * i64::from(self.body)
            } else {
                i64::from(g.bottom) - i64::from(g.top)
            };
            let limit = i64::from(r.y) + height + content_pad;
            let mut body_items = Vec::new();
            let mut index_items = Vec::new();
            let mut rest = Vec::new();
            for (j, x) in items.iter().enumerate() {
                if j == k || j == ri {
                    continue;
                }
                let cy = i64::from(x.rect.y) + i64::from(x.rect.h) / 2;
                let cx = i64::from(x.center_x());
                if cx >= i64::from(r.x)
                    && cx <= i64::from(r.right()) + pad
                    && cy > i64::from(r.y)
                    && cy <= limit
                {
                    body_items.push(*x);
                } else if detect::smaller(x.size, g.size)
                    && cx >= i64::from(g.x) - pad
                    && cx <= i64::from(g.x) + (i64::from(g.right) - i64::from(g.x)) * 3 / 4
                    && i64::from(x.baseline) < i64::from(r.y) + height / 2
                    // 指数のベースラインは Rule の上端より下にある。上の行（aligned の前の行）の字形を指数にしないため。
                    && x.baseline > r.y
                    && !matches!(x.kind, Kind::Rule)
                {
                    index_items.push(*x);
                } else {
                    rest.push(*x);
                }
            }
            if body_items.is_empty() {
                k += 1;
                continue;
            }
            let mut parts = body_items.clone();
            parts.push(it);
            parts.extend(index_items.iter().copied());
            let body_baseline = {
                let gs: Vec<G<'a>> = body_items
                    .iter()
                    .filter_map(|p| self.glyph_of(p).copied())
                    .collect();
                detect::reference_baseline(&gs).map(|(y, _)| y)
            };
            let body_id = self.child(body_items, depth);
            let node = if index_items.is_empty() {
                let sqrt = tex::command_index(b"sqrt").ok_or(MathError::Unsupported)?;
                Node::Group(sqrt, body_id)
            } else {
                let index_id = self.child(index_items, depth);
                Node::Root(index_id, body_id)
            };
            let id = self.alloc(node);
            let mut boxed = self.boxed(id, &parts, body_baseline, false);
            boxed.rect = boxed.rect.union(&r);
            rest.push(boxed);
            *items = rest;
            k = 0;
        }
        Ok(())
    }

    /// 横線の上か下の、続けてたどれる要素（`up` が真なら上）。
    fn stack_side(&self, items: &[Item], skip: usize, r: &Rect, up: bool) -> Vec<usize> {
        let pad = thresholds::FRACTION_RULE_PAD.of(self.body);
        let stack_gap = thresholds::FRACTION_STACK_GAP.of(self.body);
        let candidates: Vec<usize> = (0..items.len())
            .filter(|&j| j != skip)
            .filter(|&j| {
                items.get(j).is_some_and(|x| {
                    let cx = i64::from(x.center_x());
                    let inside = cx >= i64::from(r.x) - pad && cx <= i64::from(r.right()) + pad;
                    let side = match x.kind {
                        Kind::Rule => {
                            if up {
                                x.rect.y < r.y
                            } else {
                                x.rect.y > r.y
                            }
                        }
                        _ => {
                            if up {
                                x.baseline < r.y
                            } else {
                                x.baseline > r.bottom()
                            }
                        }
                    };
                    inside && side
                })
            })
            .collect();
        let mut chosen: Vec<usize> = candidates
            .iter()
            .copied()
            .filter(|&j| {
                items.get(j).is_some_and(|x| {
                    let d = if up {
                        i64::from(r.y) - i64::from(x.rect.bottom())
                    } else {
                        i64::from(x.rect.y) - i64::from(r.bottom())
                    };
                    d <= stack_gap
                })
            })
            .collect();
        // 選んだ要素を 1 回ずつ取り出して、縦の隙間の狭い候補を足す（要素の数の 2 乗の手間で済む）。
        let mut picked = vec![false; items.len()];
        for &c in &chosen {
            if let Some(p) = picked.get_mut(c) {
                *p = true;
            }
        }
        let mut queue = chosen.clone();
        while let Some(c) = queue.pop() {
            let Some(y) = items.get(c) else { continue };
            for &j in &candidates {
                if picked.get(j).copied().unwrap_or(true) {
                    continue;
                }
                let Some(x) = items.get(j) else { continue };
                if vertical_gap(&x.rect, &y.rect) <= stack_gap {
                    if let Some(p) = picked.get_mut(j) {
                        *p = true;
                    }
                    chosen.push(j);
                    queue.push(j);
                }
            }
        }
        chosen
    }

    /// 4. 分数：横長の Rule を横幅の広いものから順に当てる。
    fn take_fractions(&mut self, items: &mut Vec<Item>, depth: usize) {
        loop {
            let mut order: Vec<usize> = (0..items.len())
                .filter(|&j| {
                    items
                        .get(j)
                        .is_some_and(|x| matches!(x.kind, Kind::Rule) && x.rect.w > x.rect.h)
                })
                .collect();
            order.sort_by_key(|&j| core::cmp::Reverse(items.get(j).map_or(0, |x| x.rect.w)));
            let mut made = false;
            for &ri in &order {
                let Some(rule) = items.get(ri).copied() else {
                    continue;
                };
                let above = self.stack_side(items, ri, &rule.rect, true);
                let below = self.stack_side(items, ri, &rule.rect, false);
                if above.is_empty() || below.is_empty() {
                    continue;
                }
                let num: Vec<Item> = above
                    .iter()
                    .filter_map(|&j| items.get(j).copied())
                    .collect();
                let den: Vec<Item> = below
                    .iter()
                    .filter_map(|&j| items.get(j).copied())
                    .collect();
                let mut parts = num.clone();
                parts.extend(den.iter().copied());
                parts.push(rule);
                let size = num
                    .iter()
                    .chain(den.iter())
                    .map(|x| x.size)
                    .max()
                    .unwrap_or(self.body);
                let num_id = self.child(num, depth);
                let den_id = self.child(den, depth);
                let id = self.alloc(Node::Frac(num_id, den_id));
                let axis = detect::mid(rule.rect.y, rule.rect.bottom())
                    .saturating_add(self.of(thresholds::FRACTION_AXIS, size));
                let mut boxed = self.boxed(id, &parts, Some(axis), false);
                boxed.size = size;
                let mut rest: Vec<Item> = Vec::with_capacity(items.len());
                for (j, x) in items.iter().enumerate() {
                    if j != ri && !above.contains(&j) && !below.contains(&j) {
                        rest.push(*x);
                    }
                }
                rest.push(boxed);
                *items = rest;
                made = true;
                break;
            }
            if !made {
                break;
            }
        }
    }

    /// 5. 上線：横長の Rule の真下にだけ字形があれば `\overline{…}` にする。
    fn take_overlines(&mut self, items: &mut Vec<Item>, depth: usize) {
        let stack_gap = thresholds::FRACTION_STACK_GAP.of(self.body);
        let pad = thresholds::FRACTION_RULE_PAD.of(self.body);
        loop {
            let mut made = false;
            for ri in 0..items.len() {
                let Some(rule) = items.get(ri).copied() else {
                    continue;
                };
                if !matches!(rule.kind, Kind::Rule) {
                    continue;
                }
                let r = rule.rect;
                let above = self.stack_side(items, ri, &r, true);
                if !above.is_empty() {
                    continue;
                }
                let below: Vec<usize> = (0..items.len())
                    .filter(|&j| j != ri)
                    .filter(|&j| {
                        items.get(j).is_some_and(|x| {
                            let cx = i64::from(x.center_x());
                            !matches!(x.kind, Kind::Rule)
                                && cx >= i64::from(r.x) - pad
                                && cx <= i64::from(r.right()) + pad
                                && x.baseline > r.y
                                && i64::from(x.rect.y) - i64::from(r.bottom()) <= stack_gap
                        })
                    })
                    .collect();
                if below.is_empty() {
                    continue;
                }
                let content: Vec<Item> = below
                    .iter()
                    .filter_map(|&j| items.get(j).copied())
                    .collect();
                let mut parts = content.clone();
                parts.push(rule);
                let base = {
                    let gs: Vec<G<'a>> = content
                        .iter()
                        .filter_map(|p| self.glyph_of(p).copied())
                        .collect();
                    detect::reference_baseline(&gs).map(|(y, _)| y)
                };
                let body_id = self.child(content, depth);
                let Some(overline) = tex::command_index(b"overline") else {
                    break;
                };
                let id = self.alloc(Node::Group(overline, body_id));
                let boxed = self.boxed(id, &parts, base, false);
                let mut rest: Vec<Item> = Vec::with_capacity(items.len());
                for (j, x) in items.iter().enumerate() {
                    if j != ri && !below.contains(&j) {
                        rest.push(*x);
                    }
                }
                rest.push(boxed);
                *items = rest;
                made = true;
                break;
            }
            if !made {
                break;
            }
        }
    }

    /// 2. 複数の行：基準の字形のベースラインが本文のフォントサイズ以上離れて 2 組以上あれば、行ごとに分ける。
    fn split_rows(&self, items: &[Item]) -> Vec<Vec<Item>> {
        let max = items
            .iter()
            .filter(|it| self.is_row_seed(it))
            .map(|it| it.size)
            .max()
            .unwrap_or(0);
        let mut seeds: Vec<Coord> = items
            .iter()
            .filter(|it| self.is_row_seed(it) && !detect::smaller(it.size, max))
            .map(|it| it.baseline)
            .collect();
        seeds.sort_unstable();
        let sep = thresholds::MATH_ROW_SEPARATION.of(self.body);
        let mut rows: Vec<Coord> = Vec::new();
        for y in seeds {
            match rows.last() {
                Some(&last) if i64::from(y) - i64::from(last) < sep => {}
                _ => rows.push(y),
            }
        }
        if rows.len() <= 1 {
            return vec![items.to_vec()];
        }
        let mut out: Vec<Vec<Item>> = vec![Vec::new(); rows.len()];
        for it in items {
            let mut best = 0usize;
            let mut best_d = i64::MAX;
            for (k, &y) in rows.iter().enumerate() {
                // 行の代表のベースラインは、その行のいちばん上の基準の字形なので、その下の本文のフォントサイズの範囲も同じ行とみなす。
                let d = if it.baseline >= y && i64::from(it.baseline) - i64::from(y) < sep {
                    0
                } else {
                    (i64::from(it.baseline) - i64::from(y)).abs()
                };
                if d < best_d {
                    best_d = d;
                    best = k;
                }
            }
            if let Some(row) = out.get_mut(best) {
                row.push(*it);
            }
        }
        out.retain(|r| !r.is_empty());
        out
    }

    fn is_row_seed(&self, it: &Item) -> bool {
        match it.kind {
            Kind::Glyph(k) => self.glyphs.get(k).is_some_and(|g| {
                g.kind != FontKind::LargeSymbol
                    && !matches!(symbols::lookup(g.kind, g.text), Sym::Accent(_))
            }),
            Kind::Boxed(_) => true,
            Kind::Rule => false,
        }
    }

    /// 1 つの行（または子の箱）の要素を、6〜10 の順に箱にする。
    fn process_row(
        &mut self,
        mut items: Vec<Item>,
        target: usize,
        depth: usize,
        align: bool,
    ) -> Result<(), MathError> {
        items.sort_by_key(|it| (it.rect.x, it.rect.y));
        self.take_accents(&mut items, depth)?;
        let (base_y, base_size) = self.reference(&items);
        // 大きな演算子の真上の添字を先に箱にする。`=` の直後の `\sum^{2n}` の `2` を、`=` の上の字に取り込まないため。
        self.take_large_ops(&mut items, depth, base_y, base_size)?;
        self.take_oversets(&mut items, depth, base_y, base_size)?;
        items.sort_by_key(|it| (it.rect.x, it.rect.y));
        let entries = self.take_scripts(items, depth, base_y, base_size)?;
        let nodes = self.make_nodes(&entries)?;
        let mut children = self.pair_delimiters(nodes)?;
        if align
            && let Some(pos) = children
                .iter()
                .position(|&c| tex::node_class(&self.tree, c) == tex::CLASS_REL)
        {
            let mark = self.alloc(Node::AlignMark);
            children.insert(pos, mark);
        }
        self.set(target, Node::Row(children));
        Ok(())
    }

    /// 行の基準のベースラインとフォントサイズ。
    fn reference(&self, items: &[Item]) -> (Coord, Coord) {
        let gs: Vec<G<'a>> = items
            .iter()
            .filter_map(|it| self.glyph_of(it).copied())
            .filter(|g| !matches!(symbols::lookup(g.kind, g.text), Sym::Accent(_)))
            .collect();
        if let Some(r) = detect::reference_baseline(&gs) {
            return r;
        }
        let size = items.iter().map(|it| it.size).max().unwrap_or(self.body);
        let y = items
            .iter()
            .filter(|it| it.size == size)
            .map(|it| it.baseline)
            .next()
            .unwrap_or(0);
        (y, size)
    }

    /// 6. アクセント：字形の真上に、横の中央をそろえて置かれたアクセントの字形。
    fn take_accents(&mut self, items: &mut Vec<Item>, depth: usize) -> Result<(), MathError> {
        let tol = thresholds::ACCENT_ALIGN.of(self.body);
        let reach = thresholds::MATH_NEIGHBOR_GAP.of(self.body);
        loop {
            let mut made = false;
            for ai in 0..items.len() {
                let Some(acc) = items.get(ai).copied() else {
                    continue;
                };
                let Some(Sym::Accent(name)) = self.sym(&acc) else {
                    continue;
                };
                let cx = i64::from(acc.center_x());
                // 縦の隙間の最も小さい要素を先に選び、同じなら横の中央の近いものを選ぶ。
                // 縦の隙間を見ないと、`\sum_{i=1}^{\hat{n}}` で、ずっと下の下の添字の要素に付けうるため。
                let mut best: Option<(usize, (i64, i64))> = None;
                for (j, x) in items.iter().enumerate() {
                    if j == ai
                        || matches!(self.sym(x), Some(Sym::Accent(_)))
                        || matches!(x.kind, Kind::Rule)
                    {
                        continue;
                    }
                    let inside =
                        cx >= i64::from(x.rect.x) - tol && cx <= i64::from(x.rect.right()) + tol;
                    let not_below = x.baseline >= acc.baseline;
                    let v = vertical_gap(&acc.rect, &x.rect);
                    if inside && not_below && v <= reach {
                        let key = (v, (cx - i64::from(x.center_x())).abs());
                        if best.is_none_or(|(_, bk)| key < bk) {
                            best = Some((j, key));
                        }
                    }
                }
                let Some((bi, _)) = best else { continue };
                let Some(base) = items.get(bi).copied() else {
                    continue;
                };
                let idx = tex::command_index(name).ok_or(MathError::Unsupported)?;
                let base_id = self.child(vec![base], depth);
                let id = self.alloc(Node::Group(idx, base_id));
                let mut boxed = self.boxed(id, &[base, acc], Some(base.baseline), false);
                boxed.size = base.size;
                let mut rest: Vec<Item> = Vec::with_capacity(items.len());
                for (j, x) in items.iter().enumerate() {
                    if j != ai && j != bi {
                        rest.push(*x);
                    }
                }
                rest.push(boxed);
                rest.sort_by_key(|it| (it.rect.x, it.rect.y));
                *items = rest;
                made = true;
                break;
            }
            if !made {
                break;
            }
        }
        Ok(())
    }

    /// 7 の続き（関係の記号の上の字）：関係の記号（`=` など）の上の、上付きの位置にある小さい字形の続きの、
    /// 横の中央が関係の記号の横の中央と本文のフォントサイズの 0.1 倍以内でそろえば、`\overset{…}{=}` にする。
    /// 8 の上付きに回すと、`\overset{def}{=}` の d が `=` の左の字形の上付きに、ef が `=` の上付きに分かれるため
    /// （Kim18a の式 (5) と `math-limits.tex`、2026-12-05）。
    /// 続きは、関係の記号の横の範囲と重なる字形から始め、同じベースラインで隙間のない字形だけを左右に足す。
    /// 関係の記号の左右の近くにある字形をすべて集めると、`a^{2} = \sum` の a の上付きを取り込むため（レビューの指摘、2026-12-05）。
    fn take_oversets(
        &mut self,
        items: &mut Vec<Item>,
        depth: usize,
        base_y: Coord,
        base_size: Coord,
    ) -> Result<(), MathError> {
        let near = thresholds::MATH_NEIGHBOR_GAP.of(self.body);
        let tol = thresholds::ACCENT_ALIGN.of(self.body);
        let raise = thresholds::SUPERSCRIPT_RAISE.of(base_size);
        let mut k = 0;
        while k < items.len() {
            let Some(rel) = items.get(k).copied() else {
                break;
            };
            let is_rel = self.glyph_of(&rel).is_some_and(|g| {
                g.kind != FontKind::LargeSymbol
                    && g.ch.is_some_and(symbols::is_relation)
                    && !detect::smaller(g.size, base_size)
            });
            if !is_rel {
                k += 1;
                continue;
            }
            let raised = |x: &Item| {
                !matches!(x.kind, Kind::Rule)
                    && detect::smaller(x.size, rel.size)
                    && i64::from(base_y) - i64::from(x.baseline) >= raise
            };
            let mut over: Vec<usize> = (0..items.len())
                .filter(|&j| j != k)
                .filter(|&j| {
                    items.get(j).is_some_and(|x| {
                        raised(x) && x.rect.x < rel.rect.right() && x.rect.right() > rel.rect.x
                    })
                })
                .collect();
            // 同じベースラインで、隙間が単語の間の空白より狭い字形を左右に足す（関係の記号より幅の広い上の字）。
            let mut grown = !over.is_empty();
            while grown {
                grown = false;
                for (j, x) in items.iter().enumerate() {
                    if j == k || over.contains(&j) || !raised(x) {
                        continue;
                    }
                    let joins = over.iter().filter_map(|&o| items.get(o)).any(|o| {
                        let gap = (i64::from(x.rect.x) - i64::from(o.rect.right()))
                            .max(i64::from(o.rect.x) - i64::from(x.rect.right()));
                        (i64::from(x.baseline) - i64::from(o.baseline)).abs() <= tol
                            && gap <= thresholds::SPACE_GAP.of(o.size)
                            && (i64::from(x.center_x()) - i64::from(rel.center_x())).abs()
                                <= i64::from(rel.rect.w) / 2 + near
                    });
                    if joins {
                        over.push(j);
                        grown = true;
                    }
                }
            }
            let parts: Vec<Item> = over.iter().filter_map(|&j| items.get(j).copied()).collect();
            let Some(span) = union_all(&parts) else {
                k += 1;
                continue;
            };
            let centered =
                (i64::from(detect::mid(span.x, span.right())) - i64::from(rel.center_x())).abs()
                    <= tol;
            let covers = span.x <= rel.center_x() && span.right() >= rel.center_x();
            if !centered || !covers {
                k += 1;
                continue;
            }
            let over_id = self.child(parts.clone(), depth);
            let base_id = self.child(vec![rel], depth);
            let id = self.alloc(Node::Overset(over_id, base_id));
            let mut all = parts;
            all.push(rel);
            let mut boxed = self.boxed(id, &all, Some(rel.baseline), false);
            boxed.size = rel.size;
            let mut rest: Vec<Item> = Vec::with_capacity(items.len());
            for (j, x) in items.iter().enumerate() {
                if j == k {
                    rest.push(boxed);
                } else if !over.contains(&j) {
                    rest.push(*x);
                }
            }
            rest.sort_by_key(|it| (it.rect.x, it.rect.y));
            *items = rest;
            k = 0;
        }
        Ok(())
    }

    /// 7. 大きな演算子と演算子の名前と、その真上と真下の添字。
    fn take_large_ops(
        &mut self,
        items: &mut Vec<Item>,
        depth: usize,
        base_y: Coord,
        base_size: Coord,
    ) -> Result<(), MathError> {
        // 演算子の名前：立体の英字の続き。間にある小さい字形（`\min_x` の x など）は飛ばしてつなぐ。
        loop {
            let Some((run, word)) = self.operator_name_run(items, base_size) else {
                break;
            };
            let parts: Vec<Item> = run.iter().filter_map(|&j| items.get(j).copied()).collect();
            let op = self.cmd(&word)?;
            let boxed = self.boxed(op, &parts, Some(base_y), false);
            let first = run.first().copied().unwrap_or(0);
            let mut rest: Vec<Item> = Vec::with_capacity(items.len());
            let mut pos = 0;
            for (j, x) in items.iter().enumerate() {
                if j == first {
                    pos = rest.len();
                    rest.push(boxed);
                } else if !run.contains(&j) {
                    rest.push(*x);
                }
            }
            *items = rest;
            self.attach_limits(items, pos, depth, base_y, base_size, false)?;
        }
        // 大きな演算子（CMEX の字形と、Unicode の大きな演算子）。
        let mut k = 0;
        while k < items.len() {
            let Some(it) = items.get(k).copied() else {
                break;
            };
            if let Some(Sym::LargeOp(name)) = self.sym(&it) {
                let op = self.cmd(name)?;
                let mut boxed = self.boxed(op, &[it], Some(base_y), false);
                boxed.size = it.size;
                if let Some(slot) = items.get_mut(k) {
                    *slot = boxed;
                }
                k = self.attach_limits(items, k, depth, base_y, base_size, true)?;
            }
            k += 1;
        }
        Ok(())
    }

    /// 演算子の名前に合う、立体の英字の続き（要素の位置の列と、つないだ文字列）。
    /// 基準のフォントサイズの 0.85 倍以上の立体の英字を x の順にたどり、隙間がフォントサイズの 0.15 倍以下で、
    /// 間に小さい字形しかないものをつなぐ。
    fn operator_name_run(&self, items: &[Item], base_size: Coord) -> Option<(Vec<usize>, Vec<u8>)> {
        let letter = |it: &Item| {
            self.glyph_of(it).is_some_and(|g| {
                matches!(g.kind, FontKind::BodyUpright { .. })
                    && g.ch.is_some_and(|c| c.is_ascii_alphabetic())
                    && !detect::smaller(g.size, base_size)
            })
        };
        let mut k = 0;
        while k < items.len() {
            if !items.get(k).is_some_and(letter) {
                k += 1;
                continue;
            }
            let mut run = vec![k];
            let mut j = k + 1;
            while j < items.len() {
                let Some(x) = items.get(j) else { break };
                if letter(x) {
                    let Some(prev) = run.last().and_then(|&p| items.get(p)) else {
                        break;
                    };
                    if i64::from(x.rect.x) - i64::from(prev.rect.right())
                        > thresholds::SPACE_GAP.of(x.size)
                    {
                        break;
                    }
                    run.push(j);
                } else if !detect::smaller(x.size, base_size) {
                    break;
                }
                j += 1;
            }
            let word: Vec<u8> = run
                .iter()
                .filter_map(|&p| items.get(p))
                .filter_map(|it| self.glyph_of(it))
                .flat_map(|g| g.text.iter().copied())
                .collect();
            if run.len() >= 2 && symbols::is_operator_name(&word) {
                return Some((run, word));
            }
            k = run.last().copied().unwrap_or(k) + 1;
        }
        None
    }

    /// `k` から始まる、立体の英字の続きの長さ（隙間がフォントサイズの 0.15 倍以下）。立体の英字でなければ 0。
    fn upright_run(&self, items: &[Item], k: usize) -> usize {
        let upright = |it: &Item| {
            self.glyph_of(it).is_some_and(|g| {
                matches!(g.kind, FontKind::BodyUpright { .. }) && is_ascii_letters(g)
            })
        };
        // CMR でない本文の立体のフォント（Times など）の句読点は、数式の字形ではなく `\text{…}` の中の文字なので、
        // 英字に続けば語に入れる。入れないと語の後ろの空白が句読点の前に入り、`Thm. 1` が `Thm.1` になったため
        // （DPO の式 (9) の説明の文字、2026-12-07）。
        // ハイフンは、後ろに英字が続くときだけ語に入れる（`\text{GPU-h}`。入れないと数式の `-` になり、マイナスとして描かれる）。
        let text_punct = |it: &Item, next: Option<&Item>| {
            self.glyph_of(it).is_some_and(|g| {
                g.kind == (FontKind::BodyUpright { cmr: false })
                    && g.ch.is_some_and(|c| {
                        matches!(c, '.' | ',' | ';' | ':') || c == '-' && next.is_some_and(upright)
                    })
            })
        };
        let mut n = 0;
        while let Some(it) = items.get(k + n) {
            if !(upright(it) || n > 0 && text_punct(it, items.get(k + n + 1))) {
                break;
            }
            if n > 0 {
                let Some(prev) = items.get(k + n - 1) else {
                    break;
                };
                if i64::from(it.rect.x) - i64::from(prev.rect.right())
                    > thresholds::SPACE_GAP.of(it.size)
                {
                    break;
                }
            }
            n += 1;
        }
        n
    }

    /// 演算子の箱（`items[k]`）の真上と真下に、中央をそろえて置かれた小さい字形を添字にする。
    /// 返り値は、詰めたあとの `items` の中の演算子の箱の位置。
    /// 演算子の左にはみ出した添字を除くと位置が前にずれるので、呼び出し側はこの位置から先を見る。
    fn attach_limits(
        &mut self,
        items: &mut Vec<Item>,
        k: usize,
        depth: usize,
        base_y: Coord,
        base_size: Coord,
        allow_above: bool,
    ) -> Result<usize, MathError> {
        let Some(op) = items.get(k).copied() else {
            return Ok(k);
        };
        let pad = thresholds::FRACTION_RULE_PAD.of(self.body);
        let near = thresholds::MATH_NEIGHBOR_GAP.of(self.body);
        let size = op.size.max(base_size);
        let raise = thresholds::SUPERSCRIPT_RAISE.of(size);
        let drop = thresholds::SUBSCRIPT_DROP.of(size);
        // 0：まだ選んでいない、1：上、2：下。上と下の両方に同じ要素を入れないため、1 つの表で持つ。
        let mut side_of: Vec<u8> = vec![0; items.len()];
        let mut queue: Vec<usize> = Vec::new();
        for (j, x) in items.iter().enumerate() {
            if j == k || !detect::smaller(x.size, size) {
                continue;
            }
            let cx = i64::from(x.center_x());
            if cx < i64::from(op.rect.x) - pad || cx > i64::from(op.rect.right()) + pad {
                continue;
            }
            // 上下は、行の基準のベースラインからのずれで決める。
            // CMEX の字形の縦の範囲は実際より小さい（5 章「Glyph の分け方」）ので、演算子の字形の縦の範囲とは比べない。
            let d = i64::from(base_y) - i64::from(x.baseline);
            let mark = if allow_above && d >= raise {
                1
            } else if -d >= drop && i64::from(x.rect.x) >= i64::from(op.rect.x) - pad {
                2
            } else {
                0
            };
            if mark != 0
                && let Some(slot) = side_of.get_mut(j)
            {
                *slot = mark;
                queue.push(j);
            }
        }
        // 添字の続き：同じベースラインで、隙間が本文のフォントサイズの 0.5 倍以内のものも入れる。
        // 選んだ要素を 1 回ずつ取り出して隣を探すので、要素の数の 2 乗の手間で済む。
        // ただし、別の大きな演算子の横の範囲に中央がある要素は、その演算子の添字なので入れない。TeX は幅の広い添字の分だけ
        // 隣の演算子を離すので、添字が隣の演算子の下まで伸びることはない
        // （Nemotron-Cascade の式 (1) の `\sum_{i=1}^{G}\sum_{t=1}^{|o_i|}`、2026-12-26）。
        let others: Vec<Rect> = items
            .iter()
            .enumerate()
            .filter(|&(j, x)| {
                // 添字の中の小さい ∑（`\max_{p:\sum p=1}`）は、添字の一部である。
                j != k
                    && matches!(self.sym(x), Some(Sym::LargeOp(_)))
                    && !detect::smaller(x.size, size)
            })
            .map(|(_, x)| x.rect)
            .collect();
        let under_other = |x: &Item| {
            others
                .iter()
                .any(|r| x.center_x() >= r.x && x.center_x() <= r.right())
        };
        while let Some(s) = queue.pop() {
            let (Some(y), Some(&mark)) = (items.get(s).copied(), side_of.get(s)) else {
                continue;
            };
            for (j, x) in items.iter().enumerate() {
                if j == k || side_of.get(j).is_none_or(|&m| m != 0) {
                    continue;
                }
                let joined = (i64::from(x.baseline) - i64::from(y.baseline)).abs() <= raise
                    && detect::smaller(x.size, size)
                    && !under_other(x)
                    && i64::from(x.rect.x) - i64::from(y.rect.right()) <= near
                    && i64::from(y.rect.x) - i64::from(x.rect.right()) <= near;
                if joined && let Some(slot) = side_of.get_mut(j) {
                    *slot = mark;
                    queue.push(j);
                }
            }
        }
        let pick = |m: u8| -> Vec<Item> {
            items
                .iter()
                .zip(side_of.iter())
                .filter(|(_, s)| **s == m)
                .map(|(x, _)| *x)
                .collect()
        };
        let sup_items = pick(1);
        let sub_items = pick(2);
        if sup_items.is_empty() && sub_items.is_empty() {
            return Ok(k);
        }
        let Kind::Boxed(op_id) = op.kind else {
            return Ok(k);
        };
        let mut parts = vec![op];
        parts.extend(sup_items.iter().copied());
        parts.extend(sub_items.iter().copied());
        let sub = if sub_items.is_empty() {
            None
        } else {
            Some(self.child(sub_items, depth))
        };
        let sup = if sup_items.is_empty() {
            None
        } else {
            Some(self.child(sup_items, depth))
        };
        let id = self.alloc(Node::Scripts(op_id, sub, sup));
        let mut boxed = self.boxed(id, &parts, Some(base_y), true);
        boxed.size = op.size;
        let mut rest: Vec<Item> = Vec::with_capacity(items.len());
        let mut pos = 0;
        for (j, x) in items.iter().enumerate() {
            if j == k {
                pos = rest.len();
                rest.push(boxed);
            } else if side_of.get(j).is_some_and(|&m| m == 0) {
                rest.push(*x);
            }
        }
        *items = rest;
        Ok(pos)
    }

    /// 8. 上付きと下付き。添字の基準と、その直後の小さい字形の続きを組にする。
    fn take_scripts(
        &mut self,
        items: Vec<Item>,
        depth: usize,
        base_y: Coord,
        base_size: Coord,
    ) -> Result<Vec<Item>, MathError> {
        let near = thresholds::MATH_NEIGHBOR_GAP.of(self.body);
        let mut out: Vec<Item> = Vec::with_capacity(items.len());
        let mut i = 0;
        while i < items.len() {
            let Some(first) = items.get(i).copied() else {
                break;
            };
            // 行の基準より小さく、上か下にずれた字形で始まるなら、基準のない添字（`{}^{…}`）にする。
            let orphan = self.script_offset(&first, base_y, base_size).is_some();
            let (base, base_ref, base_sz, mut j) = if orphan {
                (None, base_y, base_size, i)
            } else {
                let (r, s) = self.base_reference(&first, base_y);
                (Some(first), r, s, i + 1)
            };
            let mut scripts: Vec<Item> = Vec::new();
            // 上付きと下付きが混ざると x の順の直前の要素が幅の狭いものになりうるので、右端の最大で比べる。
            let mut max_right: Option<Coord> = base.map(|b| b.rect.right());
            while let Some(c) = items.get(j).copied() {
                let prev_right = max_right.unwrap_or(c.rect.x);
                let small = detect::smaller(c.size, base_sz);
                let close = i64::from(c.rect.x) - i64::from(prev_right) <= near;
                let offset = self.script_offset(&c, base_ref, base_sz).is_some();
                // 基準と同じ大きさの添字（下の script_offset の但し書き）は、続きとしては入れず、ずれた字形だけを入れる。
                // 添字の後ろの、基準と同じベースラインの字形（`\|a-b\|_2^2 + c` の `+`）を添字に取り込まないため。
                if close && (offset || small && !scripts.is_empty()) {
                    max_right = Some(max_right.map_or(c.rect.right(), |m| m.max(c.rect.right())));
                    scripts.push(c);
                    j += 1;
                } else {
                    break;
                }
            }
            if scripts.is_empty() {
                if let Some(b) = base {
                    out.push(b);
                }
                i = j.max(i + 1);
                continue;
            }
            // 添字の側（上付きなら真）。基準のベースラインの近くにあって上下を決められない字形は、それより大きい直前の添字と
            // 同じ側に入れる。添字の中の上付き（`E_{(x,y^+)}` の `+`）は基準とほぼ同じ高さに戻り、
            // 基準の高さだけで分けると外側の上付きになったため（Nemotron-Cascade、arXiv 2512.13607v2 の 16 ページ、2026-12-26）。
            let mut sup: Vec<Item> = Vec::new();
            let mut sub: Vec<Item> = Vec::new();
            let mut host: Option<(Coord, bool)> = None;
            for s in &scripts {
                let offset = self.script_offset(s, base_ref, base_sz);
                let up = match (offset, host) {
                    (Some(up), _) => up,
                    (None, Some((size, up))) if detect::smaller(s.size, size) => up,
                    _ => s.baseline < base_ref,
                };
                if offset.is_some() {
                    host = Some((s.size, up));
                }
                if up {
                    sup.push(*s);
                } else {
                    sub.push(*s);
                }
            }
            let mut parts = scripts.clone();
            let base_id = match base {
                Some(b) if !b.closed => {
                    parts.push(b);
                    match b.kind {
                        Kind::Boxed(id) => id,
                        _ => self.child(vec![b], depth),
                    }
                }
                Some(b) => {
                    // 二重の添字にしないよう、閉じた箱のあとに空の基準を置く。
                    out.push(b);
                    self.alloc(Node::Empty)
                }
                None => self.alloc(Node::Empty),
            };
            let sub_id = if sub.is_empty() {
                None
            } else {
                Some(self.child(sub, depth))
            };
            let sup_id = if sup.is_empty() {
                None
            } else {
                Some(self.child(sup, depth))
            };
            let id = self.alloc(Node::Scripts(base_id, sub_id, sup_id));
            let boxed = self.boxed(id, &parts, Some(base_ref), true);
            out.push(boxed);
            i = j;
        }
        Ok(out)
    }

    /// 添字の基準のベースラインとフォントサイズ。CMEX の字形と演算子の箱は、行の基準のベースラインで比べる。
    fn base_reference(&self, it: &Item, row_y: Coord) -> (Coord, Coord) {
        match it.kind {
            Kind::Glyph(k) => match self.glyphs.get(k) {
                Some(g) if g.kind == FontKind::LargeSymbol => (row_y, g.size),
                Some(g) => (g.y, g.size),
                None => (row_y, it.size),
            },
            _ => (it.baseline, it.size),
        }
    }

    /// 基準のフォントサイズが、本文のフォントサイズの 0.65 倍以下か（TeX の scriptscript の大きさ）。
    fn tiny(&self, size: Coord) -> bool {
        size > 0 && thresholds::SCRIPT_SCRIPT_SIZE.le(i64::from(size), i64::from(self.body))
    }

    /// 基準に対して上付き（真）か下付き（偽）の位置にあるか。
    /// 基準のフォントサイズが本文の 0.65 倍以下なら、基準と同じか小さいフォントサイズの字形も添字にする。
    /// TeX は scriptscript より小さくしないので、指数の中の分数（`e^{-\frac{\|a-b\|_2^2}{2\tau_s^2}}`）の分子と分母では、
    /// 添字が基準と同じ大きさで組まれるため（Kim18a の式 (6) と `math-limits.tex`、2026-12-05）。
    fn script_offset(&self, it: &Item, base_y: Coord, base_size: Coord) -> Option<bool> {
        let same_tiny = self.tiny(base_size) && it.size <= base_size;
        if !detect::smaller(it.size, base_size) && !same_tiny {
            return None;
        }
        let raise = i64::from(base_y) - i64::from(it.baseline);
        if thresholds::SUPERSCRIPT_RAISE.ge(raise, i64::from(base_size)) {
            Some(true)
        } else if thresholds::SUBSCRIPT_DROP.ge(-raise, i64::from(base_size)) {
            Some(false)
        } else {
            None
        }
    }

    /// 「TeX の組み立て」の 10：要素を箱にする。英字の続きは `\text{…}`、`\mathrm{…}`、`\mathbf{…}` にまとめる。
    /// 区切りの字形は、[`Builder::pair_delimiters`] で対にするために印を付けて返す。
    fn make_nodes(&mut self, items: &[Item]) -> Result<Vec<Entry>, MathError> {
        let mut out = Vec::with_capacity(items.len());
        let mut k = 0;
        while k < items.len() {
            let Some(it) = items.get(k).copied() else {
                break;
            };
            let Some(g) = self.glyph_of(&it).copied() else {
                if let Kind::Boxed(id) = it.kind {
                    out.push(Entry::Node(id));
                }
                k += 1;
                continue;
            };
            let letter = is_ascii_letters(&g);
            match g.kind {
                FontKind::BodyUpright { cmr } if letter => {
                    let run = self.upright_run(items, k);
                    let word: Vec<u8> = items
                        .iter()
                        .skip(k)
                        .take(run)
                        .filter_map(|x| self.glyph_of(x))
                        .flat_map(|x| x.text.iter().copied())
                        .collect();
                    let gap_before = k == 0
                        || items.get(k - 1).is_none_or(|p| {
                            i64::from(it.rect.x) - i64::from(p.rect.right())
                                > thresholds::SPACE_GAP.of(g.size)
                        });
                    let last = items.get(k + run - 1).copied().unwrap_or(it);
                    let gap_after = items.get(k + run).is_none_or(|q| {
                        i64::from(q.rect.x) - i64::from(last.rect.right())
                            > thresholds::SPACE_GAP.of(g.size)
                    });
                    let node = if run >= 2 && (gap_before && gap_after || !cmr) {
                        // 語と隣の普通の字形の間の空白を、`\text{…}` の中に残す。数式のモードでは空白が消え、
                        // `\text{if } u_a` が「ifu_a」と詰まって描かれるため（`math-limits.tex` の cases、2026-12-05）。
                        // 関係と演算の記号の隣は、書き出しが数式の空白を入れるので足さない。
                        let ordinary = |x: Option<&Item>| {
                            x.is_some_and(|x| {
                                !matches!(x.kind, Kind::Rule)
                                    && self.glyph_of(x).is_none_or(|xg| {
                                        !xg.ch.is_some_and(symbols::is_relation_or_operator)
                                    })
                            })
                        };
                        let mut text = Vec::with_capacity(word.len() + 2);
                        // 前の語の `\text{…}` が空白で終わっていれば、空白を重ねない（`\text{higher }\text{ weight}` が 2 つ分空くため）。
                        let after_space = matches!(out.last(), Some(Entry::Node(id))
                            if matches!(self.tree.nodes.get(*id), Some(Node::Text(t) | Node::Mono(t)) if t.last() == Some(&b' ')));
                        if k > 0
                            && gap_before
                            && !after_space
                            && ordinary(k.checked_sub(1).and_then(|p| items.get(p)))
                        {
                            text.push(b' ');
                        }
                        text.extend_from_slice(&word);
                        if gap_after && ordinary(items.get(k + run)) {
                            text.push(b' ');
                        }
                        // 等幅のフォントの語（`\texttt{completion}`）は `\texttt{…}` にする。
                        // `\text{…}` にすると本文の書体で描かれ、PDF の等幅の語と見た目が変わるため
                        // （LLaMA の 3 章の `P(\texttt{completion}|\texttt{context})`、2026-12-07）。
                        let mono = items.iter().skip(k).take(run).all(|x| {
                            self.glyph_of(x)
                                .is_some_and(|xg| self.mono.contains(&xg.id))
                        });
                        self.alloc(if mono {
                            Node::Mono(text)
                        } else {
                            Node::Text(text)
                        })
                    } else {
                        let mut chars = Vec::with_capacity(word.len());
                        for &b in &word {
                            chars.push(self.alloc(Node::Char(b)));
                        }
                        let row = self.alloc(Node::Row(chars));
                        let idx = tex::command_index(b"mathrm").ok_or(MathError::Unsupported)?;
                        self.alloc(Node::Group(idx, row))
                    };
                    out.push(Entry::Node(node));
                    k += run.max(1);
                }
                FontKind::Bold if g.ch.is_some_and(|c| c.is_ascii_alphanumeric()) => {
                    let mut chars = Vec::new();
                    let mut n = 0;
                    while let Some(x) = items.get(k + n) {
                        let Some(xg) = self.glyph_of(x).copied() else {
                            break;
                        };
                        let ok = xg.kind == FontKind::Bold
                            && xg.ch.is_some_and(|c| c.is_ascii_alphanumeric());
                        if !ok {
                            break;
                        }
                        let b = xg.ch.map_or(b'?', |c| c as u8);
                        chars.push(self.alloc(Node::Char(b)));
                        n += 1;
                    }
                    let row = self.alloc(Node::Row(chars));
                    let idx = tex::command_index(b"mathbf").ok_or(MathError::Unsupported)?;
                    out.push(Entry::Node(self.alloc(Node::Group(idx, row))));
                    k += n.max(1);
                }
                _ => {
                    let entry = match self.sym(&it).unwrap_or(Sym::Fail) {
                        // 縦線の左右に、関係の記号の空白（本文のフォントサイズの 0.15 倍を超える隙間）があれば `\mid` にする。
                        // `|` のままでは KaTeX が空白を入れず、`π(y | x)` が `π(y|x)` と詰まって描かれたため（DPO の式、2026-12-07）。
                        Sym::Char(b'|') if self.spaced(items, k) => Entry::Node(self.cmd(b"mid")?),
                        Sym::Char(b) => Entry::Node(self.alloc(Node::Char(b))),
                        Sym::Escaped(b) => Entry::Node(self.alloc(Node::Escaped(b))),
                        Sym::Cmd(name) | Sym::LargeOp(name) => Entry::Node(self.cmd(name)?),
                        Sym::Styled(cmd, b) => {
                            let ch = self.alloc(Node::Char(b));
                            let idx = tex::command_index(cmd).ok_or(MathError::Unsupported)?;
                            Entry::Node(self.alloc(Node::Group(idx, ch)))
                        }
                        Sym::Delim(d, left, size) => Entry::Delim(
                            d,
                            left,
                            size,
                            symbols::cmex_delim_depth_tenths(g.text).is_some(),
                            self.outer_gap(items, k, left),
                        ),
                        Sym::Text | Sym::Accent(_) => {
                            Entry::Node(self.alloc(Node::Text(g.text.to_vec())))
                        }
                        Sym::Radical | Sym::Fail => return Err(MathError::Unsupported),
                    };
                    out.push(entry);
                    k += 1;
                }
            }
        }
        Ok(out)
    }

    /// 9. 区切り：CMEX の区切りが左右で対になれば `\left` と `\right` にし、対にならなければ大きさを決めた区切りにする。
    fn pair_delimiters(&mut self, entries: Vec<Entry>) -> Result<Vec<usize>, MathError> {
        // 開いた区切りと、その中身。先頭は区切りのない外側。
        let mut frames: Vec<Frame> = vec![(None, Vec::new())];
        let sides: Vec<Side> = (0..entries.len())
            .map(|i| self.outer_side(&entries, i))
            .collect();
        for (i, e) in entries.into_iter().enumerate() {
            let side = sides.get(i).copied().unwrap_or(Side::Neutral);
            match e {
                Entry::Node(id) => {
                    if let Some((_, v)) = frames.last_mut() {
                        v.push(id);
                    }
                }
                Entry::Delim(d, true, size, known, _) => {
                    if frames.len() > limits::MAX_MATH_DEPTH {
                        return Err(MathError::TooDeep);
                    }
                    frames.push((Some((d, size, known, side)), Vec::new()));
                }
                Entry::Delim(d, false, size, known, _) => {
                    if frames.len() > 1 {
                        let Some((Some((left, left_size, left_known, left_side)), inner)) =
                            frames.pop()
                        else {
                            return Err(MathError::Unsupported);
                        };
                        // 左右とも文字コードから大きさの分かる区切りなら、`\left` と `\right` ではなく、PDF と同じ大きさの
                        // `\biggl[` と `\biggr]` にする。`\left` と `\right` は中身の高さに合わせて伸び、
                        // `\underbrace` の説明の文字まで囲む大きな括弧になったため（DPO の式 (7) と (10)、2026-12-07）。
                        let ids = if left_known && known {
                            let lc = tex::command_index(symbols::sized_command(left_size, true))
                                .ok_or(MathError::Unsupported)?;
                            let rc = tex::command_index(symbols::sized_command(size, false))
                                .ok_or(MathError::Unsupported)?;
                            let mut ids = Vec::with_capacity(inner.len() + 2);
                            ids.push(self.alloc(Node::Sized(lc, left, true)));
                            ids.extend(inner);
                            ids.push(self.alloc(Node::Sized(rc, d, false)));
                            // 対の外側の隙間が、元の TeX を `\left` と `\right`（Inner の原子）で組んだことを示せば、
                            // `\mathinner{…}` で囲み、前後の記号との細い空白を TeX と同じにする。
                            // `\biggl` と `\biggr` だけでは Open と Close の原子になり、`\sigma` と大きい `(` の間が
                            // PDF より詰まったため（DPO の式 (7)、2026-12-07）。
                            if (left_side == Side::Spaced || side == Side::Spaced)
                                && left_side != Side::Tight
                                && side != Side::Tight
                            {
                                let mi = tex::command_index(b"mathinner")
                                    .ok_or(MathError::Unsupported)?;
                                let row = self.alloc(Node::Row(ids));
                                vec![self.alloc(Node::Group(mi, row))]
                            } else {
                                ids
                            }
                        } else {
                            let row = self.alloc(Node::Row(inner));
                            vec![self.alloc(Node::LeftRight(left, row, d))]
                        };
                        if let Some((_, v)) = frames.last_mut() {
                            v.extend(ids);
                        }
                    } else {
                        let c = tex::command_index(symbols::sized_command(size, false))
                            .ok_or(MathError::Unsupported)?;
                        let id = self.alloc(Node::Sized(c, d, false));
                        if let Some((_, v)) = frames.last_mut() {
                            v.push(id);
                        }
                    }
                }
            }
        }
        // 対にならなかった左の区切りは、大きさを決めた区切りにして外側へ戻す。
        while frames.len() > 1 {
            let Some((open, inner)) = frames.pop() else {
                break;
            };
            let mut ids = Vec::with_capacity(inner.len() + 1);
            if let Some((d, size, _, _)) = open {
                let c = tex::command_index(symbols::sized_command(size, true))
                    .ok_or(MathError::Unsupported)?;
                ids.push(self.alloc(Node::Sized(c, d, true)));
            }
            ids.extend(inner);
            if let Some((_, v)) = frames.last_mut() {
                v.extend(ids);
            }
        }
        Ok(frames.pop().map(|(_, v)| v).unwrap_or_default())
    }
}

/// 開いた区切り（なければ外側）と、その中身の箱。
type Frame = (Option<(Delim, symbols::DelimSize, bool, Side)>, Vec<usize>);

/// 区切りの外側の隣と隙間から分かる、元の TeX の区切りの原子の種類（設計書 7 章「TeX の組み立て」の 9）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Side {
    /// 隣がないか、Open と Close の原子でも Inner の原子でも同じ空白が入る隣（関係や演算の記号など）。
    Neutral,
    /// Inner の原子のときだけ空白が入る隣で、隙間がある。
    Spaced,
    /// Inner の原子のときだけ空白が入る隣で、隙間がない。
    Tight,
}

/// [`Builder::make_nodes`] の結果の要素。
enum Entry {
    Node(usize),
    /// 区切り（区切り、左か、大きさ、大きさが文字コードから分かるか、外側に隙間があるか）。
    Delim(Delim, bool, symbols::DelimSize, bool, bool),
}

/// 字形の文字列が ASCII の英字だけか。合字の字形（`fi`、`ffl` など。pdf.js が 2〜3 文字に分けて返す）も英字に数える。
/// 数えないと、`\mathcal{L}_{\text{refine}}` の添字が `\mathrm{re}\text{fi}\mathrm{ne}` に分かれた
/// （ReMemSplat、arXiv 2612.17335v1 の式 (8)、2026-12-12）。
fn is_ascii_letters(g: &G<'_>) -> bool {
    (1..=3).contains(&g.text.len()) && g.text.iter().all(u8::is_ascii_alphabetic)
}

/// CMEX の縦線の伸ばす部品の、ToUnicode の文字と区切り。TeX は `\Big\|` などを、この部品を縦に積んで描く。
/// TeX Live の pdfTeX の CMEX の ToUnicode（`TeX-cmex10-builtin`）は、`\|` の部品（0x0D、0x77）を U+20E6 に、
/// `|` の部品（0x0C、0x75）を U+20D3 にする（ReMemSplat、arXiv 2612.17335v1 の式 (10)、2026-12-12）。
const BAR_PIECES: &[(&[u8], Delim)] = &[
    ("\u{20E6}".as_bytes(), Delim::DoubleVert),
    ("\u{20D3}".as_bytes(), Delim::Vert),
];

/// 「TeX の組み立て」の 0：cases の波括弧の部品（⎧、⎪、⎨、⎩）を縦に積んだ列を、いちばん大きい CMEX の `{` の
/// 1 つの字形にまとめる。縦の範囲は列全体に広げる。⎩ のない列はまとめず、補正表にない字形として失敗にする（ADR-0004）。
/// TeX は、3 行以上の cases の波括弧をこの部品で描く（Nemotron-Cascade、arXiv 2512.13607v2 の式 (2)、2026-12-26）。
fn merge_brace_stacks(mut glyphs: Vec<G<'_>>, body: Coord) -> Vec<G<'_>> {
    let mut k = 0;
    while let Some(top) = glyphs.get(k).cloned() {
        if detect::is_brace_top(&top)
            && let Some((upper, lower)) = detect::brace_stack(glyphs.iter(), &top, body)
        {
            let member = |g: &G<'_>| {
                g.id != top.id
                    && detect::in_brace_stack(g, &top, body)
                    && (upper..=lower).contains(&g.y)
            };
            // 除く字形のうち `top` より前にある数だけ、位置が前にずれる。
            k -= glyphs.iter().take(k).filter(|g| member(g)).count();
            glyphs.retain(|g| !member(g));
            if let Some(g) = glyphs.get_mut(k) {
                g.text = "{\u{FE04}".as_bytes();
                g.ch = Some('{');
                g.top = upper;
                g.bottom = lower;
            }
        }
        k += 1;
    }
    glyphs
}

/// 「TeX の組み立て」の 0：縦線の部品（[`BAR_PIECES`]）を縦に積んだ列を、1 つの区切りの字形にまとめる。
/// 列ごとに最も上の部品を残して縦の範囲を列全体に広げ、ほかの部品は除く。
/// 縦線は左右の形が同じなので、同じ種類の列を左から順に、左の区切り、右の区切りと交互に割り当てる（`\left\| … \right\|`）。
/// 返り値は、まとめたあとの字形と、残した部品の位置と区切り。
///
/// 部品は、ベースラインの差が行を分ける差（[`thresholds::MATH_ROW_SEPARATION`]）より小さいものだけを同じ列に積む。
/// 縦の範囲が互いに重ならない列があるとき（複数の行に列がある）と、同じ種類の列が奇数のとき（対にならない `\big|`）は、
/// 左右を決められないので、何もまとめずに返す。部品は補正表にない CMEX の字形として、数式を失敗（画像）にする（ADR-0004）。
/// 行ごとに左右を割り当てると、`aligned` の行どうしの x の順が混ざって対が行をまたいだため（レビューの指摘、2026-12-12）。
fn merge_bar_stacks(
    mut glyphs: Vec<G<'_>>,
    body: Coord,
) -> (Vec<G<'_>>, Vec<(usize, Delim, bool)>) {
    let dx = thresholds::DELIM_STACK_DX.of(body);
    let dy = thresholds::MATH_ROW_SEPARATION.of(body);
    let piece = |g: &G<'_>| {
        if g.kind != FontKind::LargeSymbol {
            return None;
        }
        BAR_PIECES
            .iter()
            .find(|(t, _)| *t == g.text)
            .map(|(_, d)| *d)
    };
    // (残す字形の位置, 区切り, 列の部品の位置)
    let mut stacks: Vec<(usize, Delim, Vec<usize>)> = Vec::new();
    for (i, g) in glyphs.iter().enumerate() {
        let Some(d) = piece(g) else { continue };
        let found = stacks.iter_mut().find(|(_, sd, members)| {
            *sd == d
                && members.iter().any(|&m| {
                    glyphs.get(m).is_some_and(|h| {
                        (i64::from(h.x) - i64::from(g.x)).abs() <= dx
                            && (i64::from(h.y) - i64::from(g.y)).abs() < dy
                    })
                })
        });
        match found {
            Some((_, _, members)) => members.push(i),
            None => stacks.push((i, d, vec![i])),
        }
    }
    if stacks.is_empty() {
        return (glyphs, Vec::new());
    }
    // 列ごとの縦の範囲（上端、下端）。
    let extent = |members: &[usize]| {
        let top = members
            .iter()
            .filter_map(|&m| glyphs.get(m))
            .map(|h| h.top)
            .min();
        let bottom = members
            .iter()
            .filter_map(|&m| glyphs.get(m))
            .map(|h| h.bottom)
            .max();
        top.zip(bottom)
    };
    let extents: Vec<Option<(Coord, Coord)>> = stacks.iter().map(|(_, _, m)| extent(m)).collect();
    let one_row = extents.iter().all(|a| {
        extents.iter().all(|b| match (a, b) {
            (Some((at, ab)), Some((bt, bb))) => at <= bb && bt <= ab,
            _ => false,
        })
    });
    let even = [Delim::DoubleVert, Delim::Vert]
        .iter()
        .all(|k| stacks.iter().filter(|(_, d, _)| d == k).count() % 2 == 0);
    if !one_row || !even {
        return (glyphs, Vec::new());
    }
    let mut drop = vec![false; glyphs.len()];
    for (keep, _, members) in &mut stacks {
        let top = members
            .iter()
            .filter_map(|&m| glyphs.get(m))
            .map(|h| h.top)
            .min();
        let bottom = members
            .iter()
            .filter_map(|&m| glyphs.get(m))
            .map(|h| h.bottom)
            .max();
        let y = members
            .iter()
            .filter_map(|&m| glyphs.get(m))
            .map(|h| h.y)
            .max();
        if let Some(&first) = members
            .iter()
            .min_by_key(|&&m| glyphs.get(m).map(|h| h.top))
        {
            *keep = first;
        }
        if let (Some(g), Some(top), Some(bottom), Some(y)) = (glyphs.get_mut(*keep), top, bottom, y)
        {
            g.top = top;
            g.bottom = bottom;
            g.y = y;
        }
        for &m in members.iter() {
            if m != *keep
                && let Some(d) = drop.get_mut(m)
            {
                *d = true;
            }
        }
    }
    // 除いたあとの位置に詰め直す。
    let mut new_index = vec![0usize; glyphs.len()];
    let mut next = 0;
    for (i, d) in drop.iter().enumerate() {
        if let Some(n) = new_index.get_mut(i) {
            *n = next;
        }
        if !*d {
            next += 1;
        }
    }
    let mut ordered: Vec<(usize, Delim, Coord)> = stacks
        .iter()
        .filter_map(|(keep, d, _)| glyphs.get(*keep).map(|g| (*keep, *d, g.x)))
        .collect();
    ordered.sort_by_key(|&(_, _, x)| x);
    let mut bars = Vec::with_capacity(ordered.len());
    let mut open = [false, false];
    for (keep, d, _) in ordered {
        let slot = usize::from(d == Delim::Vert);
        let left = !open[slot];
        open[slot] = left;
        bars.push((new_index.get(keep).copied().unwrap_or(keep), d, left));
    }
    let mut i = 0;
    glyphs.retain(|_| {
        let keep = !drop.get(i).copied().unwrap_or(false);
        i += 1;
        keep
    });
    (glyphs, bars)
}
