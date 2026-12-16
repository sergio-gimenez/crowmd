"""Frame raw CrowMD window shots for the README and the website.

    python3 frame.py RAW_DIR OUT_DIR

RAW_DIR holds the 2x PNGs that shots.sh captures under Xvfb. Without a
compositor GTK draws a solid resize frame instead of rounded corners and a
shadow, so this crops the frame and adds libadwaita's corners and a soft
shadow, on a transparent canvas that works on light and dark pages.
"""

import sys
from pathlib import Path

from PIL import Image, ImageChops, ImageDraw, ImageFilter

CROP = 8  # GTK's resize frame, in device pixels at 2x
RADIUS = 30  # libadwaita's 15px window corner, at 2x
PAD = 140  # room for the shadow


def window(path):
    s = Image.open(path).convert("RGBA")
    s = s.crop((CROP, CROP, s.width - CROP, s.height - CROP))
    mask = Image.new("L", s.size, 0)
    ImageDraw.Draw(mask).rounded_rectangle([0, 0, s.width - 1, s.height - 1], RADIUS, fill=255)
    s.putalpha(ImageChops.multiply(s.getchannel("A"), mask))
    return s, mask


def frame(path, shadow=1.0):
    s, mask = window(path)
    W, H = s.width + 2 * PAD, s.height + 2 * PAD
    out = Image.new("RGBA", (W, H), (0, 0, 0, 0))
    for blur, dy, alpha in ((56, 36, 120), (10, 4, 70)):
        alpha = round(alpha * shadow)
        sh = Image.new("L", (W, H), 0)
        sh.paste(mask.point(lambda v: v * alpha // 255), (PAD, PAD + dy))
        layer = Image.new("RGBA", (W, H), (0, 0, 10, 0))
        layer.putalpha(sh.filter(ImageFilter.GaussianBlur(blur)))
        out = Image.alpha_composite(out, layer)
    out.alpha_composite(s, (PAD, PAD))
    return out


def fit(im, width):
    if im.width <= width:
        return im
    return im.resize((width, round(im.height * width / im.width)), Image.LANCZOS)


def main(raw, out):
    raw, out = Path(raw), Path(out)
    (out / "schemes").mkdir(parents=True, exist_ok=True)

    def save(im, name, quality=86):
        im.save(out / name, quality=quality, method=6)
        print(name, im.size)

    # A light window sits on a light page, where a full shadow looks like soot.
    for style, shadow in (("dark", 1.0), ("light", 0.45)):
        save(frame(raw / f"hero-{style}.png", shadow), f"hero-{style}.webp", 90)
        save(fit(frame(raw / f"split-{style}.png", shadow), 2000), f"split-{style}.webp")
    for name in ("sidebar", "preview", "vim"):
        save(fit(frame(raw / f"{name}-dark.png"), 2000), f"{name}.webp")
    for scheme in ("adwaita", "catppuccin", "rose-pine", "tokyo-night", "gruvbox", "solarized"):
        save(fit(frame(raw / f"scheme-{scheme}.png"), 1100), f"schemes/{scheme}.webp", 84)


if __name__ == "__main__":
    main(*sys.argv[1:3])
