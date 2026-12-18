#!/usr/bin/env python3
"""Draws Soundcrate's icon and logo and builds the app icons from them.

The drawing is a wooden record crate with its lid swung open and three records
coming out of it. Each record's label shows a kind of sample: a loop, a
one-shot and a wave. In the name, the first "o" is drawn as a record. Flat
colours only: no gradients, glows or soft shadows.

Writes:
  assets/brand/soundcrate-icon.svg        the app icon, 1024 x 1024
  assets/brand/soundcrate-icon-small.svg  a simpler icon for 16 to 48 px
  assets/brand/soundcrate-mark.svg        the crate and records alone, no tile
  assets/brand/soundcrate-logo.svg        crate and name, dark text (light backgrounds)
  assets/brand/soundcrate-logo-dark.svg   crate and name, light text (dark backgrounds)
  assets/brand/social-preview.png         1280 x 640 card for the GitHub repository
  assets/icons/soundcrate.icns            macOS, on Apple's icon grid
  assets/icons/soundcrate.ico             Windows, 16 to 256 px
  assets/icons/soundcrate-512.png         Linux and anywhere else
  assets/icons/soundcrate-64.png          the small logo in the app's top bar

The name is set in Unbounded Black (SIL Open Font License 1.1) and turned into
outlines, so nobody needs the font to see it. To run this, get Unbounded Black
as .ttf or .woff2 (Google Fonts, or the npm package @fontsource/unbounded) and
pip install cairosvg pillow fonttools brotli.

Usage: python scripts/make-icons.py --font PATH/TO/Unbounded-Black.ttf
"""

import argparse
import io
import math
from pathlib import Path

import cairosvg
from fontTools.pens.boundsPen import BoundsPen
from fontTools.pens.svgPathPen import SVGPathPen
from fontTools.pens.transformPen import TransformPen
from fontTools.ttLib import TTFont
from PIL import Image

ROOT = Path(__file__).resolve().parent.parent
BRAND = ROOT / "assets" / "brand"
ICONS = ROOT / "assets" / "icons"

INK = "#1C1A17"
PAPER = "#F2E9DA"
TILE = "#1F6F66"
GREEN = "#8FD43A"
WOOD_TOP = "#F7C27E"
WOOD_BOARD = "#E0822F"
WOOD_POST = "#F19D4C"
SLAT_GAP = "#9A4B18"
INSIDE = "#3A2416"
GROOVE = "#3A3631"
PAPER_GROOVE = "#CFC3AE"

# The crate, seen from the front, and its lid swung open on the right.
CRATE = (212, 580, 812, 830)  # left, top, right, bottom
POST = 46
LID = (664, 296, 160, 300, 32)  # x, y, width, height, degrees turned about the hinge
HINGE = (812, 584)
# The records coming out, each with a kind of sample on its label.
RECORD_R = 142
RECORDS = ((340, 490, "loop"), (684, 490, "hit"), (512, 420, "wave"))


def turned(x, y, deg, about):
    a = math.radians(deg)
    dx, dy = x - about[0], y - about[1]
    return (about[0] + dx * math.cos(a) - dy * math.sin(a), about[1] + dx * math.sin(a) + dy * math.cos(a))


def lid_corners():
    x, y, w, h, deg = LID
    return [turned(px, py, deg, HINGE) for px, py in ((x, y), (x + w, y), (x + w, y + h), (x, y + h))]


def mark_box():
    """The drawing's own box: the records, the lid and the crate."""
    xs = [CRATE[0], CRATE[2]] + [p[0] for p in lid_corners()]
    xs += [x + d for x, _, _ in RECORDS for d in (-RECORD_R, RECORD_R)]
    ys = [CRATE[3]] + [p[1] for p in lid_corners()] + [y - RECORD_R for _, y, _ in RECORDS]
    return (min(xs), min(ys), max(xs), max(ys))


def svg(w, h, body, defs=""):
    d = f"<defs>{defs}</defs>" if defs else ""
    return (
        f'<svg xmlns="http://www.w3.org/2000/svg" width="{w:.0f}" height="{h:.0f}" '
        f'viewBox="0 0 {w:.0f} {h:.0f}">{d}{body}</svg>\n'
    )


def ring(cx, cy, r):
    """A circle as path data, to cut holes with fill-rule evenodd."""
    return f"M{cx - r:.1f} {cy:.1f} a{r:.1f} {r:.1f} 0 1 0 {2 * r:.1f} 0 a{r:.1f} {r:.1f} 0 1 0 {-2 * r:.1f} 0 Z"


def label_icon(kind, cx, cy, s, colour=INK):
    """What kind of sample is on the record: a loop, a one-shot, a wave."""
    k = s / 50
    g = f'transform="translate({cx} {cy}) scale({k:.4f})"'
    if kind == "loop":
        return (
            f'<g {g}><path d="M18.4 15.4 A24 24 0 1 1 17.0 -17.0" fill="none" stroke="{colour}" '
            'stroke-width="9" stroke-linecap="round"/>'
            f'<path d="M28.3 -5.7 L4.9 -10.6 L23.3 -29.0 Z" fill="{colour}" '
            f'stroke="{colour}" stroke-width="3" stroke-linejoin="round"/></g>'
        )
    if kind == "hit":
        return f'<g {g}><path d="M-28 22 V-26 C-14 2 4 16 30 22 Z" fill="{colour}" stroke="{colour}" stroke-width="4" stroke-linejoin="round"/></g>'
    return (
        f'<g {g}><path d="M-32 0 H-22 L-13 -20 L-4 22 L6 -28 L15 14 L22 0 H32" fill="none" '
        f'stroke="{colour}" stroke-width="8" stroke-linecap="round" stroke-linejoin="round"/></g>'
    )


def record(cx, cy, kind, small):
    r = RECORD_R
    out = [
        f'<circle cx="{cx}" cy="{cy}" r="{r}" fill="{INK}"/>',
        # A thin edge, so overlapping records stay apart.
        f'<circle cx="{cx}" cy="{cy}" r="{r - 5}" fill="none" stroke="{GROOVE}" stroke-width="6"/>',
    ]
    if small:
        out.append(f'<circle cx="{cx}" cy="{cy}" r="{r * 0.5:.1f}" fill="{GREEN}"/>')
    else:
        for f in (0.82, 0.67):
            out.append(f'<circle cx="{cx}" cy="{cy}" r="{r * f:.1f}" fill="none" stroke="{GROOVE}" stroke-width="6"/>')
        out.append(f'<circle cx="{cx}" cy="{cy}" r="{r * 0.46:.1f}" fill="{GREEN}"/>')
        out.append(label_icon(kind, cx, cy, r * 0.46))
    return "".join(out)


def lid(small):
    x, y, w, h, deg = LID
    out = f'<rect x="{x}" y="{y}" width="{w}" height="{h}" rx="12" fill="{WOOD_POST}"/>'
    if not small:
        out += f'<path d="M{x + 16} {y + 100} H{x + w - 16} M{x + 16} {y + 200} H{x + w - 16}" stroke="{SLAT_GAP}" stroke-width="12"/>'
    return f'<g transform="rotate({deg} {HINGE[0]} {HINGE[1]})">{out}</g>'


def crate(small):
    x0, y0, x1, y1 = CRATE
    out = [
        f'<rect x="{x0}" y="{y0}" width="{x1 - x0}" height="{y1 - y0}" rx="12" fill="{WOOD_BOARD}"/>',
        # Corner posts and the top rail.
        f'<rect x="{x0}" y="{y0}" width="{POST}" height="{y1 - y0}" rx="12" fill="{WOOD_POST}"/>',
        f'<rect x="{x1 - POST}" y="{y0}" width="{POST}" height="{y1 - y0}" rx="12" fill="{WOOD_POST}"/>',
        f'<rect x="{x0}" y="{y0}" width="{x1 - x0}" height="32" rx="12" fill="{WOOD_TOP}"/>',
    ]
    gaps = (705,) if small else (690, 764)
    for gy in gaps:
        out.append(f'<path d="M{x0 + POST} {gy} H{x1 - POST}" stroke="{SLAT_GAP}" stroke-width="{18 if small else 14}"/>')
    if not small:
        out.append(f'<rect x="446" y="626" width="132" height="32" rx="16" fill="{INSIDE}"/>')
    return "".join(out)


def mark(small=False):
    """Lid, the dark opening, the records, then the crate's front over them."""
    x0, y0, x1, _ = CRATE
    left, right, middle = RECORDS
    return (
        lid(small)
        + f'<rect x="{x0 + 10}" y="{y0 - 24}" width="{x1 - x0 - 20}" height="44" fill="{INSIDE}"/>'
        + record(*left, small)
        + record(*right, small)
        + record(*middle, small)
        + crate(small)
    )


def icon(small=False):
    x0, y0, x1, y1 = mark_box()
    s = min(640 / (x1 - x0), 580 / (y1 - y0))
    # Centred on the crate, with a little room for the lid on the right.
    cx, cy = (CRATE[0] + CRATE[2]) / 2 + (x1 - CRATE[2]) / 3, (y0 + y1) / 2
    body = (
        f'<rect width="1024" height="1024" rx="228" fill="{TILE}"/>'
        f'<g transform="translate(512 {512 + 8}) scale({s:.4f}) translate({-cx:.1f} {-cy:.1f})">{mark(small)}</g>'
    )
    return svg(1024, 1024, body)


def placed_mark(x, y, height):
    x0, y0, x1, y1 = mark_box()
    s = height / (y1 - y0)
    return (
        f'<g transform="translate({x:.1f} {y:.1f}) scale({s:.5f}) translate({-x0:.1f} {-y0:.1f})">{mark()}</g>',
        (x1 - x0) * s,
        s,
    )


def wordmark(font_path, x0, baseline, size, tracking=-20):
    """The name as outlines, without its first 'o', and where that 'o' sits."""
    font = TTFont(font_path)
    glyphs = font.getGlyphSet()
    cmap = font.getBestCmap()
    k = size / font["head"].unitsPerEm
    pen = SVGPathPen(glyphs)
    x = 0.0
    hole = None
    for ch in "Soundcrate":
        g = glyphs[cmap[ord(ch)]]
        if ch == "o" and hole is None:
            # Left out: name() draws a record in its place.
            bp = BoundsPen(glyphs)
            g.draw(bp)
            a, b, c, d = bp.bounds
            hole = (x0 + (x + (a + c) / 2) * k, baseline - (b + d) / 2 * k, (d - b) * k)
        else:
            g.draw(TransformPen(pen, (k, 0, 0, -k, x0 + x * k, baseline)))
        x += g.width + tracking
    return pen.getCommands(), hole, x0 + (x - tracking) * k


def ring(cx, cy, r):
    """A circle as path data, to cut holes with fill-rule evenodd."""
    return f"M{cx - r:.1f} {cy:.1f} a{r:.1f} {r:.1f} 0 1 0 {2 * r:.1f} 0 a{r:.1f} {r:.1f} 0 1 0 {-2 * r:.1f} 0 Z"


def name(font_path, x0, baseline, size, ink, groove):
    words, (hx, hy, hh), end = wordmark(font_path, x0, baseline, size)
    # The first "o" is a record in the letters' own colour, a little taller
    # than the x-height so it reads as round next to the wide letters.
    r = hh * 0.54
    rings = "".join(
        f'<circle cx="{hx:.1f}" cy="{hy:.1f}" r="{r * f:.1f}" fill="none" stroke="{groove}" '
        f'stroke-width="{r * 0.045:.1f}"/>'
        for f in (0.84, 0.69, 0.54)
    )
    # The spindle hole is cut through, so the page shows in it.
    record = (
        f'<path d="{ring(hx, hy, r)}{ring(hx, hy, r * 0.07)}" fill="{ink}" fill-rule="evenodd"/>{rings}'
        f'<path d="{ring(hx, hy, r * 0.34)}{ring(hx, hy, r * 0.07)}" fill="{GREEN}" fill-rule="evenodd"/>'
    )
    return f'<path d="{words}" fill="{ink}"/>{record}', end


def logo(font_path, ink, groove):
    """Mark and name side by side; the name stands on the crate's foot."""
    h = 220
    m, mw, k = placed_mark(10, 10, h)
    crate_h = (CRATE[3] - CRATE[1]) * k
    size = crate_h * 0.86 / 0.768
    text, end = name(font_path, 10 + mw + 16, 10 + h, size, ink, groove)
    return svg(end + 12, h + 24, m + text)


def social(font_path):
    """The light logo, centred on paper, as wide as fits."""
    h = 220
    m, mw, k = placed_mark(0, 0, h)
    size = (CRATE[3] - CRATE[1]) * k * 0.86 / 0.768
    text, end = name(font_path, mw + 16, h, size, INK, GROOVE)
    s = min(1040 / end, 320 / h)
    x0, y0 = (1280 - end * s) / 2, (640 - h * s) / 2
    body = (
        f'<rect width="1280" height="640" fill="{PAPER}"/>'
        f'<g transform="translate({x0:.1f} {y0:.1f}) scale({s:.4f})">{m}{text}</g>'
    )
    return svg(1280, 640, body)


def render(text, w, h=None):
    png = cairosvg.svg2png(bytestring=text.encode(), output_width=w, output_height=h or w)
    return Image.open(io.BytesIO(png)).convert("RGBA")


def mac_grid(text):
    """Apple's grid: the rounded square is 824 of 1024, with 100 around it."""
    head, rest = text.split(">", 1)
    inner = rest.rsplit("</svg>", 1)[0]
    return head + f'><g transform="translate(100 100) scale({824 / 1024:.6f})">{inner}</g></svg>'


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--font", required=True, help="Unbounded Black, .ttf or .woff2")
    font = ap.parse_args().font

    BRAND.mkdir(parents=True, exist_ok=True)
    ICONS.mkdir(parents=True, exist_ok=True)
    big, small = icon(), icon(small=True)
    (BRAND / "soundcrate-icon.svg").write_text(big)
    (BRAND / "soundcrate-icon-small.svg").write_text(small)
    m, mw, _ = placed_mark(0, 0, 400)
    (BRAND / "soundcrate-mark.svg").write_text(svg(mw, 400, m))
    (BRAND / "soundcrate-logo.svg").write_text(logo(font, INK, GROOVE))
    # On dark pages the record turns light, with darker grooves.
    (BRAND / "soundcrate-logo-dark.svg").write_text(logo(font, PAPER, PAPER_GROOVE))
    render(social(font), 1280, 640).convert("RGB").save(BRAND / "social-preview.png", optimize=True)

    render(mac_grid(big), 1024).save(ICONS / "soundcrate.icns")
    render(big, 512).save(ICONS / "soundcrate-512.png", optimize=True)
    # Small sizes come from the simpler drawing so they stay readable.
    frames = [render(small if s <= 48 else big, s) for s in (16, 24, 32, 48, 64, 128, 256)]
    frames[-1].save(ICONS / "soundcrate.ico", append_images=frames[:-1], sizes=[f.size for f in frames])
    render(small, 64).save(ICONS / "soundcrate-64.png", optimize=True)
    print("done")


if __name__ == "__main__":
    main()
