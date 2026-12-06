# /// script
# requires-python = ">=3.12"
# dependencies = ["pillow>=11"]
# ///
"""scripts/record-demos.ts が撮った枚から、README の GIF と比べる画像を作る（README「機能」「arXiv HTML、ar5iv との違い」）。

使い方：
  uv run scripts/demo_media.py gif <枚の JSON> <出力の GIF>
    枚の JSON は {"width": 幅, "frames": [{"path": JPEG のパス, "ms": その枚を出す長さ}, ...]}。
  uv run scripts/demo_media.py stitch <出力の PNG> <見出し> <PNG> [<見出し> <PNG> ...]
    PNG を横に並べ、それぞれの上に見出しを付ける。
"""

import json
import sys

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


def stitch(out: str, pairs: list[tuple[str, str]]) -> None:
    """PNG を横に並べ、上に見出しを付ける。間と外周は GAP、見出しの帯は LABEL_H。"""
    gap, label_h = 24, 56
    images = [Image.open(path).convert("RGB") for _, path in pairs]
    height = max(img.height for img in images)
    width = sum(img.width for img in images) + gap * (len(images) + 1)
    sheet = Image.new("RGB", (width, height + label_h + gap), "#f3f4f6")
    draw = ImageDraw.Draw(sheet)
    font = ImageFont.load_default(size=28)
    x = gap
    for (label, _), img in zip(pairs, images):
        draw.text((x, label_h // 2 + 4), label, fill="#111827", font=font, anchor="lm")
        sheet.paste(img, (x, label_h))
        draw.rectangle((x - 1, label_h - 1, x + img.width, label_h + img.height), outline="#d1d5db")
        x += img.width + gap
    sheet.save(out, optimize=True)


def main() -> None:
    command, *args = sys.argv[1:]
    if command == "gif":
        gif(args[0], args[1])
    elif command == "stitch":
        out, rest = args[0], args[1:]
        if len(rest) < 2 or len(rest) % 2 != 0:
            raise SystemExit("見出しと PNG を組で渡してください")
        stitch(out, [(rest[i], rest[i + 1]) for i in range(0, len(rest), 2)])
    else:
        raise SystemExit(f"知らない命令です：{command}")


if __name__ == "__main__":
    main()
