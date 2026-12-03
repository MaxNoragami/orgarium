"""Draw the Orgarium logos as SVG files.

The mark is an italic O drawn as a coil of wire, with an r woven through it:
the r's arm lies over the O, and the O's wires pass over the r's stem. The
letters are ETbb Italic and Bold Italic outlines, so the SVGs need no fonts.

Run from the repository root:

    python3 -m venv /tmp/logo-venv
    /tmp/logo-venv/bin/pip install fonttools
    /tmp/logo-venv/bin/python assets/logo/draw.py
"""
import math
import os

from fontTools.pens.boundsPen import BoundsPen
from fontTools.pens.svgPathPen import SVGPathPen
from fontTools.pens.transformPen import TransformPen
from fontTools.ttLib import TTFont

HERE = os.path.dirname(os.path.abspath(__file__))
FONTS = os.path.join(HERE, "..", "..", "crates", "page", "fonts")

CREAM = "#f3e6c8"
RUST = "#9b4a2c"
INK = "#1d1c1a"
ORANGE = "#d9825b"
# Org mode's logo colours.
ORG_TEAL = "#77aa99"
ORG_DARK = "#314b49"
ORG_MANE = "#d0764f"

# Layout in a 512 by 512 box.
O_CENTRE = (236, 250)
O_SIZE = 470
R_CENTRE = (322, 322)
R_SIZE = 440
SPIRAL_TURNS = 18
WIRE = 7       # width of a wire
EDGE = 6       # width of the O's own outline
GAP = 18       # band of background around the r
HALO = 3       # band of background around each wire where it passes over the r
# Where the O's wires pass over the r: the stem, below the join with the arm.
OVER = "190,512 300,512 322,372 330,325 270,325"


def glyph(font, char, centre, size):
    """The outline of one glyph as SVG path data, centred on centre."""
    f = TTFont(os.path.join(FONTS, font))
    glyphs = f.getGlyphSet()
    name = f.getBestCmap()[ord(char)]
    bounds = BoundsPen(glyphs)
    glyphs[name].draw(bounds)
    x0, y0, x1, y1 = bounds.bounds
    scale = size / f["head"].unitsPerEm
    ox = centre[0] - (x0 + x1) / 2 * scale
    oy = centre[1] + (y0 + y1) / 2 * scale
    pen = SVGPathPen(glyphs)
    glyphs[name].draw(TransformPen(pen, (scale, 0, 0, -scale, ox, oy)))
    return pen.getCommands()


def spiral(centre, r0, r1, turns, per_turn=8):
    """An Archimedean spiral as cubic curves, each following the spiral's tangent."""
    cx, cy = centre
    end = turns * 2 * math.pi
    k = (r1 - r0) / end
    n = int(turns * per_turn)
    h = end / n

    def point(a):
        r = r0 + k * a
        return cx + r * math.cos(a), cy + r * math.sin(a)

    def tangent(a):
        r = r0 + k * a
        return k * math.cos(a) - r * math.sin(a), k * math.sin(a) + r * math.cos(a)

    x, y = point(0)
    path = [f"M{x:.1f},{y:.1f}"]
    for i in range(n):
        a0, a1 = i * h, (i + 1) * h
        (x0, y0), (x1, y1) = point(a0), point(a1)
        (u0, v0), (u1, v1) = tangent(a0), tangent(a1)
        path.append(f"C{x0 + u0 * h / 3:.1f},{y0 + v0 * h / 3:.1f} "
                    f"{x1 - u1 * h / 3:.1f},{y1 - v1 * h / 3:.1f} {x1:.1f},{y1:.1f}")
    return " ".join(path)


O = glyph("ETbb-Italic.otf", "O", O_CENTRE, O_SIZE)
R = glyph("ETbb-BoldItalic.otf", "r", R_CENTRE, R_SIZE)
COIL = spiral(O_CENTRE, 4, 330, SPIRAL_TURNS)


def wires(colour, background, halo):
    """The O as wires: the coil inside the glyph plus the glyph's outline.
    With a halo, each wire first gets a band of background around it."""
    out = ""
    if halo:
        out += (f'<g clip-path="url(#o)"><path d="{COIL}" stroke="{background}" '
                f'stroke-width="{WIRE + 2 * halo}" fill="none"/></g>'
                f'<path d="{O}" fill="none" stroke="{background}" stroke-width="{EDGE + 2 * halo}"/>')
    out += (f'<g clip-path="url(#o)"><path d="{COIL}" stroke="{colour}" '
            f'stroke-width="{WIRE}" fill="none"/></g>'
            f'<path d="{O}" fill="none" stroke="{colour}" stroke-width="{EDGE}"/>')
    return out


def monogram(wire, background, letter):
    """The woven O and r on a given background colour."""
    return (f'<defs><clipPath id="o"><path d="{O}"/></clipPath>'
            f'<clipPath id="over"><polygon points="{OVER}"/></clipPath>'
            f'<mask id="under"><rect width="512" height="512" fill="#fff"/>'
            f'<polygon points="{OVER}" fill="#000"/></mask></defs>'
            + wires(wire, background, 0)
            # The r's gap is left out where the wires pass over it, so they run on across the stem.
            + f'<path d="{R}" fill="none" stroke="{background}" stroke-width="{GAP}" '
              f'stroke-linejoin="round" mask="url(#under)"/>'
            + f'<path d="{R}" fill="{letter}"/>'
            + f'<g clip-path="url(#over)">{wires(wire, background, HALO)}</g>')


def seal(disc):
    """The round logo. The O and the r stay cream; only the disc changes."""
    return (f'<circle cx="256" cy="256" r="240" fill="{disc}"/>'
            f'<circle cx="256" cy="256" r="222" fill="none" stroke="{CREAM}" '
            f'stroke-width="4" stroke-dasharray="2 9"/>'
            + monogram(CREAM, disc, CREAM))


def tile(background, wire):
    """The app icon: a rounded square."""
    return (f'<rect x="16" y="16" width="480" height="480" rx="108" fill="{background}"/>'
            + monogram(wire, background, CREAM))


LOGOS = {
    "seal-orange": seal(RUST),
    "seal-org-dark": seal(ORG_DARK),
    "tile-orange": tile(INK, ORANGE),
    "tile-org-teal": tile(INK, ORG_TEAL),
    "tile-org-dark": tile(ORG_DARK, ORG_TEAL),
    "tile-org-mane": tile(ORG_DARK, ORG_MANE),
}

if __name__ == "__main__":
    for name, body in LOGOS.items():
        svg = (f'<svg xmlns="http://www.w3.org/2000/svg" width="512" height="512" '
               f'viewBox="0 0 512 512">{body}</svg>\n')
        with open(os.path.join(HERE, name + ".svg"), "w") as f:
            f.write(svg)
