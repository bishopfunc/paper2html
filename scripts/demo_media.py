# /// script
# requires-python = ">=3.12"
# dependencies = ["pillow>=11", "pymupdf==2.2"]
# ///
"""scripts/record-demos.ts が撮った枚から、README の GIF と比べる画像を作る（README「機能」「元の PDF、arXiv HTML、ar5iv との違い」）。

使い方：
  uv run scripts/demo_media.py gif <枚の JSON> <出力の GIF>
    枚の JSON は {"width": 幅, "frames": [{"path": JPEG のパス, "ms": その枚を出す長さ}, ...]}。
  uv run scripts/demo_media.py stitch <出力の PNG> <列の数> <見出し> <PNG> [<見出し> <PNG> ...]
    PNG を列の数ごとに折り返して並べ、それぞれの上に見出しを付ける。
  uv run scripts/demo_media.py pdfclip <PDF> <見出しの正規表現> <拡大率> <幅> <高さ> <出力の PNG>
    PDF で見出しの正規表現に合う最初の行を探し、その行の左上から幅と高さ（px）を拡大率で描いて切り抜く。
"""

import json
import re
import sys

import pymupdf
from PIL import Image, ImageDraw, ImageFont

# GIF の 1 枚の長さは 10 ms 単位なので、長さの端数を次の枚へ持ち越して、全体の長さをずらさない。
STEP_MS = 10


def gif(spec_path: str, out: str) -> None:
    with open(spec_path, encoding="utf-8") as f:
        spec = json.load(f)
    width = int(spec["width"])
    images: list[Image.Image] = []
    durations: list[int] = []
    carry = 0.0
    for frame in spec["frames"]:
        with Image.open(frame["path"]) as img:
            h = round(img.height * width / img.width)
            images.append(img.convert("RGB").resize((width, h), Image.Resampling.LANCZOS))
        total = float(frame["ms"]) + carry
        ms = max(STEP_MS, int(total // STEP_MS) * STEP_MS)
        carry = total - ms
        durations.append(ms)
    if not images:
        raise SystemExit("枚がありません")
    # 全体で 1 つのパレットにする。枚ごとのパレットだと、同じ白地の色が枚ごとにずれてちらつくため。
    count = min(8, len(images))
    sample = Image.new("RGB", (width, images[0].height * count))
    for i in range(count):
        sample.paste(images[len(images) * i // count], (0, images[0].height * i))
    palette = sample.quantize(colors=128, method=Image.Quantize.MEDIANCUT)
    quantized = [img.quantize(palette=palette, dither=Image.Dither.NONE) for img in images]
    quantized[0].save(
        out,
        save_all=True,
        append_images=quantized[1:],
        duration=durations,
        loop=0,
        optimize=True,
        disposal=1,
    )


def stitch(out: str, cols: int, pairs: list[tuple[str, str]]) -> None:
    """PNG を cols 枚ごとに折り返して並べ、上に見出しを付ける。間と外周は gap、見出しの帯は label_h。

    4 枚を横 1 列に並べると、README の幅に縮めたときに字が読めなくなるので、折り返せるようにした。
    """
    gap, label_h = 24, 56
    images = [Image.open(path).convert("RGB") for _, path in pairs]
    rows = [images[i : i + cols] for i in range(0, len(images), cols)]
    col_w = [max(row[c].width for row in rows if c < len(row)) for c in range(cols)]
    row_h = [max(img.height for img in row) for row in rows]
    width = sum(col_w) + gap * (cols + 1)
    height = sum(h + label_h for h in row_h) + gap * (len(rows) + 1) - gap
    sheet = Image.new("RGB", (width, height + gap), "#f3f4f6")
    draw = ImageDraw.Draw(sheet)
    font = ImageFont.load_default(size=28)
    y = 0
    for r, row in enumerate(rows):
        x = gap
        for c, img in enumerate(row):
            label = pairs[r * cols + c][0]
            draw.text((x, y + label_h // 2 + 4), label, fill="#111827", font=font, anchor="lm")
            sheet.paste(img, (x, y + label_h))
            draw.rectangle((x - 1, y + label_h - 1, x + img.width, y + label_h + img.height), outline="#d1d5db")
            x += col_w[c] + gap
        y += label_h + row_h[r] + gap
    sheet.save(out, optimize=True)


def pdfclip(pdf: str, heading: str, zoom: float, width: int, height: int, out: str) -> None:
    """見出しの行の左上から 24 px 外側を起点に、width × height px を zoom 倍で描いて切り抜く。

    起点を 24 px 外側にするのは、record-demos.ts の shotSection が HTML の見出しを撮るときと同じ余白にするため。
    PyMuPDF は節の番号と見出しの語を別々の行に分けることがある（LLaMA の「1」と「Introduction」、2026-12-07）。
    そこで、上端がそろい、横の隙間が狭い行を 1 行につないでから、空白でつないだ文字列を正規表現に合わせる。
    """
    pattern = re.compile(heading)
    margin = 24 / zoom
    with pymupdf.open(pdf) as doc:
        for page in doc:
            for x0, y0, text in _joined_lines(page):
                if not pattern.search(text):
                    continue
                left, top = x0 - margin, y0 - margin
                clip = pymupdf.Rect(left, top, left + width / zoom, top + height / zoom) & page.rect
                pix = page.get_pixmap(matrix=pymupdf.Matrix(zoom, zoom), clip=clip, alpha=False)
                pix.save(out)
                return
    raise SystemExit(f"見出しが見つかりません：{heading}")


def _joined_lines(page: "pymupdf.Page") -> list[tuple[float, float, str]]:
    """ページの行を、上端の差が 2 pt 未満で横の隙間が 40 pt 未満なら 1 行につなぐ。(左端, 上端, 文字列) の列を返す。"""
    lines = []
    for block in page.get_text("dict")["blocks"]:
        for line in block.get("lines", []):
            text = "".join(span["text"] for span in line["spans"]).strip()
            if text:
                lines.append((line["bbox"], text))
    lines.sort(key=lambda item: (round(item[0][1]), item[0][0]))
    joined: list[list] = []
    for bbox, text in lines:
        last = joined[-1] if joined else None
        if last is not None and abs(last[1] - bbox[1]) < 2 and 0 <= bbox[0] - last[3] < 40:
            last[2] = f"{last[2]} {text}"
            last[3] = bbox[2]
        else:
            joined.append([bbox[0], bbox[1], text, bbox[2]])
    return [(x0, y0, text) for x0, y0, text, _ in joined]


def main() -> None:
    command, *args = sys.argv[1:]
    if command == "gif":
        gif(args[0], args[1])
    elif command == "stitch":
        out, cols, rest = args[0], int(args[1]), args[2:]
        if cols < 1 or len(rest) < 2 or len(rest) % 2 != 0:
            raise SystemExit("列の数と、見出しと PNG の組を渡してください")
        stitch(out, cols, [(rest[i], rest[i + 1]) for i in range(0, len(rest), 2)])
    elif command == "pdfclip":
        pdfclip(args[0], args[1], float(args[2]), int(args[3]), int(args[4]), args[5])
    else:
        raise SystemExit(f"知らない命令です：{command}")


if __name__ == "__main__":
    main()
