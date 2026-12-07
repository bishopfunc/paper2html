# /// script
# requires-python = "==3.13.*"
# dependencies = [
#   "pymupdf==2.2",
#   "opencv-python-headless==5.1.0.95",
#   "numpy==2.5.5",
#   "pytest==9.2.0",
# ]
# ///
"""score.py の純粋な関数の単体テスト。`uv run --quiet bench/quality/rule/test_score.py` で流す。

期待値の根拠は bench/docs/RUBRIC.md の式（ADR-0016）。
"""

from __future__ import annotations

import json
import math
import sys
from pathlib import Path

import numpy as np
import pytest

sys.path.insert(0, str(Path(__file__).resolve().parent))

import score  # noqa: E402
from score import Token, WordJson  # noqa: E402


def w(x0: float, y0: float, x1: float, y1: float, text: str, **extra: str) -> WordJson:
    word: WordJson = {"x0": x0, "y0": y0, "x1": x1, "y1": y1, "text": text}
    if "hyphen" in extra:
        word["hyphen"] = extra["hyphen"]  # type: ignore[typeddict-item]
    return word


# ---------------------------------------------------------------- 文字列の正規化


def test_正規化は合字を展開し空白を詰める() -> None:
    assert score.normalize_text("  eﬃcient  \n ﬂow­ ") == "efficient flow"


def test_正規化は大文字と小文字と句読点とダイアクリティカルマークを区別する() -> None:
    assert score.normalize_text("Gülçehre, A.") == "Gülçehre, A."
    assert score.text_sim("Gulcehre", "Gülçehre") < 1.0
    assert score.text_sim("abc", "ABC") < 1.0


def test_text_sim_は両方空なら_1() -> None:
    assert score.text_sim("", "  ") == 1.0


def test_word_f1_は語の多重集合の_F1() -> None:
    # PDF 4 語、表示 3 語、共通 3 語：P = 1、R = 0.75、F1 = 6/7。
    assert score.word_f1("a b b c", "a b c") == pytest.approx(6 / 7)
    assert score.word_f1("a", "") == 0.0


def test_数式の記号の列は空白とコンマと見えない演算子を除く() -> None:
    assert score.symbol_text("f(x, y) = a⁡b ;c") == "f(xy)=abc"


# ---------------------------------------------------------------- 行末のハイフン


def test_行の途中に現れないハイフンは除いてつなぐ() -> None:
    words = score.mid_line_hyphen_words(["a self-attention layer"])
    assert score.join_lines(["sequence trans-", "duction models"], words) == "sequence transduction models"


def test_行の途中に現れたハイフンの語は残してつなぐ() -> None:
    words = score.mid_line_hyphen_words(["on the WMT 2014 English-to-French task"])
    assert score.join_lines(["WMT 2014 English-", "to-German task"], words) == "WMT 2014 English-to-German task"


def test_U2010_と_U2011_のハイフンも行末のハイフンとしてつなぐ() -> None:
    assert score.hyphen_join("trans\u2010", "duction", set()) == "remove"
    assert score.join_lines(["trans\u2010", "duction"], set()) == "transduction"
    assert score.join_lines(["trans\u2011", "duction"], set()) == "transduction"
    words = score.mid_line_hyphen_words(["on the English\u2010to\u2010French task"])
    assert score.join_lines(["English\u2010", "to-German"], words) == "English\u2010to-German"
    assert score.normalize_text("self\u2010attention") == "self-attention"


def test_次の行が大文字で始まるか前が_1_文字ならつながない() -> None:
    assert score.hyphen_join("in 2014-", "Today", set()) is None
    assert score.hyphen_join("a x-", "y", set()) is None
    assert score.join_lines(["ends with A-", "Bee"], set()) == "ends with A- Bee"


def test_hyphen_の付いた語は次の語とつないで_1_語にする() -> None:
    toks = score.tokens_from_words(
        [w(0, 0, 50, 10, "trans-", hyphen="remove"), w(0, 12, 40, 22, "duction"), w(45, 12, 60, 22, "x")]
    )
    assert [t.text for t in toks] == ["transduction", "x"]
    assert len(toks[0].boxes) == 2


def test_隙間なく続く語は_1_語にまとめる() -> None:
    toks = score.tokens_from_words(
        [w(0, 0, 4, 20, "["), w(4, 0, 20, 20, "13"), w(20.5, 0, 24, 20, "]"), w(30, 0, 50, 20, "and")]
    )
    assert [t.text for t in toks] == ["[13]", "and"]


def test_合字の語は展開して比べる() -> None:
    toks = score.tokens_from_words([w(0, 0, 10, 10, "ﬁrmly")])
    assert [t.text for t in toks] == ["firmly"]


# ---------------------------------------------------------------- 語の差の枠


def test_delete_と_insert_は_missing_replace_は_changed() -> None:
    pdf = [Token("a", [(0, 0, 1, 1)]), Token("b", [(2, 0, 3, 1)]), Token("c", [(4, 0, 5, 1)])]
    ren = [Token("a", [(0, 0, 1, 1)]), Token("C", [(9, 0, 10, 1)]), Token("d", [(11, 0, 12, 1)])]
    diffs = score.diff_tokens(pdf, ren)
    kinds = {(d["side"], d["kind"], d.get("text")) for d in diffs}
    assert ("pdf", "changed", "b") in kinds or ("pdf", "missing", "b") in kinds
    assert all(d["side"] in ("pdf", "render") for d in diffs)
    only_pdf = score.diff_tokens(pdf, pdf[:1])
    assert {(d["side"], d["kind"]) for d in only_pdf} == {("pdf", "missing")}
    only_ren = score.diff_tokens(pdf[:1], pdf)
    assert {(d["side"], d["kind"]) for d in only_ren} == {("render", "missing")}
    rep = score.diff_tokens([pdf[1]], [ren[1]])
    assert {(d["side"], d["kind"]) for d in rep} == {("pdf", "changed"), ("render", "changed")}
    assert rep[0]["box"] == [2, 0, 3, 1]


def test_同じ語の列なら差はない() -> None:
    pdf = [Token("a", [(0, 0, 1, 1)])]
    assert score.diff_tokens(pdf, pdf) == []


# ---------------------------------------------------------------- 比の点


def test_font_score_は表示の_px_と_PDF_の_pt_を_125_パーセントで見た大きさの比() -> None:
    # 1 pt は 1.25 × 96/72 px で、10 pt は 50/3 px（ADR-0023）。
    assert score.font_score(50 / 3, 10.0) == pytest.approx(1.0)
    # r = 1.1、1 − 2·log2(1.1)。
    assert score.font_score(50 / 3 * 1.1, 10.0) == pytest.approx(1 - 2 * math.log2(1.1))
    assert score.font_score(40.0, 10.0) == 0.0
    assert score.font_score(None, 10.0) is None


def test_aspect_score_は縦横比の比() -> None:
    assert score.aspect_score((0, 0, 100, 50), (10, 10, 210, 110)) == 1.0
    assert score.aspect_score((0, 0, 100, 50), (0, 0, 100, 100)) == 0.0
    assert score.aspect_score(None, (0, 0, 1, 1)) == 0.0
    assert score.aspect_score((0, 0, 100, 100), (0, 0, 110, 100)) == pytest.approx(1 - 2 * math.log2(1.1))


def test_表の行の数の比と罫線の本数の一致の比() -> None:
    assert score.row_ratio_score(10, 10) == 1.0
    assert score.row_ratio_score(10, 8) == pytest.approx(0.8)
    assert score.row_ratio_score(10, 25) == 0.0
    assert score.count_match_score(4, 5) == pytest.approx(0.8)
    assert score.count_match_score(0, 0) == 1.0


def test_ルールの点は_mode_ごとの重み付きの和の_100_倍() -> None:
    assert score.rule_score("text", {"text_sim": 1.0, "word_f1": 1.0, "font_score": 0.0}) == 85.0
    assert score.rule_score("raster", {"ssim": 1.0, "diff_area": 1.0, "aspect_score": 1.0, "caption_sim": 1.0}) == 80.0


def test_点は小数第_1_位に四捨五入する() -> None:
    # Python の round は 0.25 を 0.2 にするが、report.ts の Math.round(10x) / 10 と同じく 0.3 にする。
    assert score.round_half_up_1(0.25) == 0.3
    assert score.round_half_up_1(12.34) == 12.3
    assert score.round_half_up_1(99.96) == 100.0


# ---------------------------------------------------------------- 行の束ね


def test_語を_y_の中心で行に束ねて左から並べる() -> None:
    words = [w(50, 0, 60, 10, "b"), w(0, 1, 10, 11, "a"), w(0, 20, 10, 30, "c"), w(20, 21, 30, 31, "d")]
    rows = score.cluster_rows(words)
    assert [[x["text"] for x in r] for r in rows] == [["a", "b"], ["c", "d"]]
    assert score.cluster_rows([]) == []


def test_セルの中で折り返した行は前の行にまとめる() -> None:
    # 見出しの 3 列目が 2 行に折り返した、見出し 1 行と本体 4 行の表。
    words = [w(10, 0, 40, 10, "Layer"), w(60, 0, 90, 10, "Complexity"), w(110, 0, 150, 10, "Sequential")]
    words.append(w(110, 12, 150, 22, "Operations"))
    for i in range(4):
        y = 30 + 15 * i
        words += [w(10, y, 40, y + 10, f"r{i}"), w(60, y, 90, y + 10, "a"), w(110, y, 150, y + 10, "b")]
    rows = score.merge_continuation_rows(score.cluster_rows(words))
    assert len(rows) == 5
    assert [x["text"] for x in rows[0]] == ["Layer", "Complexity", "Sequential", "Operations"]
    assert score.row_ratio_score(len(rows), 5) == 1.0
    assert score.row_ratio_score(len(rows), 6) < 1.0


def test_左端の列だけが空の行は表の行に数え縦の中央のまとまりの名前は数えない() -> None:
    # 見出し 1 行と、左端の列の空な 4 行の真ん中に名前（multirow）を置いたまとまりの表。
    words = [w(60, 0, 90, 10, "a"), w(110, 0, 150, 10, "b")]
    for i, y in enumerate((15, 30, 45, 60)):
        words += [w(60, y, 90, y + 10, f"s{i}"), w(110, y, 150, y + 10, "1")]
    words.append(w(10, 38, 40, 48, "Name"))
    words += [w(10, 75, 40, 85, "Other"), w(60, 75, 90, 85, "s"), w(110, 75, 150, 85, "2")]
    rows = score.merge_continuation_rows(score.cluster_rows(words))
    assert len(rows) == 6


def test_まとまりの名前を最初の行に置いた表では名前の行を表の行に数える() -> None:
    words = [w(10, 0, 40, 10, "Model"), w(60, 0, 90, 10, "a"), w(110, 0, 150, 10, "b")]
    for k, y in enumerate((15, 45)):
        words.append(w(10, y, 40, y + 10, f"G{k}"))
        for i, yy in enumerate((y + 10, y + 20)):
            words += [w(60, yy, 90, yy + 10, f"s{i}"), w(110, yy, 150, yy + 10, "1")]
    rows = score.merge_continuation_rows(score.cluster_rows(words))
    assert len(rows) == 7


def test_表の_PDF_側の文字列はキャプションを本体と同じ側の位置に置く() -> None:
    rows = [[w(0, 0, 10, 10, "A"), w(20, 0, 30, 10, "1")], [w(0, 20, 10, 30, "B"), w(20, 20, 30, 30, "2")]]
    below = [w(0, 50, 40, 60, "Table"), w(45, 50, 50, 60, "1:")]
    above = [w(0, -30, 40, -20, "Table"), w(45, -30, 50, -20, "1:")]
    assert score.table_pdf_text("Table 1:", below, rows) == "A 1\nB 2\nTable 1:"
    assert score.table_pdf_text("Table 1:", above, rows) == "Table 1:\nA 1\nB 2"
    assert score.table_pdf_text("", [], rows) == "A 1\nB 2"


def test_表示の表の語からキャプションの語を除く() -> None:
    cap = [w(0, 0, 40, 10, "Table"), w(45, 0, 50, 10, "1"), w(50, 0, 53, 10, ":"), w(58, 0, 90, 10, "Results")]
    body = [w(0, 20, 30, 30, "A"), w(40, 20, 60, 30, "B")]
    assert score.render_table_body_words(cap + body, "Table 1: Results") == body
    assert score.render_table_body_words(body + cap, "Table 1: Results") == body
    assert score.render_table_body_words(body, "Table 1: Results") is None
    assert score.words_bbox(body) == (0, 20, 60, 30)


# ---------------------------------------------------------------- 画像


def test_同じ画像の_SSIM_は_1_で差はない() -> None:
    img = np.full((60, 80), 255, np.uint8)
    img[20:40, 10:70] = 0
    assert score.ssim(img, img) == pytest.approx(1.0)
    pd = score.pixel_diff(img, img)
    assert pd.diff_area == 0.0 and pd.boxes == []


def test_SSIM_は白の余白を足しても変わらない() -> None:
    a = np.full((50, 50), 255, np.uint8)
    b = a.copy()
    for i in range(10, 40):
        a[i, i] = a[i, 49 - i] = 0  # x
    b[10:40, 10:12] = b[10:40, 38:40] = b[10:12, 10:40] = b[38:40, 10:40] = 0  # 四角
    pad = np.full((50, 450), 255, np.uint8)
    wide_a, wide_b = np.hstack([a, pad]), np.hstack([b, pad])
    assert score.ssim(wide_a, wide_b) == pytest.approx(score.ssim(a, b))
    assert score.ssim(a, b) < 0.9
    blank = np.full((20, 20), 255, np.uint8)
    assert score.ssim(blank, blank) == 1.0


def test_最後の行が欠けた表の_SSIM_ははっきり下がる() -> None:
    table = np.full((200, 400), 255, np.uint8)
    for k in range(6):
        y = 20 + 30 * k
        table[y : y + 2, 10:390] = 0
        for x in range(20, 380, 40):
            table[y + 8 : y + 20, x : x + 25] = 60
    missing = table.copy()
    missing[165:200, :] = 255
    assert score.ssim(table, table) == pytest.approx(1.0)
    assert score.ssim(table, missing) < 0.9


def _equation(width: int, body_x: int, number_x: int) -> np.ndarray:
    img = np.full((60, width), 255, np.uint8)
    img[10:50, body_x : body_x + 340] = 0  # 式の本体
    img[15:45, number_x : number_x + 24] = 0  # 式の番号
    return img


def test_式の番号を除いた本体の外接矩形で縦横比を比べる() -> None:
    pdf = _equation(500, 10, 450)
    ren = _equation(840, 250, 810)
    assert score.body_bbox(pdf) == (10, 10, 350, 50)
    assert score.body_bbox(ren) == (250, 10, 590, 50)
    assert score.aspect_score(score.body_bbox(pdf), score.body_bbox(ren)) >= 0.9
    assert score.aspect_score(score.ink_bbox(pdf), score.ink_bbox(ren)) < 0.9
    # 番号のない式は、インクの外接矩形のまま。
    plain = np.full((60, 400), 255, np.uint8)
    plain[10:50, 20:380] = 0
    assert score.body_bbox(plain) == score.ink_bbox(plain)


def test_いちばん右の語が式の番号ならその語の位置のインクを除く() -> None:
    # 背の高い式（インクの高さ 40 px）で、本体と番号の隙間が 60 px（高さの 2 倍に届かない）。ADR-0025。
    img = np.full((60, 460), 255, np.uint8)
    img[10:50, 10:350] = 0
    img[20:40, 410:440] = 0
    assert score.body_bbox(img) == score.ink_bbox(img)
    words = [w(10, 10, 350, 50, "x"), w(410, 20, 440, 40, "(7)")]
    assert score.math_body_bbox(img, words) == (10, 10, 350, 50)
    # 番号でない語は除かない。語がなければ body_bbox に戻す。
    assert score.math_body_bbox(img, [w(410, 20, 440, 40, "x")]) == score.body_bbox(img)
    assert score.math_body_bbox(img, []) == score.body_bbox(img)


def _strokes(width: int, xs: list[int]) -> np.ndarray:
    """高さ 24 px の画像に、幅 2 px、高さ 16 px の縦の線を xs の位置に描く（字形の代わり）。"""
    img = np.full((24, width), 255, np.uint8)
    for x in xs:
        img[4:20, x : x + 2] = 0
    return img


def test_shape_sim_は字の間の空きの少しずつの違いでは下がらず字の欠けで下がる() -> None:
    # PDF の字の間隔は 12 px、表示は 13 px（KaTeX と TeX の空きの違いの代わり）。全体で 1 回の ssim では右ほどずれる。ADR-0025。
    pdf = _strokes(400, [10 + 12 * k for k in range(30)])
    ren = _strokes(430, [10 + 13 * k for k in range(30)])
    pa, ra = score.ink_bbox(pdf), score.ink_bbox(ren)
    assert pa is not None and ra is not None
    near = score.math_shape_sim(pdf, ren, pa, ra)
    prepped = score.crop_ink_scaled(pdf, ren, pa, ra)
    assert prepped is not None
    assert near > 0.8
    assert near > score.ssim(prepped[0], prepped[1])
    # 後ろ半分の字が欠けた表示は、大きく下がる。
    half = _strokes(430, [10 + 13 * k for k in range(15)])
    hb = score.ink_bbox(half)
    assert hb is not None
    assert score.math_shape_sim(pdf, half, pa, hb) < 0.6


def test_記号の列では_mid_の文字を縦線とみなす() -> None:
    assert score.symbol_text("π(y ∣ x)") == score.symbol_text("π(y | x)")


def test_平行移動した画像は位置合わせで元に戻る() -> None:
    img = np.full((100, 120), 255, np.uint8)
    img[30:50, 20:90] = 0
    img[60:70, 40:60] = 0
    moved = score.translate(img, 6, 4)
    aligned, dx, dy = score.align_translation(img, moved)
    assert dx == pytest.approx(-6, abs=0.5) and dy == pytest.approx(-4, abs=0.5)
    assert score.ssim(img, aligned) > 0.95


def _thin_lines(w: int, h: int) -> np.ndarray:
    img = np.full((h, w), 255, np.uint8)
    for x in range(2, w - 2, 5):
        img[2 : h - 2, x] = 0  # 1 px の縦線
    return img


def test_外接矩形が_1_px_違うだけの等倍の図は伸ばさずに比べる() -> None:
    # ADR-0026：表示は PDF と同じ倍率で描かれ、縁の淡い画素で外接矩形が 1 px 広がることがある。
    pdf = _thin_lines(300, 80)
    ren = np.full((80, 301), 255, np.uint8)
    ren[:, :300] = pdf
    ren[40, 300] = 150  # 右の縁の淡い画素
    stretched, _, _ = score.align_translation(pdf, score.resize_to(ren, 300, 80))
    al, _, _, sx, sy = score.align_raster(pdf, ren)
    assert score.ssim(pdf, al) > 0.95
    assert score.ssim(pdf, al) > score.ssim(pdf, stretched)
    assert (sx, sy) == (1.0, 1.0)


def test_大きさの違う図は外接矩形の比で伸ばして比べる() -> None:
    pdf = np.full((100, 200), 255, np.uint8)
    pdf[20:80, 20:180] = 0
    ren = score.resize_to(pdf, 400, 200)
    al, _, _, sx, sy = score.align_raster(pdf, ren)
    assert score.ssim(pdf, al) > 0.95
    assert (sx, sy) == (2.0, 2.0)


def test_片方だけにある塊は差の枠になる() -> None:
    a = np.full((100, 100), 255, np.uint8)
    b = a.copy()
    b[40:60, 40:60] = 0
    pd = score.pixel_diff(a, b)
    assert len(pd.boxes) == 1
    x0, y0, x1, y1 = pd.boxes[0]
    assert x0 <= 40 and y0 <= 40 and x1 >= 60 and y1 >= 60
    assert pd.diff_area > 0.5


def test_横の罫線を数える() -> None:
    img = np.full((100, 200), 255, np.uint8)
    for y in (10, 50, 90):
        img[y : y + 2, 10:190] = 0
    img[20:40, 30:40] = 0  # 罫線でない字の塊
    assert score.count_hrules(img) == 3


def test_切り出した画像の位置を探す() -> None:
    rng = np.random.default_rng(0)
    big = rng.integers(0, 256, (200, 300), dtype=np.uint8)
    part = big[37:137, 52:252].copy()
    assert score.locate(big, part) == (52, 37)


# ---------------------------------------------------------------- 画像の表のケース


def _write_png(p: Path, img: np.ndarray) -> None:
    import cv2

    assert cv2.imwrite(str(p), img)


def test_キャプションのない画像の表の_text_sim_はキャプションどうしで求める(tmp_path: Path) -> None:
    d = tmp_path / "cases" / "t"
    d.mkdir(parents=True)
    img = np.full((80, 200), 255, np.uint8)
    img[10:12, 10:190] = 0
    img[60:62, 10:190] = 0
    _write_png(d / "pdf.png", img)
    _write_png(d / "render.png", img)
    pdf = {"text": "body words only", "words": [], "captionText": None, "captionWordIndices": []}
    (d / "pdf.json").write_text(json.dumps(pdf), encoding="utf-8")
    render = {"found": True, "text": "body words only", "words": [], "captionText": None, "isImage": True}
    (d / "render.json").write_text(json.dumps(render), encoding="utf-8")
    case = score.Case(id="t", category="table", mode="table", page=1, clip=(0, 0, 100, 40), visual_clip=None)
    r = score.score_case(case, tmp_path)
    assert r["metrics"]["text_sim"] == 1.0
    assert "PDF の切り抜きにキャプションがない" in r["notes"]
    render["captionText"] = "Table 9: extra"
    (d / "render.json").write_text(json.dumps(render), encoding="utf-8")
    assert score.score_case(case, tmp_path)["metrics"]["text_sim"] == 0.0




def _bench(tmp_path: Path, case: dict[str, object]) -> Path:
    p = tmp_path / "b.json"
    p.write_text(json.dumps({"cases": [case]}), encoding="utf-8")
    return p


def test_ページをまたぐ段落の続きの範囲を読む(tmp_path: Path) -> None:
    case = {"id": "a", "mode": "text", "page": 1, "clip": [0, 0, 10, 10], "continuation": {"page": 2, "clip": [0, 0, 10, 5]}}
    (c,) = score.load_cases(_bench(tmp_path, case), None)
    assert c.continuation == (2, (0.0, 0.0, 10.0, 5.0))


def test_text_でないケースの続きの範囲は断る(tmp_path: Path) -> None:
    case = {"id": "a", "mode": "math", "page": 1, "clip": [0, 0, 10, 10], "continuation": {"page": 2, "clip": [0, 0, 10, 5]}}
    with pytest.raises(ValueError, match="continuation"):
        score.load_cases(_bench(tmp_path, case), None)


def test_積んだ画像は幅の広いほうにそろえ高さは足す(tmp_path: Path) -> None:
    import cv2

    a = np.full((10, 20, 3), 0, np.uint8)
    b = np.full((5, 30, 3), 0, np.uint8)
    ok_a, ea = cv2.imencode(".png", a)
    ok_b, eb = cv2.imencode(".png", b)
    assert ok_a and ok_b
    dst = tmp_path / "s.png"
    score._stack_png([ea.tobytes(), eb.tobytes()], dst)
    img = cv2.imread(str(dst))
    assert img.shape[:2] == (15, 30)
    assert int(img[0, 25].min()) == 255  # 狭い画像の右は白で埋める

if __name__ == "__main__":
    sys.exit(pytest.main([__file__, "-q", "-p", "no:cacheprovider"]))
