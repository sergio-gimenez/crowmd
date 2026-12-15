"""Frame raw Lucent window shots for the README and the website.

    python3 frame.py RAW_DIR OUT_DIR

RAW_DIR holds the 2x PNGs that shots.sh captures under Xvfb. Without a
compositor GTK draws a solid resize frame instead of rounded corners and a
shadow, so this crops the frame and adds libadwaita's corners and a soft
shadow. Two kinds of image come out:

- glass: the window keeps its translucency, on a transparent canvas. The
  website lays it over its own backdrop, which then shows through the glass.
- flat: the same window laid on an original backdrop, for places that
  cannot draw one (the README on GitHub, the guide pages).
"""

import sys
from pathlib import Path

from PIL import Image, ImageChops, ImageDraw, ImageFilter

CROP = 8  # GTK's resize frame, in device pixels at 2x
RADIUS = 30  # libadwaita's 15px window corner, at 2x
PAD = 140  # room for the shadow

# Base color, then blurred blobs of light: (color, x, y, radius x, radius y),
# positions and radii as fractions of the image. The site's CSS backdrop uses
# the same colors.
BACKDROPS = {
    "dark": (
        "#0c1322",
        [
            ("#3d63e0", 0.18, 0.22, 0.42, 0.34),
            ("#7b4fd6", 0.86, 0.30, 0.36, 0.40),
            ("#1f9e9a", 0.28, 0.92, 0.40, 0.30),
            ("#d0628f", 0.78, 0.96, 0.30, 0.22),
            ("#5a86ff", 0.55, 0.55, 0.22, 0.18),
        ],
    ),
    "light": (
        "#e8ecf6",
        [
            ("#9db8ff", 0.16, 0.20, 0.42, 0.34),
            ("#cfb0f5", 0.86, 0.28, 0.38, 0.40),
            ("#93ddd4", 0.26, 0.92, 0.40, 0.30),
            ("#ffc3d4", 0.80, 0.96, 0.30, 0.22),
            ("#b9ccff", 0.55, 0.55, 0.22, 0.18),
        ],
    ),
}


def backdrop(style, size):
    w, h = size
    base, blobs = BACKDROPS[style]
    im = Image.new("RGB", size, base)
    strength = 210 if style == "dark" else 230
    for color, cx, cy, rx, ry in blobs:
        mask = Image.new("L", size, 0)
        box = [(cx - rx) * w, (cy - ry) * h, (cx + rx) * w, (cy + ry) * h]
        ImageDraw.Draw(mask).ellipse(box, fill=strength)
        mask = mask.filter(ImageFilter.GaussianBlur(min(w, h) * 0.16))
        im = Image.composite(Image.new("RGB", size, color), im, mask)
    # A little grain, so the gradients don't band.
    grain = Image.effect_noise(size, 5).convert("RGB")
    return ImageChops.overlay(im, grain)


def window(path):
    s = Image.open(path).convert("RGBA")
    s = s.crop((CROP, CROP, s.width - CROP, s.height - CROP))
    mask = Image.new("L", s.size, 0)
    ImageDraw.Draw(mask).rounded_rectangle([0, 0, s.width - 1, s.height - 1], RADIUS, fill=255)
    s.putalpha(ImageChops.multiply(s.getchannel("A"), mask))
    return s, mask


def glass(path):
    s, mask = window(path)
    W, H = s.width + 2 * PAD, s.height + 2 * PAD
    out = Image.new("RGBA", (W, H), (0, 0, 0, 0))
    for blur, dy, alpha in ((56, 36, 120), (10, 4, 70)):
        sh = Image.new("L", (W, H), 0)
        sh.paste(mask.point(lambda v: v * alpha // 255), (PAD, PAD + dy))
        layer = Image.new("RGBA", (W, H), (0, 0, 10, 0))
        layer.putalpha(sh.filter(ImageFilter.GaussianBlur(blur)))
        out = Image.alpha_composite(out, layer)
    # The shadow must not show through the glass.
    hole = Image.new("L", (W, H), 255)
    hole.paste(ImageChops.invert(mask), (PAD, PAD))
    out.putalpha(ImageChops.multiply(out.getchannel("A"), hole))
    out.alpha_composite(s, (PAD, PAD))
    return out


def flat(path, style):
    g = glass(path)
    bg = backdrop(style, g.size).convert("RGBA")
    bg.alpha_composite(g)
    return bg.convert("RGB")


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

    for style in ("dark", "light"):
        save(glass(raw / f"hero-{style}.png"), f"hero-{style}.webp", 90)
        save(flat(raw / f"hero-{style}.png", style), f"readme-{style}.webp")
        save(fit(flat(raw / f"split-{style}.png", style), 2000), f"split-{style}.webp")
    for name in ("sidebar", "preview", "vim"):
        save(fit(flat(raw / f"{name}-dark.png", "dark"), 2000), f"{name}.webp")
    for scheme in ("adwaita", "catppuccin", "rose-pine", "tokyo-night", "gruvbox", "solarized"):
        save(fit(flat(raw / f"scheme-{scheme}.png", "dark"), 1100), f"schemes/{scheme}.webp", 84)


if __name__ == "__main__":
    main(*sys.argv[1:3])
