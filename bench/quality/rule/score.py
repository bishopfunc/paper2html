# /// script
# requires-python = "==3.13.*"
# dependencies = [
#   "pymupdf==2.2",
#   "opencv-python-headless==5.1.0.95",
#   "numpy==2.5.5",
# ]
# ///
"""見た目のベンチマークの、PDF の切り抜き（prepare）とルールの採点（score）。

採点の式と基準の正本は bench/docs/RUBRIC.md、ファイルの受け渡しは bench/docs/quality.md「出力のディレクトリ」と bench/quality/shared/case-types.ts（ADR-0016）。
"""

from __future__ import annotations

import argparse
import difflib
import json
import math
import os
import re
import sys
import time
import unicodedata
from collections import Counter
from concurrent.futures import ProcessPoolExecutor
from dataclasses import dataclass, field
from pathlib import Path
from typing import Any, Literal, NotRequired, TypedDict, cast

import cv2
import numpy as np
from numpy.typing import NDArray

Gray = NDArray[np.uint8]
Bgr = NDArray[np.uint8]
Mask = NDArray[np.uint8]
Box = tuple[float, float, float, float]

# PDF を描く拡大率。viewer は 1 pt を 1.25 × 96/72 CSS px で表示するので、表示と同じ大きさになる（RUBRIC.md「画像の大きさをそろえる」、ADR-0023）。
ZOOM = 1.25 * 96 / 72
# インクとみなすグレースケールの上限。
INK_THRESHOLD = 200
# 位置合わせした画素の差を差とみなす、明るさの差の下限。
PIXEL_DIFF_THRESHOLD = 60
# 紫の枠にする差の輪郭の、面積の下限（px）。字形の縁の数 px のずれを枠にしないため。
MIN_DIFF_AREA = 40
# pair.png の幅の上限。VLM に渡す画像を大きくしすぎないため。
PAIR_MAX_WIDTH = 1600
PAIR_MAX_HEIGHT = 2000

CASE_ID_RE = re.compile(r"^[a-z0-9][a-z0-9-]{0,63}$")
CAPTION_RE = re.compile(r"^(Figure|Table)\s+\d+:")
MODES = ("text", "math", "table", "raster")

# BGR の色（RUBRIC.md「違う部分の印」）。
RED = (0, 0, 255)
ORANGE = (0, 140, 255)
PURPLE = (200, 0, 160)


class WordJson(TypedDict):
    x0: float
    y0: float
    x1: float
    y1: float
    text: str
    # 行末のハイフンで分けた語の前半にだけ付ける（case-types.ts の Word の hyphen）。
    # remove はハイフンを除いて次の語とつなぐ、keep は残してつなぐ。
    hyphen: NotRequired[Literal["remove", "keep"]]


class DiffJson(TypedDict):
    side: Literal["pdf", "render"]
    kind: Literal["missing", "changed", "pixel"]
    box: list[float]
    text: NotRequired[str]


@dataclass
class Case:
    id: str
    category: str
    mode: str
    page: int
    clip: Box
    visual_clip: Box | None
    # 次のページへ続く段落の、続きの部分（ページ、範囲）。PDF の切り抜きは、clip の下に続きを積んで 1 枚にする。
    continuation: tuple[int, Box] | None = None


@dataclass
class Token:
    """比べる単位の語。行末のハイフンでつないだ語は、矩形を 2 つ持つ。"""

    text: str
    boxes: list[Box] = field(default_factory=list)


@dataclass
class Transform:
    """位置合わせした座標から、元の画像の座標への写像。x = (x' - tx) * sx + ox。"""

    sx: float = 1.0
    sy: float = 1.0
    ox: float = 0.0
    oy: float = 0.0
    tx: float = 0.0
    ty: float = 0.0

    def box(self, b: Box) -> Box:
        x0, y0, x1, y1 = b
        return (
            (x0 - self.tx) * self.sx + self.ox,
            (y0 - self.ty) * self.sy + self.oy,
            (x1 - self.tx) * self.sx + self.ox,
            (y1 - self.ty) * self.sy + self.oy,
        )


# ---------------------------------------------------------------- 入力の検査


def _num(v: object, what: str) -> float:
    if isinstance(v, bool) or not isinstance(v, (int, float)) or not math.isfinite(v):
        raise ValueError(f"{what} が数でない")
    return float(v)


def _box(v: object, what: str) -> Box:
    if not isinstance(v, list) or len(cast(list[object], v)) != 4:
        raise ValueError(f"{what} が 4 つの数でない")
    items = cast(list[object], v)
    x0, y0, x1, y1 = (_num(x, what) for x in items)
    if not (x1 > x0 and y1 > y0):
        raise ValueError(f"{what} の幅か高さが正でない")
    return (x0, y0, x1, y1)


def load_cases(benchmark: Path, only: list[str] | None) -> list[Case]:
    """benchmark JSON を読み、検査してケースの列にする。外から来る値なので、id はパスに使う前に形を確かめる。"""
    raw = cast(dict[str, Any], json.loads(benchmark.read_text(encoding="utf-8")))
    cases: list[Case] = []
    for c in cast(list[dict[str, Any]], raw.get("cases", [])):
        cid = c.get("id")
        if not isinstance(cid, str) or not CASE_ID_RE.match(cid):
            raise ValueError(f"ケースの id が不正：{cid!r}")
        mode = c.get("mode")
        if mode not in MODES:
            raise ValueError(f"{cid}：mode が不正：{mode!r}")
        page = c.get("page")
        if not isinstance(page, int) or isinstance(page, bool) or page < 1:
            raise ValueError(f"{cid}：page が不正")
        vc = c.get("visualClip")
        cont = c.get("continuation")
        continuation: tuple[int, Box] | None = None
        if cont is not None:
            if not isinstance(cont, dict):
                raise ValueError(f"{cid}：continuation が不正")
            cpage = cast(dict[str, object], cont).get("page")
            if not isinstance(cpage, int) or isinstance(cpage, bool) or cpage < 1:
                raise ValueError(f"{cid}：continuation.page が不正")
            if mode != "text":
                raise ValueError(f"{cid}：continuation は mode が text のケースにしか書けない")
            continuation = (cpage, _box(cast(dict[str, object], cont).get("clip"), f"{cid}.continuation.clip"))
        cases.append(
            Case(
                id=cid,
                category=str(c.get("category", "")),
                mode=cast(str, mode),
                page=page,
                clip=_box(c.get("clip"), f"{cid}.clip"),
                visual_clip=_box(vc, f"{cid}.visualClip") if vc is not None else None,
                continuation=continuation,
            )
        )
    if len({c.id for c in cases}) != len(cases):
        raise ValueError("ケースの id が重なっている")
    if only:
        known = {c.id for c in cases}
        unknown = [x for x in only if x not in known]
        if unknown:
            raise ValueError(f"benchmark にないケース：{', '.join(unknown)}")
        cases = [c for c in cases if c.id in only]
    return cases


def parse_cases_arg(s: str | None) -> list[str] | None:
    if not s:
        return None
    return [x for x in (p.strip() for p in s.split(",")) if x]


# ---------------------------------------------------------------- 文字列


# NFKC が '-'（U+002D）に変えないハイフン（U+2010 HYPHEN、U+2011 NON-BREAKING HYPHEN）を '-' にする表。
# Unicode の対応表を持つフォントの PDF は、ハイフンをこれらの文字で取り出すことがあり、見た目は同じなので区別しない。
# ハイフンの文字と、同じ記号を表す文字の統一。KaTeX は `\mid` を U+2223（∣）と書き、PDF の文字は U+007C（|）になる（ADR-0025）。
HYPHENS = str.maketrans({"\u2010": "-", "\u2011": "-", "\u2223": "|"})


def nfkc(s: str) -> str:
    """NFKC と、ハイフンの文字の統一。"""
    return unicodedata.normalize("NFKC", s).translate(HYPHENS)


def normalize_text(s: str) -> str:
    """RUBRIC.md の正規化：NFKC（ﬁ、ﬂ などの合字も展開する）、ハイフンの統一、空白の詰め。大文字と小文字、句読点、ダイアクリティカルマークは残す。"""
    s = nfkc(s)
    # NFKC は U+00AD（ソフトハイフン）と幅のない文字を残すので、ここで除く。
    s = re.sub("[­​‌‍⁠﻿]", "", s)
    return " ".join(s.split())


def text_sim(a: str, b: str) -> float:
    """正規化した 2 つの文字列の、文字単位の一致の比。"""
    a, b = normalize_text(a), normalize_text(b)
    if not a and not b:
        return 1.0
    return difflib.SequenceMatcher(None, a, b, autojunk=False).ratio()


def word_f1(a: str, b: str) -> float:
    """正規化した語の多重集合の F1。"""
    ca, cb = Counter(normalize_text(a).split()), Counter(normalize_text(b).split())
    na, nb = sum(ca.values()), sum(cb.values())
    if na == 0 and nb == 0:
        return 1.0
    if na == 0 or nb == 0:
        return 0.0
    common = sum((ca & cb).values())
    if common == 0:
        return 0.0
    p, r = common / nb, common / na
    return 2 * p * r / (p + r)


# 数式の記号の列から除く区切り：空白と、MathML の見えない演算子（関数の適用、見えない積、見えない区切り、見えない和）と、句読点の , ;。
SYMBOL_SEPARATORS_RE = re.compile(r"[\s,;⁡⁢⁣⁤]")


def symbol_text(s: str) -> str:
    return SYMBOL_SEPARATORS_RE.sub("", normalize_text(s))


def ratio_score(r: float) -> float:
    """比 r を max(0, 1 − 2·|log2 r|) にする（font_score と aspect_score の共通の形）。"""
    if not (r > 0 and math.isfinite(r)):
        return 0.0
    return max(0.0, 1.0 - 2.0 * abs(math.log2(r)))


def font_score(font_px: float | None, font_pt: float | None) -> float | None:
    if font_px is None or font_pt is None or font_pt <= 0:
        return None
    return ratio_score(font_px / (font_pt * ZOOM))


def aspect_score(a: Box | None, b: Box | None) -> float:
    """2 つのインクの外接矩形の縦横比の比を、ratio_score にする。どちらかにインクがなければ 0。"""
    if a is None or b is None:
        return 0.0
    ra = (a[2] - a[0]) / (a[3] - a[1])
    rb = (b[2] - b[0]) / (b[3] - b[1])
    return ratio_score(rb / ra)


def count_match_score(a: int, b: int) -> float:
    """本数の一致の比（少ないほう ÷ 多いほう）。両方 0 なら 1。"""
    if a == 0 and b == 0:
        return 1.0
    return min(a, b) / max(a, b)


def row_ratio_score(pdf_rows: int, html_rows: int) -> float:
    """表の行の数の比 r（表示 ÷ PDF）を max(0, 1 − |1 − r|) にする。"""
    if pdf_rows == 0:
        return 1.0 if html_rows == 0 else 0.0
    return max(0.0, 1.0 - abs(1.0 - html_rows / pdf_rows))


# ---------------------------------------------------------------- 行末のハイフン


def mid_line_hyphen_words(lines: list[str]) -> set[str]:
    """行の途中にハイフンを含んで現れた語と、その中の隣り合う 2 つの部分の組（英小文字）を集める。

    行末のハイフンが本来のハイフン（English-to-German）か、語を分けたもの（trans-duction）かを、辞書を持たずに見分けるため。
    English-to-French が行の途中にあれば english-to も集めるので、行末の English- と次の行の to-German はハイフンを残してつなぐ。
    """
    out: set[str] = set()
    for line in lines:
        for token in re.split(r"[^\w-]+", nfkc(line)):
            token = token.strip("-")
            if "-" not in token or "--" in token:
                continue
            parts = token.lower().split("-")
            out.add("-".join(parts))
            for i in range(len(parts) - 1):
                out.add(f"{parts[i]}-{parts[i + 1]}")
    return out


def hyphen_join(line: str, next_line: str, words: set[str]) -> Literal["remove", "keep"] | None:
    """行 line の行末のハイフンを、次の行 next_line とどうつなぐか。つながないなら None。

    ハイフンの前が 2 文字以上の英字で、次の行が小文字で始まるときだけつなぐ。
    """
    line = nfkc(line).rstrip()
    nxt = nfkc(next_line).lstrip()
    if not line.endswith(("-", "­")) or not nxt or not nxt[0].islower():
        return None
    m = re.search(r"([^\W\d_]+)[-­]$", line)
    if m is None or len(m.group(1)) < 2:
        return None
    after = re.match(r"[^\W\d_]+", nxt)
    word = f"{m.group(1)}-{after.group(0) if after else ''}".lower()
    return "keep" if word in words else "remove"


def join_lines(lines: list[str], words: set[str]) -> str:
    """行を空白でつなぐ。行末のハイフンで分けた語は、hyphen_join の決めた形でつなぐ。"""
    out = ""
    for i, line in enumerate(lines):
        if i == 0:
            out = line
            continue
        how = hyphen_join(lines[i - 1], line, words)
        if how == "remove":
            out = out.rstrip()[:-1] + line.lstrip()
        elif how == "keep":
            out = out.rstrip() + line.lstrip()
        else:
            out = out + " " + line
    return out


# 隣の語と続いているとみなす、語の矩形の横の隙間の上限（px）。
# 表示では、リンクや書体の境目で 1 語（[13] など）が別の文字のノードに分かれ、隙間のない矩形の列になる。語の間の空白は 4 px を超える。
TOUCH_GAP_PX = 1.0


def _touching(a: WordJson, b: WordJson) -> bool:
    """b が a と同じ行で、隙間なく右に続くか。"""
    ha, hb = a["y1"] - a["y0"], b["y1"] - b["y0"]
    overlap = min(a["y1"], b["y1"]) - max(a["y0"], b["y0"])
    return overlap > 0.5 * min(ha, hb) and -TOUCH_GAP_PX <= b["x0"] - a["x1"] <= TOUCH_GAP_PX


def tokens_from_words(words: list[WordJson]) -> list[Token]:
    """Word の列を比べる語の列にする。

    hyphen の付いた語は次の語とつなぎ、同じ行で隙間なく続く語は 1 語にまとめる。語は正規化し、空の語は除く。
    """
    out: list[Token] = []
    i = 0
    while i < len(words):
        w = words[i]
        text = w["text"]
        boxes: list[Box] = [(w["x0"], w["y0"], w["x1"], w["y1"])]
        while i + 1 < len(words):
            n = words[i + 1]
            how = words[i].get("hyphen")
            if how is not None:
                stem = text.rstrip()
                text = (stem[:-1] if how == "remove" else stem) + n["text"]
            elif _touching(words[i], n) and text.strip() and n["text"].strip():
                text = text + n["text"]
            else:
                break
            boxes.append((n["x0"], n["y0"], n["x1"], n["y1"]))
            i += 1
        i += 1
        for part in normalize_text(text).split():
            out.append(Token(part, boxes))
    return out


def diff_tokens(pdf: list[Token], render: list[Token]) -> list[DiffJson]:
    """difflib の opcode から、両側の違う語の矩形を作る（delete と insert は missing、replace は changed）。"""
    sm = difflib.SequenceMatcher(None, [t.text for t in pdf], [t.text for t in render], autojunk=False)
    out: list[DiffJson] = []

    def add(side: Literal["pdf", "render"], kind: Literal["missing", "changed"], toks: list[Token]) -> None:
        for t in toks:
            for b in t.boxes:
                out.append({"side": side, "kind": kind, "box": [round(v, 1) for v in b], "text": t.text})

    for op, i1, i2, j1, j2 in sm.get_opcodes():
        if op == "delete":
            add("pdf", "missing", pdf[i1:i2])
        elif op == "insert":
            add("render", "missing", render[j1:j2])
        elif op == "replace":
            add("pdf", "changed", pdf[i1:i2])
            add("render", "changed", render[j1:j2])
    return out


def table_pdf_text(caption: str, caption_words: list[WordJson], body_rows: list[list[WordJson]]) -> str:
    """HTML の表と比べる PDF 側の文字列。本体は行ごとに左から読み、キャプションは PDF の位置（本体の上か下）に置く。

    キャプションの語の縦の中心の平均が、本体の語の縦の中心の平均より下なら、キャプションを本体の後ろにつなぐ。
    表示はキャプションを PDF と同じ側に置くので、いつも前につなぐと、順序の違いだけで文字列の一致の比が下がるため（ADR-0024）。
    """
    body = "\n".join(" ".join(w["text"] for w in r) for r in body_rows)
    if not caption:
        return body
    body_words = [w for r in body_rows for w in r]

    def mean_center(ws: list[WordJson]) -> float:
        return sum((w["y0"] + w["y1"]) / 2 for w in ws) / len(ws)

    below = bool(caption_words and body_words) and mean_center(caption_words) > mean_center(body_words)
    return f"{body}\n{caption}" if below else f"{caption}\n{body}"


def cluster_rows(words: list[WordJson]) -> list[list[WordJson]]:
    """語を y の中心で行に束ねる。中心の差が、語の高さの中央値の半分を超えたら次の行にする。各行は x の順。"""
    if not words:
        return []
    heights = sorted(w["y1"] - w["y0"] for w in words)
    tol = max(1.0, heights[len(heights) // 2] * 0.5)
    ws = sorted(words, key=lambda w: (w["y0"] + w["y1"]) / 2)
    rows: list[list[WordJson]] = []
    centers: list[float] = []
    for w in ws:
        c = (w["y0"] + w["y1"]) / 2
        if rows and abs(c - centers[-1]) <= tol:
            rows[-1].append(w)
            n = len(rows[-1])
            centers[-1] += (c - centers[-1]) / n
        else:
            rows.append([w])
            centers.append(c)
    return [sorted(r, key=lambda w: w["x0"]) for r in rows]


def merge_continuation_rows(rows: list[list[WordJson]]) -> list[list[WordJson]]:
    """セルの中で折り返した行と、縦に結合したまとまりの名前の行を、前の行にまとめる（HTML の表の structure の、PDF の表の行の数）。

    左端の列の横の範囲を、語のいちばん多い行の最初の語の範囲とする。
    その範囲に重なる語がなく、語の数がいちばん多い行の半分以下の行を、前の行の続き（セルの中の折り返し）とみなす。
    左端の列だけが空でほかの列の埋まった行（multirow のまとまりの 2 行目以降）は、表の行として数える（ADR-0024）。
    左端の列だけに語があり、すぐ上とすぐ下の行の左端の列が空の行は、縦に結合したまとまりの名前（multirow）とみなし、
    表の行に数えない（ADR-0024）。ただし、上に続く左端の列が空の行のすぐ上が左端の列だけの行なら、名前をまとまりの
    最初の行に置いた表なので、表の行に数える。
    """
    if not rows:
        return []
    widest = max(rows, key=len)
    c0, c1 = widest[0]["x0"], widest[0]["x1"]

    def in_first_col(r: list[WordJson]) -> bool:
        return any(w["x0"] < c1 and w["x1"] > c0 for w in r)

    def only_first_col(r: list[WordJson]) -> bool:
        return all(w["x0"] < c1 and w["x1"] > c0 for w in r)

    def heading_above(k: int) -> bool:
        # 上に続く、左端の列が空の行のすぐ上が左端の列だけの行なら、上の行はその行を名前にしたまとまり（ADR-0024）。
        j = k - 1
        while j >= 0 and not in_first_col(rows[j]):
            j -= 1
        return j >= 0 and only_first_col(rows[j])

    out: list[list[WordJson]] = []
    for k, r in enumerate(rows):
        continuation = not in_first_col(r) and 2 * len(r) <= len(widest)
        label = (
            only_first_col(r)
            and 0 < k < len(rows) - 1
            and not in_first_col(rows[k - 1])
            and not in_first_col(rows[k + 1])
            and not heading_above(k)
        )
        if out and (continuation or label):
            out[-1] = sorted(out[-1] + r, key=lambda w: w["x0"])
        else:
            out.append(list(r))
    return out


def words_bbox(words: list[WordJson]) -> Box | None:
    """語の矩形の和の外接矩形。語がなければ None。"""
    if not words:
        return None
    return (
        min(w["x0"] for w in words),
        min(w["y0"] for w in words),
        max(w["x1"] for w in words),
        max(w["y1"] for w in words),
    )


def render_table_body_words(words: list[WordJson], caption: str) -> list[WordJson] | None:
    """表示の HTML の表の語から、キャプションの語を除く。キャプションが語の列の頭にも尻にも見つからなければ None。

    表示の語は DOM の順なので、キャプションが表の上にあれば頭に、下にあれば尻に並ぶ。
    キャプションの語の数だけ頭か尻の語をつなぎ、キャプションの文字列との text_sim が 0.9 以上なら、そこをキャプションとみなす。
    隙間なく続く語（「1」と「:」など）は tokens_from_words と同じくまとめてから数える。
    """
    n = len(normalize_text(caption).split())
    if n == 0:
        return list(words)
    groups: list[list[WordJson]] = []
    for i, w in enumerate(words):
        if groups and _touching(words[i - 1], w) and words[i - 1]["text"].strip() and w["text"].strip():
            groups[-1].append(w)
        else:
            groups.append([w])
    groups = [g for g in groups if "".join(x["text"] for x in g).strip()]
    if len(groups) <= n:
        return None

    def text_of(gs: list[list[WordJson]]) -> str:
        return " ".join("".join(x["text"] for x in g) for g in gs)

    if text_sim(text_of(groups[:n]), caption) >= 0.9:
        return [x for g in groups[n:] for x in g]
    if text_sim(text_of(groups[-n:]), caption) >= 0.9:
        return [x for g in groups[:-n] for x in g]
    return None


# ---------------------------------------------------------------- 画像


def read_gray(p: Path) -> Gray:
    img = cv2.imread(str(p), cv2.IMREAD_GRAYSCALE)
    if img is None:
        raise ValueError(f"画像を読めない：{p.name}")
    return cast(Gray, img)


def ink_mask(g: Gray) -> Mask:
    return cast(Mask, (g < INK_THRESHOLD).astype(np.uint8))


def ink_bbox(g: Gray) -> Box | None:
    """インクの外接矩形（x1、y1 は含まない端）。インクがなければ None。"""
    ys, xs = np.nonzero(g < INK_THRESHOLD)
    if xs.size == 0:
        return None
    return (float(xs.min()), float(ys.min()), float(xs.max() + 1), float(ys.max() + 1))


# SSIM の窓の大きさ（px）。インクの近くの範囲を決めるときにも使う。
SSIM_WINDOW = 7


def ssim(a: Gray, b: Gray) -> float:
    """7 × 7 のガウス窓（σ 1.5）の SSIM を、どちらかのインクを窓の大きさで膨張した範囲だけで平均する。a と b は同じ大きさ。

    両方が白の画素の SSIM はちょうど 1 になるので、全体で平均すると、余白の広い画像ほど値が 1 に張り付き、行の欠けも見えなくなる。
    両方にインクがなければ 1。
    """
    if a.shape != b.shape:
        raise ValueError("SSIM の 2 つの画像の大きさが違う")
    x, y = a.astype(np.float64), b.astype(np.float64)
    c1, c2 = (0.01 * 255) ** 2, (0.03 * 255) ** 2
    k, s = (SSIM_WINDOW, SSIM_WINDOW), 1.5
    mx, my = cv2.GaussianBlur(x, k, s), cv2.GaussianBlur(y, k, s)
    sxx = cv2.GaussianBlur(x * x, k, s) - mx * mx
    syy = cv2.GaussianBlur(y * y, k, s) - my * my
    sxy = cv2.GaussianBlur(x * y, k, s) - mx * my
    m = ((2 * mx * my + c1) * (2 * sxy + c2)) / ((mx * mx + my * my + c1) * (sxx + syy + c2))
    ink = (ink_mask(a) | ink_mask(b)).astype(np.uint8)
    roi = cv2.dilate(ink, np.ones((SSIM_WINDOW, SSIM_WINDOW), np.uint8)) > 0
    if not roi.any():
        return 1.0
    return float(np.clip(m[roi].mean(), 0.0, 1.0))


def translate(g: Gray, dx: float, dy: float) -> Gray:
    m = np.array([[1.0, 0.0, dx], [0.0, 1.0, dy]], dtype=np.float64)
    h, w = g.shape
    return cast(Gray, cv2.warpAffine(g, m, (w, h), flags=cv2.INTER_LINEAR, borderValue=255))


def align_translation(ref: Gray, mov: Gray) -> tuple[Gray, float, float]:
    """同じ大きさの mov を ref に平行移動で合わせる（位相限定相関）。返すのは移した画像と、移した量（dx、dy）。

    大きさの 10% を超える移動は、相関の誤りとみなして移さない。
    """
    a = (255 - ref).astype(np.float32)
    b = (255 - mov).astype(np.float32)
    (sx, sy), _resp = cv2.phaseCorrelate(a, b)
    h, w = ref.shape
    if abs(sx) > 0.1 * w or abs(sy) > 0.1 * h:
        return mov, 0.0, 0.0
    return translate(mov, -sx, -sy), -sx, -sy


def resize_to(g: Gray, w: int, h: int) -> Gray:
    interp = cv2.INTER_AREA if g.shape[1] > w else cv2.INTER_LINEAR
    return cast(Gray, cv2.resize(g, (w, h), interpolation=interp))


# 等倍のまま比べる候補を試す、外接矩形の大きさの差の上限（比）。画像の表の比べ方と同じ 15%。
RASTER_SAME_SCALE = 0.15


def align_raster(pdf: Gray, ren: Gray) -> tuple[Gray, float, float, float, float]:
    """インクの外接矩形で切り出した図の表示 ren を、PDF の pdf に合わせる（RUBRIC.md「`raster` の `ssim` と `diff_area`」）。

    倍率は、外接矩形の大きさの比で伸ばす場合と、等倍のまま白で埋める場合の 2 つを試し、`ssim` の大きいほうをとる。
    表示は PDF の切り抜きと同じ倍率で描かれ、外接矩形の 1〜2 px の差は縁の字形の濃さの違いで生じるので、
    大きさの比で伸ばすと全体を 0.3% ほど再標本化して細い線と小さな文字がぼけ、図が同じでも `ssim` が大きく下がるため（ADR-0026）。
    返すのは、位置合わせした画像、移した量（dx、dy）、表示から PDF への倍率（sx、sy）。
    """
    ch, cw = pdf.shape
    stretched, dx, dy = align_translation(pdf, resize_to(ren, cw, ch))
    best = (stretched, dx, dy, ren.shape[1] / cw, ren.shape[0] / ch)
    if abs(ren.shape[1] / cw - 1) <= RASTER_SAME_SCALE and abs(ren.shape[0] / ch - 1) <= RASTER_SAME_SCALE:
        same, sdx, sdy = align_translation(pdf, fit_canvas(ren, cw, ch))
        if ssim(pdf, same) > ssim(pdf, stretched):
            best = (same, sdx, sdy, 1.0, 1.0)
    return best



def fit_canvas(g: Gray, w: int, h: int) -> Gray:
    """g を左上に置き、w × h に白で埋めるか切る（倍率は変えない）。"""
    out = np.full((h, w), 255, np.uint8)
    hh, ww = min(h, g.shape[0]), min(w, g.shape[1])
    out[:hh, :ww] = g[:hh, :ww]
    return cast(Gray, out)


@dataclass
class PixelDiff:
    diff_area: float
    boxes: list[Box]


def pixel_diff(a: Gray, b: Gray) -> PixelDiff:
    """位置合わせした同じ大きさの 2 枚の差。

    少しぼかしてから明るさの差を 2 値にし、3 × 3 の開き（収縮してから膨張）で字形の縁の 1 px の差を消す。
    diff_area は、残った差の面積を、2 枚のインクの和の面積で割った比にする（白の余白の広さで比が薄まらないため）。
    枠は、残った差を膨張して近いものをまとめ、面積の小さい輪郭を除いてから外接矩形にする。
    """
    ba = cv2.GaussianBlur(a, (3, 3), 0)
    bb = cv2.GaussianBlur(b, (3, 3), 0)
    d = cv2.absdiff(ba, bb)
    mask = (d > PIXEL_DIFF_THRESHOLD).astype(np.uint8)
    k3 = np.ones((3, 3), np.uint8)
    mask = cv2.morphologyEx(mask, cv2.MORPH_OPEN, k3)
    ink = int(np.count_nonzero(ink_mask(a) | ink_mask(b)))
    area = float(np.count_nonzero(mask)) / ink if ink > 0 else 0.0
    grouped = cv2.dilate(mask, np.ones((5, 5), np.uint8), iterations=2)
    contours, _ = cv2.findContours(grouped, cv2.RETR_EXTERNAL, cv2.CHAIN_APPROX_SIMPLE)
    boxes: list[Box] = []
    for c in contours:
        if cv2.contourArea(c) < MIN_DIFF_AREA:
            continue
        x, y, w, h = cv2.boundingRect(c)
        boxes.append((float(x), float(y), float(x + w), float(y + h)))
    return PixelDiff(min(1.0, area), boxes)


def count_hrules(g: Gray) -> int:
    """横の罫線の本数。インクを、幅の 1/3 の横長の要素で開いて罫線だけを残し、縦に続く行を 1 本と数える。"""
    m = ink_mask(g)
    w = max(10, g.shape[1] // 3)
    kernel = cv2.getStructuringElement(cv2.MORPH_RECT, (w, 1))
    lines = cv2.morphologyEx(m, cv2.MORPH_OPEN, kernel)
    rows = np.any(lines > 0, axis=1)
    count, prev = 0, False
    for r in rows.tolist():
        if r and not prev:
            count += 1
        prev = bool(r)
    return count


def locate(haystack: Gray, needle: Gray) -> tuple[int, int] | None:
    """needle（haystack から切り出した画像）が haystack のどこにあるか。1/4 に縮めて探し、元の大きさの近くで詰める。"""
    hh, hw = haystack.shape
    nh, nw = needle.shape
    if nh > hh or nw > hw:
        return None
    f = 4 if min(nh, nw) >= 64 else 1
    hs = cv2.resize(haystack, (max(1, hw // f), max(1, hh // f)), interpolation=cv2.INTER_AREA)
    ns = cv2.resize(needle, (max(1, nw // f), max(1, nh // f)), interpolation=cv2.INTER_AREA)
    r = cv2.matchTemplate(hs, ns, cv2.TM_SQDIFF)
    _, _, (mx, my), _ = cv2.minMaxLoc(r)
    x0, y0 = max(0, mx * f - f), max(0, my * f - f)
    x1, y1 = min(hw - nw, mx * f + f), min(hh - nh, my * f + f)
    region = haystack[y0 : y1 + nh, x0 : x1 + nw]
    r2 = cv2.matchTemplate(region, needle, cv2.TM_SQDIFF)
    _, _, (bx, by), _ = cv2.minMaxLoc(r2)
    return (x0 + bx, y0 + by)


def body_bbox(g: Gray) -> Box | None:
    """別行数式の本体のインクの外接矩形。右端に式の番号「(n)」があれば除く。インクがなければ None。

    viewer は式を段の中央に、番号を段の右端に置くので、本体から番号までの隙間は段の幅で変わる。
    隙間を含めて比べると、同じ式でも縦横比と形がずれるので、番号を切り分けて本体どうしで比べる（RUBRIC.md「mode ごとの重み」）。
    外接矩形の中でいちばん広いインクのない列の幅がインクの高さの 2 倍を超え、その右のインクの幅がインクの高さの 1.5 倍より狭いとき、番号とみなす。
    """
    bb = ink_bbox(g)
    if bb is None:
        return None
    x0, y0, x1, y1 = (int(v) for v in bb)
    h = y1 - y0
    cols = np.any(g[y0:y1, x0:x1] < INK_THRESHOLD, axis=0).tolist()
    best_start, best_len, run_start = -1, 0, -1
    for i, has_ink in enumerate(cols):
        if not has_ink:
            if run_start < 0:
                run_start = i
            if i - run_start + 1 > best_len:
                best_start, best_len = run_start, i - run_start + 1
        else:
            run_start = -1
    if best_len <= 2 * h:
        return bb
    right_width = len(cols) - (best_start + best_len)
    if right_width >= 1.5 * h:
        return bb
    left = g[y0:y1, x0 : x0 + best_start]
    lb = ink_bbox(cast(Gray, left))
    if lb is None:
        return bb
    return (x0 + lb[0], y0 + lb[1], x0 + lb[2], y0 + lb[3])


# 式の番号の語（`(7)`、`(3a)`、`(A.1)`）。
EQUATION_NUMBER_RE = re.compile(r"^\([0-9A-Za-z.]+\)$")


def math_body_bbox(g: Gray, words: list[WordJson]) -> Box | None:
    """別行数式の本体のインクの外接矩形。いちばん右の語が式の番号「(n)」なら、その語の横の範囲（左右 2 px の余裕）のインクを除く。

    番号の語がなければ body_bbox（インクのない列の幅から番号を推し量る）に戻す。
    body_bbox は、背の高い式で本体と番号の隙間がインクの高さの 2 倍に届かず、番号を本体に含めることがある（ADR-0025）。
    """
    texts = [w for w in words if w["text"].strip()]
    if texts:
        last = max(texts, key=lambda w: w["x1"])
        if EQUATION_NUMBER_RE.match(last["text"].strip()):
            h = g.copy()
            x0 = max(0, int(math.floor(last["x0"])) - 2)
            x1 = min(g.shape[1], int(math.ceil(last["x1"])) + 2)
            h[:, x0:x1] = 255
            bb = ink_bbox(cast(Gray, h))
            if bb is not None:
                return bb
    return body_bbox(g)


# shape_sim の前処理のぼかし（px）。字形の線（1〜2 px）の位置が 1 px ずれただけで SSIM が大きく下がるのを和らげる。
SHAPE_BLUR_SIGMA = 1.0
# shape_sim の、上下にずらして探す幅（px）。
SHAPE_TILE_DY = 2


def math_shape_sim(pdf: Gray, ren: Gray, pa: Box, ra: Box) -> float:
    """math の shape_sim（RUBRIC.md、ADR-0025）。

    両方を本体の外接矩形で切り、表示を PDF の切り抜きと同じ幅と高さに拡縮する（縦横比の違いは aspect_score が測る）。
    両方を σ 1 px でぼかし、PDF の切り抜きを幅が高さの 2 倍（24 px 以上）の区画に分け、区画ごとに、表示の同じ位置から
    左右に区画の幅の 4 分の 1、上下に 2 px までずらした中で最も高い ssim をとり、PDF の区画のインクの画素数で重み付けて平均する。
    KaTeX と TeX では字の間の空きが少しずつ違い、横に長い式の右のほうほど字が数 px ずれるため、式の全体を 1 回の ssim で比べると、
    同じ式でも 0.2〜0.4 にしかならなかった（ADR-0025）。
    """
    px0, py0, px1, py1 = (int(v) for v in pa)
    rx0, ry0, rx1, ry1 = (int(v) for v in ra)
    pc = pdf[py0:py1, px0:px1]
    rc0 = ren[ry0:ry1, rx0:rx1]
    if pc.size == 0 or rc0.size == 0:
        return 0.0
    h, w = pc.shape
    rc = resize_to(cast(Gray, rc0), w, h)
    k = int(2 * round(3 * SHAPE_BLUR_SIGMA) + 1)
    pb = cast(Gray, cv2.GaussianBlur(pc, (k, k), SHAPE_BLUR_SIGMA))
    rb = cast(Gray, cv2.GaussianBlur(rc, (k, k), SHAPE_BLUR_SIGMA))
    dy = SHAPE_TILE_DY
    pad = np.full((dy, w), 255, np.uint8)
    rbp = np.vstack([pad, rb, pad])
    tile = max(2 * h, 24)
    reach = tile // 4
    values: list[float] = []
    weights: list[int] = []
    x = 0
    while x < w:
        x1 = min(w, x + tile)
        pt = cast(Gray, pb[:, x:x1])
        ink = int((pc[:, x:x1] < INK_THRESHOLD).sum())
        if ink > 0:
            best = 0.0
            for oy in range(2 * dy + 1):
                for dx in range(-reach, reach + 1):
                    a, b = x + dx, x1 + dx
                    if a < 0 or b > w:
                        continue
                    best = max(best, ssim(pt, cast(Gray, rbp[oy : oy + h, a:b])))
            values.append(best)
            weights.append(ink)
        x = x1
    if not weights:
        return 1.0
    return float(np.average(values, weights=weights))


def crop_ink_scaled(
    pdf: Gray, ren: Gray, pa: Box | None = None, ra: Box | None = None
) -> tuple[Gray, Gray, Transform, Transform] | None:
    """math の shape_sim の前処理。両方のインクを外接矩形で切り、表示を PDF の高さに合わせて縮め、横を白で埋めて同じ幅にする。

    pa と ra を渡せば、インクの外接矩形の代わりにその矩形で切る（式の番号を除いた本体など）。
    別行数式のインクの高さは 20〜80 px と低く、外接矩形の 1 px の丸めで倍率が数 % ずれ、横に長い式では右端で十数 px ずれる。
    そのため、高さから求めた倍率の ±4% を 1% 刻みで試し、SSIM のいちばん高い倍率を使う（RUBRIC.md の shape_sim）。
    """
    if pa is None:
        pa = ink_bbox(pdf)
    if ra is None:
        ra = ink_bbox(ren)
    if pa is None or ra is None:
        return None
    px0, py0, px1, py1 = (int(v) for v in pa)
    rx0, ry0, rx1, ry1 = (int(v) for v in ra)
    pc = pdf[py0:py1, px0:px1]
    rc = ren[ry0:ry1, rx0:rx1]
    h = pc.shape[0]
    base = h / rc.shape[0]
    best: tuple[float, Gray, Gray, float] | None = None
    for k in range(-4, 5):
        s = base * (1 + 0.01 * k)
        rw = max(1, round(rc.shape[1] * s))
        rh = max(1, round(rc.shape[0] * s))
        rcs = resize_to(rc, rw, rh)
        w = max(pc.shape[1], rw)
        hh = max(h, rh)
        pp = np.full((hh, w), 255, np.uint8)
        rp = np.full((hh, w), 255, np.uint8)
        pp[:h, : pc.shape[1]] = pc
        rp[:rh, :rw] = rcs
        v = ssim(cast(Gray, pp), cast(Gray, rp))
        if best is None or v > best[0]:
            best = (v, cast(Gray, pp), cast(Gray, rp), s)
    assert best is not None
    _, pp_b, rp_b, s_b = best
    return (pp_b, rp_b, Transform(ox=px0, oy=py0), Transform(sx=1 / s_b, sy=1 / s_b, ox=rx0, oy=ry0))


# ---------------------------------------------------------------- 印と pair.png


def draw_boxes(img: Bgr, items: list[tuple[Box, tuple[int, int, int]]]) -> Bgr:
    """枠を 2 px の線と、半透明の塗りで描く。"""
    if not items:
        return img
    overlay = img.copy()
    h, w = img.shape[:2]
    rects: list[tuple[int, int, int, int, tuple[int, int, int]]] = []
    for (x0, y0, x1, y1), color in items:
        a = (max(0, int(math.floor(x0)) - 1), max(0, int(math.floor(y0)) - 1))
        b = (min(w - 1, int(math.ceil(x1)) + 1), min(h - 1, int(math.ceil(y1)) + 1))
        if b[0] <= a[0] or b[1] <= a[1]:
            continue
        rects.append((a[0], a[1], b[0], b[1], color))
        cv2.rectangle(overlay, a, b, color, thickness=-1)
    out = cv2.addWeighted(overlay, 0.18, img, 0.82, 0)
    for x0, y0, x1, y1, color in rects:
        cv2.rectangle(out, (x0, y0), (x1, y1), color, thickness=2)
    return cast(Bgr, out)


def annotate(src: Path, dst: Path, diffs: list[DiffJson], side: str) -> None:
    img = cv2.imread(str(src), cv2.IMREAD_COLOR)
    if img is None:
        return
    color = {"missing": RED, "changed": ORANGE, "pixel": PURPLE}
    items = [(cast(Box, tuple(d["box"])), color[d["kind"]]) for d in diffs if d["side"] == side]
    cv2.imwrite(str(dst), draw_boxes(cast(Bgr, img), items))


def _label(img: Bgr, text: str, x: int, y: int, scale: float = 0.9) -> None:
    cv2.putText(img, text, (x, y), cv2.FONT_HERSHEY_SIMPLEX, scale, (40, 40, 40), 2, cv2.LINE_AA)


def make_pair(pdf_png: Path, render_png: Path | None, dst: Path) -> None:
    """左に PDF、右に表示を、白の背景に並べ、上に見出しを付ける。cv2 は ASCII の字しか描けないので、見出しは PDF と HTML にする。"""
    left = cv2.imread(str(pdf_png), cv2.IMREAD_COLOR)
    if left is None:
        raise ValueError("pdf.png を読めない")
    right = cv2.imread(str(render_png), cv2.IMREAD_COLOR) if render_png is not None else None
    if right is None:
        right = np.full((max(120, left.shape[0]), max(320, left.shape[1]), 3), 255, np.uint8)
        _label(cast(Bgr, right), "NOT FOUND in HTML", 16, 60, 0.8)
    gap, header, margin = 32, 44, 16
    h = max(left.shape[0], right.shape[0])
    w = margin + left.shape[1] + gap + right.shape[1] + margin
    canvas = np.full((header + h + margin, w, 3), 255, np.uint8)
    lx, rx = margin, margin + left.shape[1] + gap
    canvas[header : header + left.shape[0], lx : lx + left.shape[1]] = left
    canvas[header : header + right.shape[0], rx : rx + right.shape[1]] = right
    # 画像の端が白の背景に溶けないよう、薄い灰色の枠で囲む。
    cv2.rectangle(canvas, (lx - 1, header - 1), (lx + left.shape[1], header + left.shape[0]), (200, 200, 200), 1)
    cv2.rectangle(canvas, (rx - 1, header - 1), (rx + right.shape[1], header + right.shape[0]), (200, 200, 200), 1)
    _label(cast(Bgr, canvas), "PDF", lx, 32)
    _label(cast(Bgr, canvas), "HTML", rx, 32)
    s = min(1.0, PAIR_MAX_WIDTH / canvas.shape[1], PAIR_MAX_HEIGHT / canvas.shape[0])
    if s < 1.0:
        canvas = cv2.resize(
            canvas, (round(canvas.shape[1] * s), round(canvas.shape[0] * s)), interpolation=cv2.INTER_AREA
        )
    cv2.imwrite(str(dst), canvas)


# ---------------------------------------------------------------- prepare


def _weighted_median(pairs: list[tuple[float, int]]) -> float | None:
    pairs = sorted((v, n) for v, n in pairs if n > 0)
    total = sum(n for _, n in pairs)
    if total == 0:
        return None
    acc = 0
    for v, n in pairs:
        acc += n
        if acc * 2 >= total:
            return v
    return pairs[-1][0]


def _extract_segment(
    page: Any, clip_box: Box, hyphen_words: set[str], y_offset: float
) -> tuple[list[list[tuple[str, Box]]], list[tuple[WordJson, Box]], list[tuple[float, int]]]:
    """1 つの範囲の、ブロックごとの行、語（px の座標と PDF の pt の矩形）、字の大きさを読む。y_offset は積んだ画像の中での上端（px）。"""
    import pymupdf

    clip = pymupdf.Rect(*clip_box)
    info = page.get_text("dict", clip=clip)
    blocks_lines: list[list[tuple[str, Box]]] = []
    sizes: list[tuple[float, int]] = []
    for b in info["blocks"]:
        if b.get("type") != 0:
            continue
        lines: list[tuple[str, Box]] = []
        for ln in b["lines"]:
            t = "".join(s["text"] for s in ln["spans"])
            for s in ln["spans"]:
                sizes.append((round(float(s["size"]), 2), len(s["text"].replace(" ", ""))))
            if t.strip():
                lines.append((t, cast(Box, tuple(ln["bbox"]))))
        if lines:
            blocks_lines.append(lines)

    def to_px(x: float, y: float) -> tuple[float, float]:
        return (round((x - clip.x0) * ZOOM, 1), round((y - clip.y0) * ZOOM + y_offset, 1))

    raw_words = page.get_text("words", clip=clip, sort=False)
    words: list[tuple[WordJson, Box]] = []
    for i, w in enumerate(raw_words):
        x0, y0, x1, y1, t = float(w[0]), float(w[1]), float(w[2]), float(w[3]), str(w[4])
        px0, py0 = to_px(x0, y0)
        px1, py1 = to_px(x1, y1)
        word: WordJson = {"x0": px0, "y0": py0, "x1": px1, "y1": py1, "text": t}
        # 行末の語（次の語が次の行にある）で、ハイフンで終わるものに、つなぎ方を付ける。
        if i + 1 < len(raw_words):
            n = raw_words[i + 1]
            same_block_next_line = (n[5], n[6]) != (w[5], w[6]) and n[5] == w[5]
            if same_block_next_line:
                how = hyphen_join(t, str(n[4]), hyphen_words)
                if how is not None:
                    word["hyphen"] = how
        words.append((word, (x0, y0, x1, y1)))
    return blocks_lines, words, sizes


def _stack_png(parts: list[bytes], dst: Path) -> None:
    """PNG を上から順に積み、幅の足りないものは右を白で埋めて 1 枚にする。"""
    imgs = [cv2.imdecode(np.frombuffer(b, np.uint8), cv2.IMREAD_COLOR) for b in parts]
    w = max(i.shape[1] for i in imgs)
    padded = [cv2.copyMakeBorder(i, 0, 0, 0, w - i.shape[1], cv2.BORDER_CONSTANT, value=(255, 255, 255)) for i in imgs]
    cv2.imwrite(str(dst), np.vstack(padded))


def prepare_case(doc: Any, case: Case, out: Path, hyphen_words: set[str]) -> None:
    import pymupdf

    pages = [case.page] + ([case.continuation[0]] if case.continuation is not None else [])
    for pn in pages:
        if pn > doc.page_count:
            raise ValueError(f"page {pn} が PDF のページ数 {doc.page_count} を超える")
    page = doc[case.page - 1]
    d = out / "cases" / case.id
    d.mkdir(parents=True, exist_ok=True)
    mat = pymupdf.Matrix(ZOOM, ZOOM)
    main_pix = page.get_pixmap(matrix=mat, clip=pymupdf.Rect(*case.clip), alpha=False)
    if case.visual_clip is not None:
        page.get_pixmap(matrix=mat, clip=pymupdf.Rect(*case.visual_clip), alpha=False).save(str(d / "pdf-visual.png"))

    blocks_lines, seg_words, sizes = _extract_segment(page, case.clip, hyphen_words, 0.0)
    if case.continuation is not None:
        cpage = doc[case.continuation[0] - 1]
        cont_pix = cpage.get_pixmap(matrix=mat, clip=pymupdf.Rect(*case.continuation[1]), alpha=False)
        _stack_png([main_pix.tobytes("png"), cont_pix.tobytes("png")], d / "pdf.png")
        c_lines, c_words, c_sizes = _extract_segment(cpage, case.continuation[1], hyphen_words, float(main_pix.height))
        # ページをまたぐ段落は、前のページの最後のブロックと次のページの最初のブロックを 1 つの段落としてつなぐ。
        if blocks_lines and c_lines:
            blocks_lines[-1] = blocks_lines[-1] + c_lines[0]
            c_lines = c_lines[1:]
        blocks_lines += c_lines
        # 続きの部分の語の矩形は、キャプションの判定（前のページの pt の座標）に使わないよう、遠くに置く。
        seg_words += [(w, (-1e9, -1e9, -1e9, -1e9)) for w, _ in c_words]
        sizes += c_sizes
    else:
        main_pix.save(str(d / "pdf.png"))

    text = "\n".join(join_lines([t for t, _ in ls], hyphen_words) for ls in blocks_lines)

    captions: list[str] = []
    caption_boxes: list[Box] = []
    for ls in blocks_lines:
        start = next((i for i, (t, _) in enumerate(ls) if CAPTION_RE.match(t.strip())), None)
        if start is None:
            continue
        captions.append(join_lines([t for t, _ in ls[start:]], hyphen_words))
        caption_boxes.extend(bx for _, bx in ls[start:])

    words: list[WordJson] = []
    caption_idx: list[int] = []
    for word, (x0, y0, x1, y1) in seg_words:
        cx, cy = (x0 + x1) / 2, (y0 + y1) / 2
        if any(b[0] <= cx <= b[2] and b[1] <= cy <= b[3] for b in caption_boxes):
            caption_idx.append(len(words))
        words.append(word)

    pdf_json: dict[str, Any] = {
        "text": text,
        "words": words,
        "fontSizePt": _weighted_median(sizes),
        "captionText": " ".join(captions) if captions else None,
        # pdf.json の captionWordIndices：キャプションの行にある語の番号。表の行の数からキャプションの行を除くために使う。
        "captionWordIndices": caption_idx,
    }
    (d / "pdf.json").write_text(json.dumps(pdf_json, ensure_ascii=False), encoding="utf-8")


def cmd_prepare(args: argparse.Namespace) -> int:
    import pymupdf

    t0 = time.perf_counter()
    cases = load_cases(Path(args.benchmark), parse_cases_arg(args.cases))
    out = Path(args.out)
    doc = pymupdf.open(args.pdf)
    hyphen_words = mid_line_hyphen_words([ln for p in doc for ln in cast(str, p.get_text("text")).splitlines()])
    failed = 0
    for c in cases:
        try:
            prepare_case(doc, c, out, hyphen_words)
        except Exception as e:  # 1 つのケースの失敗で全体を止めない。score が失敗の metrics.json を書く。
            failed += 1
            print(f"prepare: {c.id} で失敗した：{type(e).__name__}: {e}", file=sys.stderr)
    ms = (time.perf_counter() - t0) * 1000
    print(f"prepare: {len(cases) - failed}/{len(cases)} ケース, {ms:.0f} ms")
    return 0


# ---------------------------------------------------------------- score

METRIC_KEYS: dict[str, tuple[str, ...]] = {
    "text": ("text_sim", "word_f1", "font_score"),
    "math": ("symbol_sim", "shape_sim", "aspect_score"),
    "table": ("text_sim", "structure", "visual"),
    "raster": ("ssim", "diff_area", "aspect_score", "caption_sim"),
}


def rule_score(mode: str, m: dict[str, float]) -> float:
    """RUBRIC.md「mode ごとの重み」。"""
    if mode == "text":
        s = 0.60 * m["text_sim"] + 0.25 * m["word_f1"] + 0.15 * m["font_score"]
    elif mode == "math":
        s = 0.40 * m["symbol_sim"] + 0.35 * m["shape_sim"] + 0.25 * m["aspect_score"]
    elif mode == "table":
        s = 0.50 * m["text_sim"] + 0.30 * m["structure"] + 0.20 * m["visual"]
    elif mode == "raster":
        s = 0.50 * m["ssim"] + 0.20 * (1 - m["diff_area"]) + 0.15 * m["aspect_score"] + 0.15 * m["caption_sim"]
    else:
        raise ValueError(f"mode が不正：{mode}")
    return round_half_up_1(100 * s)


def round_half_up_1(x: float) -> float:
    """小数第 1 位への四捨五入。report.ts の round1（Math.round(10x) / 10）と同じ丸め方にする（RUBRIC.md「総合の点と評価」）。"""
    return math.floor(x * 10 + 0.5) / 10


def _words(v: object) -> list[WordJson]:
    """JSON の語の列を検査する。形の合わない語は捨てる。"""
    out: list[WordJson] = []
    if not isinstance(v, list):
        return out
    for w in cast(list[object], v):
        if not isinstance(w, dict):
            continue
        wd = cast(dict[str, Any], w)
        try:
            word: WordJson = {
                "x0": _num(wd.get("x0"), "x0"),
                "y0": _num(wd.get("y0"), "y0"),
                "x1": _num(wd.get("x1"), "x1"),
                "y1": _num(wd.get("y1"), "y1"),
                "text": str(wd.get("text", "")),
            }
        except ValueError:
            continue
        if wd.get("hyphen") in ("remove", "keep"):
            word["hyphen"] = wd["hyphen"]
        out.append(word)
    return out


def _str(v: object) -> str:
    return v if isinstance(v, str) else ""


def _opt_num(v: object) -> float | None:
    try:
        return _num(v, "")
    except ValueError:
        return None


def pixel_diffs(pd: PixelDiff, tp: Transform, tr: Transform | None) -> list[DiffJson]:
    out: list[DiffJson] = []
    for b in pd.boxes:
        out.append({"side": "pdf", "kind": "pixel", "box": [round(v, 1) for v in tp.box(b)]})
        if tr is not None:
            out.append({"side": "render", "kind": "pixel", "box": [round(v, 1) for v in tr.box(b)]})
    return out


def _outside(words: list[WordJson], region: Box | None) -> list[WordJson]:
    if region is None:
        return words
    x0, y0, x1, y1 = region
    return [w for w in words if not (x0 <= (w["x0"] + w["x1"]) / 2 <= x1 and y0 <= (w["y0"] + w["y1"]) / 2 <= y1)]


def score_case(case: Case, out: Path) -> dict[str, Any]:
    d = out / "cases" / case.id
    notes: list[str] = []
    diffs: list[DiffJson] = []
    metrics: dict[str, float] = {}
    pdf = cast(dict[str, Any], json.loads((d / "pdf.json").read_text(encoding="utf-8")))
    render_path = d / "render.json"
    render: dict[str, Any] = {}
    if render_path.exists():
        render = cast(dict[str, Any], json.loads(render_path.read_text(encoding="utf-8")))
    else:
        notes.append("render.json がない")
    found = render.get("found") is True and (d / "render.png").exists()
    result: dict[str, Any] = {"id": case.id, "category": case.category, "mode": case.mode, "found": found}

    pdf_png, ren_png = d / "pdf.png", d / "render.png"
    if not found:
        if render_path.exists():
            err = _str(render.get("error"))
            notes.append("表示に見つからない" + (f"（{err[:200]}）" if err else ""))
        annotate(pdf_png, d / "pdf-annotated.png", [], "pdf")
        make_pair(pdf_png, None, d / "pair.png")
        result.update(metrics={k: 0.0 for k in METRIC_KEYS[case.mode]}, ruleScore=0.0, diffs=[], notes=notes)
        return result

    pdf_text, ren_text = _str(pdf.get("text")), _str(render.get("text"))
    pdf_words, ren_words = _words(pdf.get("words")), _words(render.get("words"))
    pdf_g, ren_g = read_gray(pdf_png), read_gray(ren_png)
    ren_visual_png = d / "render-visual.png"

    if case.mode == "text":
        metrics["text_sim"] = text_sim(pdf_text, ren_text)
        metrics["word_f1"] = word_f1(pdf_text, ren_text)
        fs = font_score(_opt_num(render.get("fontSizePx")), _opt_num(pdf.get("fontSizePt")))
        if fs is None:
            notes.append("字の大きさが分からないので font_score を 0 にした")
        metrics["font_score"] = fs if fs is not None else 0.0
        diffs += diff_tokens(tokens_from_words(pdf_words), tokens_from_words(ren_words))

    elif case.mode == "math":
        ren_math = _str(render.get("mathText")) + _str(render.get("equationNumber"))
        if not ren_math:
            notes.append("表示に KaTeX の MathML がない")
        metrics["symbol_sim"] = text_sim(symbol_text(pdf_text), symbol_text(ren_math))
        rg = read_gray(ren_visual_png) if ren_visual_png.exists() else ren_g
        # 表示の語の位置は render.png の座標なので、render-visual.png を使うときは語から番号を探さない。
        pb = math_body_bbox(pdf_g, pdf_words)
        rb = math_body_bbox(rg, ren_words if rg is ren_g else [])
        if pb != ink_bbox(pdf_g):
            notes.append("PDF の式の番号を除いて比べた")
        if rb != ink_bbox(rg):
            notes.append("表示の式の番号を除いて比べた")
        metrics["aspect_score"] = aspect_score(pb, rb)
        prepped = crop_ink_scaled(pdf_g, rg, pb, rb)
        if prepped is None or pb is None or rb is None:
            notes.append("どちらかにインクがないので shape_sim を 0 にした")
            metrics["shape_sim"] = 0.0
        else:
            pp, rp, tp, tr = prepped
            metrics["shape_sim"] = math_shape_sim(pdf_g, rg, pb, rb)
            if rg is not ren_g:
                tr = _shift_into(tr, ren_g, rg)
            diffs += pixel_diffs(pixel_diff(pp, rp), tp, tr)

    elif case.mode == "table":
        table = render.get("table")
        rows = cast(dict[str, Any], table).get("rows") if isinstance(table, dict) else None
        cap_idx = {i for i in pdf.get("captionWordIndices", []) if isinstance(i, int)}
        body_words = [w for i, w in enumerate(pdf_words) if i not in cap_idx]
        if isinstance(rows, list):
            html_rows = cast(list[list[object]], rows)
            pdf_rows = cluster_rows(body_words)
            # 表は PyMuPDF の読み順が列ごとになることがあるので、行に束ねて左から読んだ文字列で比べる。
            cap = _str(pdf.get("captionText"))
            cap_words = [w for i, w in enumerate(pdf_words) if i in cap_idx]
            metrics["text_sim"] = text_sim(table_pdf_text(cap, cap_words, pdf_rows), ren_text)
            # 行の数は、セルの中で折り返した文字の行を前の行にまとめた、表の行で数える。
            table_rows = merge_continuation_rows(pdf_rows)
            metrics["structure"] = row_ratio_score(len(table_rows), len(html_rows))
            notes.append(f"行の数：PDF {len(table_rows)}、表示 {len(html_rows)}")
            # 縦横比は、表示で段の幅に組み直されるキャプションを除いた、表の本体の語の外接矩形どうしで比べる。
            ren_body = render_table_body_words(ren_words, _str(render.get("captionText")))
            if ren_body is not None and body_words and ren_body:
                metrics["visual"] = aspect_score(words_bbox(body_words), words_bbox(ren_body))
            else:
                notes.append("表示のキャプションの語を切り分けられないので、visual はインク全体の縦横比で比べた")
                metrics["visual"] = aspect_score(ink_bbox(pdf_g), ink_bbox(ren_g))
            diffs += diff_tokens(tokens_from_words(pdf_words), tokens_from_words(ren_words))
        else:
            if render.get("isImage") is not True:
                notes.append("表示に表も画像もない")
            # 画像の表は、キャプションの位置（上か下か）が PDF と表示で違うので、visualClip があれば表の本体だけを画素で比べる。
            # 片方の本体の画像がなければ、範囲の違う 2 枚を比べないよう、両方とも要素の全体にする。
            pv_png = d / "pdf-visual.png"
            use_body = ren_visual_png.exists() and pv_png.exists() and case.visual_clip is not None
            rg = read_gray(ren_visual_png) if use_body else ren_g
            pg = read_gray(pv_png) if use_body else pdf_g
            if not use_body:
                notes.append("表の本体の画像（pdf-visual.png と render-visual.png）がそろわないので、両方とも要素の全体を比べた")
            tp = Transform()
            if pg is not pdf_g and case.visual_clip is not None:
                tp = Transform(
                    ox=(case.visual_clip[0] - case.clip[0]) * ZOOM,
                    oy=(case.visual_clip[1] - case.clip[1]) * ZOOM,
                )
            # 画像の表の本体の文字は画素で比べるので、文字列はキャプションどうしで比べる。
            pc = _str(pdf.get("captionText"))
            if not pc:
                notes.append("PDF の切り抜きにキャプションがない")
            metrics["text_sim"] = text_sim(pc, _str(render.get("captionText")))
            hp, hr = count_hrules(pg), count_hrules(rg)
            metrics["structure"] = count_match_score(hp, hr)
            notes.append(f"横の罫線：PDF {hp} 本、表示 {hr} 本")
            h, w = pg.shape
            # 表の画像は PDF の切り抜きと表示で余白とキャプションの位置が違うので、大きさを合わせて伸ばすと右と下でずれる。
            # 表示は PDF と同じ倍率で描かれる（RUBRIC.md「画像の大きさをそろえる」）ので、大きさの差が 15% 以内なら伸ばさずに白で埋める。
            if abs(rg.shape[1] / w - 1) <= 0.15 and abs(rg.shape[0] / h - 1) <= 0.15:
                rs = fit_canvas(rg, w, h)
                sx = sy = 1.0
            else:
                rs = resize_to(rg, w, h)
                sx, sy = rg.shape[1] / w, rg.shape[0] / h
            al, dx, dy = align_translation(pg, rs)
            metrics["visual"] = ssim(pg, al)
            tr = Transform(sx=sx, sy=sy, tx=dx, ty=dy)
            if rg is not ren_g:
                tr = _shift_into(tr, ren_g, rg)
            diffs += pixel_diffs(pixel_diff(pg, al), tp, tr)
            # 語の違いは、表の本体の中は画素で比べたので、キャプションの語だけを文字で比べる。
            pdf_cap = [w for i, w in enumerate(pdf_words) if i in cap_idx]
            ren_region = None
            if rg is not ren_g:
                ren_region = (tr.ox, tr.oy, tr.ox + rg.shape[1], tr.oy + rg.shape[0])
            diffs += diff_tokens(tokens_from_words(pdf_cap), tokens_from_words(_outside(ren_words, ren_region)))

    elif case.mode == "raster":
        pv_png = d / "pdf-visual.png"
        pv = read_gray(pv_png) if pv_png.exists() else pdf_g
        rv = read_gray(ren_visual_png) if ren_visual_png.exists() else ren_g
        if not ren_visual_png.exists():
            notes.append("render-visual.png がないので、要素の全体を図として比べた")
        h, w = pv.shape
        # visualClip と表示の図の枠は、図のまわりの余白が数 px 違うので、画像の全体を伸ばして合わせると倍率がずれ、
        # インクの近くだけで平均する ssim では線がずれて大きく下がる。両方をインクの外接矩形で切ってから大きさを合わせる。
        pbb, rbb = ink_bbox(pv), ink_bbox(rv)
        pk = (0, 0, w, h) if pbb is None or rbb is None else tuple(int(v) for v in pbb)
        rk = (0, 0, rv.shape[1], rv.shape[0]) if pbb is None or rbb is None else tuple(int(v) for v in rbb)
        pvc = cast(Gray, pv[pk[1] : pk[3], pk[0] : pk[2]])
        rvc = cast(Gray, rv[rk[1] : rk[3], rk[0] : rk[2]])
        al, dx, dy, rsx, rsy = align_raster(pvc, rvc)
        metrics["ssim"] = ssim(pvc, al)
        pd = pixel_diff(pvc, al)
        metrics["diff_area"] = pd.diff_area
        metrics["aspect_score"] = aspect_score(pbb, rbb)
        pc, rc = pdf.get("captionText"), render.get("captionText")
        if not _str(pc):
            notes.append("PDF の切り抜きにキャプションがない")
        metrics["caption_sim"] = text_sim(_str(pc), _str(rc))
        # PDF の側の図の位置は visualClip と clip の差、表示の側は render.png の中で render-visual.png を探して求める。
        ox = oy = 0.0
        pdf_region: Box | None = None
        if case.visual_clip is not None and pv is not pdf_g:
            ox = (case.visual_clip[0] - case.clip[0]) * ZOOM
            oy = (case.visual_clip[1] - case.clip[1]) * ZOOM
            pdf_region = (ox, oy, ox + w, oy + h)
        tp = Transform(ox=ox + pk[0], oy=oy + pk[1])
        rx = ry = 0.0
        ren_region: Box | None = None
        if rv is not ren_g:
            pos = locate(ren_g, rv)
            if pos is not None:
                rx, ry = float(pos[0]), float(pos[1])
            ren_region = (rx, ry, rx + rv.shape[1], ry + rv.shape[0])
        tr = Transform(sx=rsx, sy=rsy, tx=dx, ty=dy, ox=rx + rk[0], oy=ry + rk[1])
        diffs += pixel_diffs(pd, tp, tr)
        # キャプションなど、図の外の語だけを文字で比べる（図の中の語は画素で比べている）。
        # PDF の側は、visualClip がキャプションにかかっていても落とさないよう、prepare の求めたキャプションの語を優先する。
        cap_idx = {i for i in pdf.get("captionWordIndices", []) if isinstance(i, int)}
        pdf_cap_words = [w for i, w in enumerate(pdf_words) if i in cap_idx] or _outside(pdf_words, pdf_region)
        diffs += diff_tokens(
            tokens_from_words(pdf_cap_words),
            tokens_from_words(_outside(ren_words, ren_region)),
        )

    score = rule_score(case.mode, metrics)
    annotate(pdf_png, d / "pdf-annotated.png", diffs, "pdf")
    annotate(ren_png, d / "render-annotated.png", diffs, "render")
    make_pair(pdf_png, ren_png, d / "pair.png")
    result.update(
        metrics={k: round(metrics[k], 4) for k in METRIC_KEYS[case.mode]},
        ruleScore=score,
        diffs=diffs,
        notes=notes,
    )
    return result


def _shift_into(t: Transform, whole: Gray, part: Gray) -> Transform:
    """part（render-visual.png）の座標への写像を、whole（render.png）の座標への写像にする。見つからなければ part の座標のまま。"""
    pos = locate(whole, part)
    if pos is None:
        return t
    return Transform(sx=t.sx, sy=t.sy, ox=t.ox + pos[0], oy=t.oy + pos[1], tx=t.tx, ty=t.ty)


def score_case_safe(case: Case, out: Path) -> dict[str, Any]:
    """1 つのケースの失敗で全体を止めない。失敗したケースはルールの点を 0 にして注記を残す。"""
    try:
        result = score_case(case, out)
    except Exception as e:
        found = False
        try:
            r = json.loads((out / "cases" / case.id / "render.json").read_text(encoding="utf-8"))
            found = isinstance(r, dict) and cast(dict[str, Any], r).get("found") is True
        except Exception:
            pass
        result = {
            "id": case.id,
            "category": case.category,
            "mode": case.mode,
            "found": found,
            "metrics": {k: 0.0 for k in METRIC_KEYS[case.mode]},
            "ruleScore": 0.0,
            "diffs": [],
            "notes": [f"採点に失敗した：{type(e).__name__}: {str(e)[:300]}"],
        }
    d = out / "cases" / case.id
    d.mkdir(parents=True, exist_ok=True)
    (d / "metrics.json").write_text(json.dumps(result, ensure_ascii=False, indent=1), encoding="utf-8")
    return result


def _score_worker(args: tuple[Case, str]) -> dict[str, Any]:
    cv2.setNumThreads(1)
    return score_case_safe(args[0], Path(args[1]))


def cmd_score(args: argparse.Namespace) -> int:
    t0 = time.perf_counter()
    cases = load_cases(Path(args.benchmark), parse_cases_arg(args.cases))
    out = Path(args.out)
    workers = min(len(cases), max(1, (os.cpu_count() or 1)), 8)
    if workers <= 1 or len(cases) < 4:
        results = [score_case_safe(c, out) for c in cases]
    else:
        with ProcessPoolExecutor(max_workers=workers) as ex:
            results = list(ex.map(_score_worker, [(c, str(out)) for c in cases]))
    failed = sum(1 for r in results if any(str(n).startswith("採点に失敗") for n in r["notes"]))
    ms = (time.perf_counter() - t0) * 1000
    mean = sum(float(r["ruleScore"]) for r in results) / len(results) if results else 0.0
    print(f"score: {len(results)} ケース（失敗 {failed}）, ルールの点の平均 {mean:.1f}, {ms:.0f} ms")
    return 0


def main(argv: list[str] | None = None) -> int:
    ap = argparse.ArgumentParser(
        description="見た目のベンチマークの PDF の切り抜きとルールの採点（bench/docs/RUBRIC.md）"
    )
    sub = ap.add_subparsers(dest="cmd", required=True)
    p = sub.add_parser("prepare", help="PDF の切り抜きを描き、pdf.json を書く")
    p.add_argument("--benchmark", required=True)
    p.add_argument("--pdf", required=True)
    p.add_argument("--out", required=True)
    p.add_argument("--cases")
    s = sub.add_parser("score", help="ルールで採点し、印を付けた画像と pair.png と metrics.json を書く")
    s.add_argument("--benchmark", required=True)
    s.add_argument("--out", required=True)
    s.add_argument("--cases")
    a = ap.parse_args(argv)
    try:
        return cmd_prepare(a) if a.cmd == "prepare" else cmd_score(a)
    except (ValueError, OSError, json.JSONDecodeError) as e:
        print(f"{a.cmd}: {e}", file=sys.stderr)
        return 2


if __name__ == "__main__":
    sys.exit(main())
