//! 線で描いた証明の終わりの □ を見つける（設計書 7 章「段組みと読み順の復元」の 11）。
//!
//! 担当：コアの文字の流れ。

use crate::lines::vertical_overlap;
use crate::thresholds;
use crate::types::{Coord, Input, Line, LineGroup, Rect};

/// 段落 `group` の最後の行の右に、Rule 4 本で描いた証明の終わりの □（amsthm の `\openbox`）があるか。
///
/// - 入力：検査済みの `input` と、段落の行の列。
/// - 出力：あれば `true`。呼び出し側が段落の終わりに空白と `□` を足す。
///
/// amsthm の `\openbox` は `\vrule` と `\hrule` で描かれ、字形がないので、字形から作る段落からは抜ける
/// （DPO の 5 節の証明の概略、2026-12-07）。
pub fn ends_with_proof_box(input: &Input, group: &LineGroup) -> bool {
    let Some(line) = group.lines.last() else {
        return false;
    };
    let Some(last_right) = line
        .glyphs
        .iter()
        .filter_map(|&gi| input.glyphs.get(gi))
        .map(|g| g.rect().right())
        .max()
    else {
        return false;
    };
    let Some(info) = input.pages.get(line.page) else {
        return false;
    };
    // 行の右で、行の高さの近くにある Rule だけを見る。全部の組を試すと、罫線の多いページで手間が増えるため。
    let reach = thresholds::PROOF_BOX_MAX.of(line.size);
    let slack =
        thresholds::PROOF_BOX_BASELINE.of(line.size) + i64::from(thresholds::PROOF_BOX_ALIGN);
    let top = i64::from(line.baseline) - reach - slack;
    let bottom = i64::from(line.baseline) + slack;
    let near: Vec<Rect> = info
        .rules
        .range()
        .filter_map(|k| input.rules.get(k))
        .map(|r| r.rect)
        .filter(|r| r.x >= last_right && i64::from(r.y) >= top && i64::from(r.bottom()) <= bottom)
        .collect();
    if near.len() < 4 {
        return false;
    }
    outlines(&near)
        .iter()
        .any(|b| fits_line(input, line, last_right, b))
}

/// Rule の列から、縦長の 2 本と横長の 2 本が外周をなす正方形の外寸を集める（手順 11 の 1 つ目の条件）。
fn outlines(rules: &[Rect]) -> Vec<Rect> {
    let tol = i64::from(thresholds::PROOF_BOX_ALIGN);
    let near = |a: Coord, b: Coord| (i64::from(a) - i64::from(b)).abs() <= tol;
    let vertical: Vec<&Rect> = rules.iter().filter(|r| r.h > r.w).collect();
    let horizontal: Vec<&Rect> = rules.iter().filter(|r| r.w > r.h).collect();
    let mut out = Vec::new();
    for l in &vertical {
        for r in &vertical {
            if r.x <= l.x || !near(l.y, r.y) || !near(l.bottom(), r.bottom()) {
                continue;
            }
            let side = |h: &&&Rect| near(h.x, l.x) && near(h.right(), r.right());
            let top = horizontal.iter().find(|h| side(h) && near(h.y, l.y));
            let bottom = horizontal
                .iter()
                .find(|h| side(h) && near(h.bottom(), l.bottom()));
            if let (Some(t), Some(b)) = (top, bottom)
                && t.y < b.y
            {
                let y = l.y.min(t.y);
                out.push(Rect {
                    x: l.x,
                    y,
                    w: r.right().saturating_sub(l.x),
                    h: l.bottom().max(b.bottom()).saturating_sub(y),
                });
            }
        }
    }
    out
}

/// 正方形 `b` が、行 `line` の証明の終わりの □ の大きさと位置にあるか（手順 11 の 2〜4 つ目の条件）。
fn fits_line(input: &Input, line: &Line, last_right: Coord, b: &Rect) -> bool {
    let size = i64::from(line.size);
    let sized = |v: Coord| {
        thresholds::PROOF_BOX_MIN.ge(i64::from(v), size)
            && thresholds::PROOF_BOX_MAX.le(i64::from(v), size)
    };
    if !sized(b.w) || !sized(b.h) {
        return false;
    }
    let drop = (i64::from(b.bottom()) - i64::from(line.baseline)).abs();
    if drop > thresholds::PROOF_BOX_BASELINE.of(line.size) {
        return false;
    }
    if b.x < last_right {
        return false;
    }
    // 行の最後の字形と □ の間に、□ と同じ高さの字形があれば、別の段の □ とみなす。
    let Some(info) = input.pages.get(line.page) else {
        return false;
    };
    !info
        .glyphs
        .range()
        .filter_map(|gi| input.glyphs.get(gi))
        .map(|g| g.rect())
        .any(|r| r.right() > last_right && r.x < b.x && vertical_overlap(&r, b) > 0)
}

#[cfg(test)]
mod tests;
