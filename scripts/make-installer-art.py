"""Draws the pictures for the installers from the logo files in assets/brand.

- packaging/macos/dmg-background.png and dmg-background@2x.png: the Mac disk
  image window (640 x 420 points), with the logo, a line saying what to do and
  an arrow from the app to Applications. The icon centres must match
  packaging/macos/dmg-settings.py.
- packaging/windows/wizard-*.bmp: the pictures in the Windows installer.

Flat colours from the logo, no gradients. Needs cairosvg and pillow.
Usage: python scripts/make-installer-art.py
"""

import io
from pathlib import Path

import cairosvg
from PIL import Image, ImageDraw, ImageFont

ROOT = Path(__file__).resolve().parent.parent
BRAND = ROOT / "assets" / "brand"
FONTS = ROOT / "assets" / "fonts"
MAC = ROOT / "packaging" / "macos"
WIN = ROOT / "packaging" / "windows"

PAPER = "#F2E9DA"
INK = "#1C1A17"
SOFT_INK = "#6E665A"
WOOD = "#E0822F"

WIDTH, HEIGHT = 640, 420
# Icon centres, in points from the top left. Must match dmg-settings.py.
APP_CENTRE = (170, 225)
APPLICATIONS_CENTRE = (470, 225)


def svg_image(path, width):
    png = cairosvg.svg2png(url=str(path), output_width=round(width))
    return Image.open(io.BytesIO(png)).convert("RGBA")


def font(weight, size):
    return ImageFont.truetype(str(FONTS / f"SoundcrateSans-{weight}.ttf"), round(size))


def centred_text(draw, text, fnt, fill, centre_x, top):
    left, _, right, _ = draw.textbbox((0, 0), text, font=fnt)
    draw.text((centre_x - (right - left) / 2 - left, top), text, font=fnt, fill=fill)


def dmg_background(scale):
    s = scale
    img = Image.new("RGBA", (WIDTH * s, HEIGHT * s), PAPER)
    logo = svg_image(BRAND / "soundcrate-logo.svg", 150 * s)
    img.alpha_composite(logo, (24 * s, 20 * s))
    draw = ImageDraw.Draw(img)
    # English first; the second line covers the app's other two languages.
    centred_text(draw, "Drag Soundcrate to Applications", font("SemiBold", 19 * s), INK, WIDTH * s / 2, 84 * s)
    centred_text(
        draw,
        "Arraste para Aplicativos · Arrastra a Aplicaciones",
        font("Regular", 13 * s),
        SOFT_INK,
        WIDTH * s / 2,
        112 * s,
    )
    # A flat arrow between the two icons.
    y = APP_CENTRE[1] * s
    x0 = (APP_CENTRE[0] + 82) * s
    x1 = (APPLICATIONS_CENTRE[0] - 82) * s
    head = 16 * s
    draw.rounded_rectangle((x0, y - 3 * s, x1 - head + 2 * s, y + 3 * s), radius=3 * s, fill=WOOD)
    draw.polygon([(x1 - head, y - 13 * s), (x1, y), (x1 - head, y + 13 * s)], fill=WOOD)
    return img.convert("RGB")


def wizard(width, height):
    """The tall picture on the left of the first and last installer pages."""
    img = Image.new("RGBA", (width, height), PAPER)
    mark = svg_image(BRAND / "soundcrate-mark.svg", width * 0.74)
    img.alpha_composite(mark, ((width - mark.width) // 2, round(height * 0.36 - mark.height / 2)))
    return img.convert("RGB")


def wizard_small(size):
    """The small square in the top right of the other installer pages."""
    img = Image.new("RGBA", (size, size), PAPER)
    mark = svg_image(BRAND / "soundcrate-mark.svg", size * 0.86)
    img.alpha_composite(mark, ((size - mark.width) // 2, (size - mark.height) // 2))
    return img.convert("RGB")


def main():
    MAC.mkdir(parents=True, exist_ok=True)
    WIN.mkdir(parents=True, exist_ok=True)
    dmg_background(1).save(MAC / "dmg-background.png", dpi=(72, 72))
    dmg_background(2).save(MAC / "dmg-background@2x.png", dpi=(144, 144))
    # Inno Setup picks the size that fits the screen's scaling: 100, 150 and 200 %.
    for pct, (w, h), small in ((100, (164, 314), 55), (150, (246, 471), 82), (200, (328, 628), 110)):
        wizard(w, h).save(WIN / f"wizard-{pct}.bmp")
        wizard_small(small).save(WIN / f"wizard-small-{pct}.bmp")


if __name__ == "__main__":
    main()
