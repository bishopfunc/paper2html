//! 1 つの数式の字形と Rule を箱（[`Tree`]）に組み上げる（設計書 7 章「TeX の組み立て」の 0〜10）。
//!
//! 分子、分母、添字、根号の中身には、再帰の呼び出しではなく、明示的なスタック（[`Job`] の列）で同じ手順を当てる。
//! 細工した PDF の深い入れ子で、スタックをあふれさせないため（docs/dev/security.md「読み込む PDF の中身」）。
//! 証明の対象ではないので、普通の safe Rust で書く（設計書 4 章「コアの書き方」、15 章 U14）。
//! 書き出しと検査は [`crate::math::tex`] が行う。

use crate::limits;
use crate::math::MathError;
use crate::math::detect::{self, G};
use crate::math::symbols::{self, FontKind, Sym};
use crate::math::tex::{self, Delim, Node, Tree};
use crate::thresholds;
use crate::types::{Coord, Input, MathSpan, Rect};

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
        .filter(|g| !g.ch.is_some_and(symbols::is_space_char) && !g.text.is_empty())
        .collect();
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
    let mut b = Builder {
        glyphs,
        rules,
        tree: Tree {
            nodes: vec![Node::Empty],
            root: 0,
        },
        body,
        display,
        stack: Vec::new(),
    };
    merge_vert_stacks(&mut b.glyphs, body);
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
    // 仕事の深さは仕事を積んだ時点の値で、あとで同じ仕事の中で箱をさらに箱で包む（根号の中の根号、
    // アクセントの付いた箱の添字など）と増えない。そこで、組み上げた木の深さを数え直して上限と比べる。
    if tree_depth(&b.tree) > limits::MAX_MATH_DEPTH {
        return Err(MathError::TooDeep);
    }
    Ok(b.tree)
}

/// 「TeX の組み立て」の 0：cmex10 の縦線（0x0C）を縦に積んだ列を、1 つの縦線の字形にまとめる。
/// TeX は `\left|` を、縦線の字形を伸ばす部品として縦に積んで描く。まとめずに積んだままにすると、
/// 区切りの部品の列として組み立てを打ち切り、まとめる前は（ToUnicode のない PDF で）縦線が空白として抽出から落ちていた
/// （`large.tex` の `\left| \hat{\theta}_{n} - \theta \right|`、2026-12-07）。
fn merge_vert_stacks(glyphs: &mut Vec<G<'_>>, body: Coord) {
    let dx = thresholds::DELIM_STACK_DX.of(body);
    let dy = thresholds::DELIM_STACK_DY.of(body);
    let mut idx: Vec<usize> = (0..glyphs.len())
        .filter(|&k| {
            glyphs
                .get(k)
                .is_some_and(|g| g.kind == FontKind::LargeSymbol && g.text == b"\x0c")
        })
        .collect();
    idx.sort_by_key(|&k| glyphs.get(k).map(|g| (g.x, g.y)));
    let mut remove = vec![false; glyphs.len()];
    // まとめている列の先頭の位置と、列の最後の部品のベースライン。
    let mut head: Option<(usize, Coord)> = None;
    for k in idx {
        let Some(g) = glyphs.get(k).copied() else {
            continue;
        };
        if let Some((h, last_y)) = head
            && let Some(hg) = glyphs.get(h).copied()
            && (i64::from(g.x) - i64::from(hg.x)).abs() <= dx
            && i64::from(g.y) - i64::from(last_y) > 0
            && i64::from(g.y) - i64::from(last_y) <= dy
        {
            if let Some(slot) = glyphs.get_mut(h) {
                slot.top = slot.top.min(g.top);
                slot.bottom = slot.bottom.max(g.bottom);
                slot.y = slot.y.max(g.y);
                slot.right = slot.right.max(g.right);
            }
            if let Some(r) = remove.get_mut(k) {
                *r = true;
            }
            head = Some((h, g.y));
        } else {
            head = Some((k, g.y));
        }
    }
    let mut k = 0;
    glyphs.retain(|_| {
        let keep = !remove.get(k).copied().unwrap_or(false);
        k += 1;
        keep
    });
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
            Kind::Glyph(k) => self.glyphs.get(k).map(|g| symbols::lookup(g.kind, g.text)),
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
                let tall = items
                    .iter()
                    .any(|it| matches!(self.sym(it), Some(Sym::Delim(..))));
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
    /// `\{` より左の要素は、cases の前に置く。cases にしたら真を返す。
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
        self.set(target, Node::Row(children));
        Ok(true)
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
    /// 本文の立体のフォント（CMR を含む）の英字 1 文字の要素か。
    fn upright_letter(&self, it: &Item) -> bool {
        self.glyph_of(it).is_some_and(|g| {
            matches!(g.kind, FontKind::BodyUpright { .. })
                && g.ch.is_some_and(|c| c.is_ascii_alphabetic())
        })
    }

    fn upright_run(&self, items: &[Item], k: usize) -> usize {
        let upright = |it: &Item| {
            self.glyph_of(it).is_some_and(|g| {
                matches!(g.kind, FontKind::BodyUpright { .. })
                    && g.ch.is_some_and(|c| c.is_ascii_alphabetic())
            })
        };
        let mut n = 0;
        while let Some(it) = items.get(k + n) {
            if !upright(it) {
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
            let sup: Vec<Item> = scripts
                .iter()
                .copied()
                .filter(|s| s.baseline < base_ref)
                .collect();
            let sub: Vec<Item> = scripts
                .iter()
                .copied()
                .filter(|s| s.baseline >= base_ref)
                .collect();
            let mut parts = scripts.clone();
            let base_id = match base {
                Some(b) if !b.closed => {
                    // 立体の英字の語の最後の字に付いた添字は、語の全体に付ける（`\mathrm{head}_{1}`）。
                    // 最後の字だけを基準にすると、語が `\mathrm{hea}\mathrm{d}_{1}` に割れるため
                    // （Attention Is All You Need の Multi-Head Attention の式、2026-12-07）。
                    let mut word = vec![b];
                    if self.upright_letter(&b) {
                        while let Some(p) = out.last().copied() {
                            let first = word.first().copied().unwrap_or(b);
                            if p.closed
                                || !self.upright_letter(&p)
                                || i64::from(first.rect.x) - i64::from(p.rect.right())
                                    > thresholds::SPACE_GAP.of(p.size)
                            {
                                break;
                            }
                            word.insert(0, p);
                            out.pop();
                        }
                    }
                    parts.extend(word.iter().copied());
                    match b.kind {
                        Kind::Boxed(id) if word.len() == 1 => id,
                        _ => self.child(word, depth),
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
            let letter = g.ch.is_some_and(|c| c.is_ascii_alphabetic());
            let digit = g.ch.is_some_and(|c| c.is_ascii_digit());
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
                        if k > 0
                            && gap_before
                            && ordinary(k.checked_sub(1).and_then(|p| items.get(p)))
                        {
                            text.push(b' ');
                        }
                        text.extend_from_slice(&word);
                        if gap_after && ordinary(items.get(k + run)) {
                            text.push(b' ');
                        }
                        self.alloc(Node::Text(text))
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
                FontKind::Bold if letter || digit => {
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
                    let entry = match symbols::lookup(g.kind, g.text) {
                        Sym::Char(b) => Entry::Node(self.alloc(Node::Char(b))),
                        Sym::Escaped(b) => Entry::Node(self.alloc(Node::Escaped(b))),
                        Sym::Cmd(name) | Sym::LargeOp(name) => Entry::Node(self.cmd(name)?),
                        Sym::Styled(cmd, b) => {
                            let ch = self.alloc(Node::Char(b));
                            let idx = tex::command_index(cmd).ok_or(MathError::Unsupported)?;
                            Entry::Node(self.alloc(Node::Group(idx, ch)))
                        }
                        Sym::Delim(d, left, size) => Entry::Delim(d, left, size),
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
        for e in entries {
            match e {
                Entry::Node(id) => {
                    if let Some((_, v)) = frames.last_mut() {
                        v.push(id);
                    }
                }
                // 縦線は左右が同じ字形なので、いちばん内側に開いた縦線があれば右、なければ左とする。
                Entry::Delim(Delim::Vert, _, size)
                    if !matches!(frames.last(), Some((Some((Delim::Vert, _)), _))) =>
                {
                    if frames.len() > limits::MAX_MATH_DEPTH {
                        return Err(MathError::TooDeep);
                    }
                    frames.push((Some((Delim::Vert, size)), Vec::new()));
                }
                Entry::Delim(Delim::Vert, _, _) => {
                    let Some((Some((left, _)), inner)) = frames.pop() else {
                        return Err(MathError::Unsupported);
                    };
                    let row = self.alloc(Node::Row(inner));
                    let id = self.alloc(Node::LeftRight(left, row, Delim::Vert));
                    if let Some((_, v)) = frames.last_mut() {
                        v.push(id);
                    }
                }
                Entry::Delim(d, true, size) => {
                    if frames.len() > limits::MAX_MATH_DEPTH {
                        return Err(MathError::TooDeep);
                    }
                    frames.push((Some((d, size)), Vec::new()));
                }
                Entry::Delim(d, false, size) => {
                    if frames.len() > 1 {
                        let Some((Some((left, _)), inner)) = frames.pop() else {
                            return Err(MathError::Unsupported);
                        };
                        let row = self.alloc(Node::Row(inner));
                        let id = self.alloc(Node::LeftRight(left, row, d));
                        if let Some((_, v)) = frames.last_mut() {
                            v.push(id);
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
            if let Some((d, size)) = open {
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
type Frame = (Option<(Delim, symbols::DelimSize)>, Vec<usize>);

/// [`Builder::make_nodes`] の結果の要素。
enum Entry {
    Node(usize),
    Delim(Delim, bool, symbols::DelimSize),
}
