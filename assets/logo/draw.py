"""Draw the Orgarium logos as SVG files.

The mark is an italic O drawn as a coil of wire, with an r woven through it:
the r's arm lies over the O, and the O's wires pass over the r's stem. The
letters are ETbb Italic and Bold Italic outlines, so the SVGs need no fonts.

Run from the repository root:

    python3 -m venv /tmp/logo-venv
    /tmp/logo-venv/bin/pip install fonttools
    /tmp/logo-venv/bin/python assets/logo/draw.py

With no arguments it draws every file in this folder. A command draws one piece in any colours:

    draw.py banner --letters ink --dark-letters github-white -o banner.svg
    draw.py seal --help
"""
import argparse
import math
import os
import re
import sys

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
# The text on GitHub's dark theme.
GITHUB_WHITE = "#f0f6fc"
# The names the command line takes for colours.
COLOURS = {"cream": CREAM, "rust": RUST, "ink": INK, "orange": ORANGE, "org-teal": ORG_TEAL, "org-dark": ORG_DARK,
           "org-mane": ORG_MANE, "github-white": GITHUB_WHITE}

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


def seal(disc, ink=CREAM):
    """The round logo: the O, the r, and a dotted ring in `ink` on a disc."""
    return (f'<circle cx="256" cy="256" r="240" fill="{disc}"/>'
            f'<circle cx="256" cy="256" r="222" fill="none" stroke="{ink}" '
            f'stroke-width="4" stroke-dasharray="2 9"/>'
            + monogram(ink, disc, ink))


def tile(ground, wires, letter=CREAM):
    """The app icon: a rounded square."""
    return (f'<rect x="16" y="16" width="480" height="480" rx="108" fill="{ground}"/>'
            + monogram(wires, ground, letter))


def origin(font, char, centre, size):
    """Where `glyph` puts the pen for `char` centred on `centre`: its origin, baseline and scale."""
    f = TTFont(os.path.join(FONTS, font))
    glyphs = f.getGlyphSet()
    bounds = BoundsPen(glyphs)
    glyphs[f.getBestCmap()[ord(char)]].draw(bounds)
    x0, y0, x1, y1 = bounds.bounds
    scale = size / f["head"].unitsPerEm
    return centre[0] - (x0 + x1) / 2 * scale, centre[1] + (y0 + y1) / 2 * scale, scale


def word(font, text, x, baseline, scale):
    """`text` set from the pen at `x` on `baseline`, as SVG path data, and the bounds of its ink."""
    f = TTFont(os.path.join(FONTS, font))
    glyphs, cmap, advances = f.getGlyphSet(), f.getBestCmap(), f["hmtx"]
    pen, bounds = SVGPathPen(glyphs), BoundsPen(glyphs)
    for char in text:
        name = cmap[ord(char)]
        at = (scale, 0, 0, -scale, x, baseline)
        glyphs[name].draw(TransformPen(pen, at))
        glyphs[name].draw(TransformPen(bounds, at))
        x += advances[name][0] * scale
    return pen.getCommands(), bounds.bounds


def ink_bounds(font, char, centre, size):
    """The bounds of one glyph's ink, placed as `glyph` places it."""
    x, baseline, scale = origin(font, char, centre, size)
    return word(font, char, x, baseline, scale)[1]


def weave_rules():
    """The clips and masks the banner's layers share. Where `monogram` paints a band of background, these cut
    the band out, so each layer sits on any ground."""
    room = 'maskUnits="userSpaceOnUse" x="-2000" y="-2000" width="8000" height="6000"'
    whole = '<rect x="-2000" y="-2000" width="8000" height="6000" fill="#fff"/>'
    halos = (f'<g clip-path="url(#over)"><g clip-path="url(#o)"><path d="{COIL}" stroke="#000" '
             f'stroke-width="{WIRE + 2 * HALO}" fill="none"/></g>'
             f'<path d="{O}" fill="none" stroke="#000" stroke-width="{EDGE + 2 * HALO}"/></g>')
    return (f'<defs><clipPath id="o"><path d="{O}"/></clipPath>'
            f'<clipPath id="over"><polygon points="{OVER}"/></clipPath>'
            f'<mask id="clear-of-r" {room}>{whole}<path d="{R}" fill="#000" stroke="#000" '
            f'stroke-width="{GAP}" stroke-linejoin="round"/></mask>'
            f'<mask id="clear-of-wires" {room}>{whole}{halos}</mask></defs>')


def banner(rest="garium"):
    """The mark, then the rest of the name in the r's face from the r on: the logo begins the word.
    Returns the wires, drawn in `wire`, and the letters, drawn in `letters`, as functions of their colours,
    and the viewBox they share. The two never overlap, so a theme can colour each on its own."""
    x, baseline, scale = origin("ETbb-BoldItalic.otf", "r", R_CENTRE, R_SIZE)
    f = TTFont(os.path.join(FONTS, "ETbb-BoldItalic.otf"))
    x += f["hmtx"][f.getBestCmap()[ord("r")]][0] * scale
    text, (tx0, ty0, tx1, ty1) = word("ETbb-BoldItalic.otf", rest, x, baseline, scale)
    ox0, oy0, ox1, oy1 = ink_bounds("ETbb-Italic.otf", "O", O_CENTRE, O_SIZE)
    pad = EDGE + 4
    left, top = min(ox0, tx0) - pad, min(oy0, ty0) - pad
    right, bottom = max(ox1, tx1) + pad, max(oy1, ty1) + pad
    box = f"{left:.0f} {top:.0f} {right - left:.0f} {bottom - top:.0f}"

    def wire_layer(colour):
        return (f'<g mask="url(#clear-of-r)">{wires(colour, None, 0)}</g>'
                f'<g clip-path="url(#over)">{wires(colour, None, 0)}</g>')

    def letter_layer(colour):
        return (f'<path d="{R}" fill="{colour}" mask="url(#clear-of-wires)"/>'
                f'<path d="{text}" fill="{colour}"/>')

    return wire_layer, letter_layer, box


WIRE_LAYER, LETTER_LAYER, BANNER_BOX = banner()


def mark(edge=34, gap=40, halo=16):
    """The woven O and r drawn as an icon, with nothing behind them: the header's way to the dashboard. At icon
    sizes the coil would blur, so the O is one thick outline, still passing over the r's stem and under the rest of
    it, with gaps as much wider. Returns the shared clips and masks, the ring and the r as layers that never
    overlap, as functions of their colours, so the app can draw them grey at rest and in the logo's colours on
    hover, and a square viewBox."""
    ox0, oy0, ox1, oy1 = ink_bounds("ETbb-Italic.otf", "O", O_CENTRE, O_SIZE)
    rx0, ry0, rx1, ry1 = ink_bounds("ETbb-BoldItalic.otf", "r", R_CENTRE, R_SIZE)
    pad = edge / 2 + 4
    left, top = min(ox0, rx0) - pad, min(oy0, ry0) - pad
    side = max(max(ox1, rx1) + pad - left, max(oy1, ry1) + pad - top)
    room = 'maskUnits="userSpaceOnUse" x="-2000" y="-2000" width="8000" height="6000"'
    whole = '<rect x="-2000" y="-2000" width="8000" height="6000" fill="#fff"/>'
    rules = (f'<defs><clipPath id="over"><polygon points="{OVER}"/></clipPath>'
             f'<mask id="ring-clear-of-r" {room}>{whole}<path d="{R}" fill="#000" stroke="#000" '
             f'stroke-width="{gap}" stroke-linejoin="round"/></mask>'
             f'<mask id="r-clear-of-ring" {room}>{whole}<g clip-path="url(#over)">'
             f'<path d="{O}" fill="none" stroke="#000" stroke-width="{edge + 2 * halo}"/></g></mask></defs>')

    def wire_layer(colour):
        ring = f'<path d="{O}" fill="none" stroke="{colour}" stroke-width="{edge}"/>'
        return f'<g mask="url(#ring-clear-of-r)">{ring}</g><g clip-path="url(#over)">{ring}</g>'

    def letter_layer(colour):
        return f'<path d="{R}" fill="{colour}" mask="url(#r-clear-of-ring)"/>'

    return rules, wire_layer, letter_layer, f"{left:.0f} {top:.0f} {side:.0f} {side:.0f}"


MARK_RULES, MARK_WIRE_LAYER, MARK_LETTER_LAYER, MARK_BOX = mark()


def themed(rules, wires, letters):
    """`rules` then two layers, each given as (colour, colour on a dark page or None, layer as a function of its
    colour). Given a dark colour, a style inside the SVG switches to it under `prefers-color-scheme: dark`. In an
    `<img>` that query follows the `color-scheme` of the page showing it, which GitHub sets from its theme. The
    style wins over each layer's group `stroke` or `fill`, which stays the light colour for viewers that ignore it."""
    light, dark, body = [], [], rules
    for name, prop, (colour, dark_colour, layer) in (("wires", "stroke", wires), ("letters", "fill", letters)):
        if dark_colour:
            light.append(f".{name}{{{prop}:{colour}}}")
            dark.append(f".{name}{{{prop}:{dark_colour}}}")
            body += f'<g class="{name}" {prop}="{colour}">{layer("inherit")}</g>'
        else:
            body += layer(colour)
    if not dark:
        return body
    return f'<style>{"".join(light)}@media (prefers-color-scheme: dark){{{"".join(dark)}}}</style>' + body


def banner_art(wires, letters, dark_wires=None, dark_letters=None):
    """The banner, each layer switching to its dark colour, if given, on a dark page."""
    return themed(weave_rules(), (wires, dark_wires, WIRE_LAYER), (letters, dark_letters, LETTER_LAYER))


def mark_art(wires, letter, dark_wires=None, dark_letter=None):
    """The mark, each layer switching to its dark colour, if given, on a dark page."""
    return themed(MARK_RULES, (wires, dark_wires, MARK_WIRE_LAYER), (letter, dark_letter, MARK_LETTER_LAYER))


def svg(body, box, width=None):
    """A whole SVG file around `body`, `width` wide if given, else as wide as `box`."""
    _, _, w, h = (float(v) for v in box.split())
    width = width or w
    return (f'<svg xmlns="http://www.w3.org/2000/svg" width="{width:g}" height="{width * h / w:.0f}" '
            f'viewBox="{box}">{body}</svg>\n')


LOGO_BOX = "0 0 512 512"
# Every file in this folder: its name, its art, and its viewBox.
FILES = {
    # The app colours each banner layer from its theme: the wires as its accent, the letters as its ink.
    "banner-wires": (weave_rules() + WIRE_LAYER("#000"), BANNER_BOX),
    "banner-letters": (weave_rules() + LETTER_LAYER("#000"), BANNER_BOX),
    # Both at once in fixed colours, to look at.
    "banner-orange": (banner_art(ORANGE, INK), BANNER_BOX),
    # For the README: ink letters on GitHub's light theme, and on its dark theme the white of its own text.
    "banner-orange-themed": (banner_art(ORANGE, INK, dark_letters=GITHUB_WHITE), BANNER_BOX),
    "mark-wires": (MARK_RULES + MARK_WIRE_LAYER("#000"), MARK_BOX),
    "mark-letter": (MARK_RULES + MARK_LETTER_LAYER("#000"), MARK_BOX),
    "seal-orange": (seal(RUST), LOGO_BOX),
    "seal-org-dark": (seal(ORG_DARK), LOGO_BOX),
    "tile-orange": (tile(INK, ORANGE), LOGO_BOX),
    "tile-org-teal": (tile(INK, ORG_TEAL), LOGO_BOX),
    "tile-org-dark": (tile(ORG_DARK, ORG_TEAL), LOGO_BOX),
    "tile-org-mane": (tile(ORG_DARK, ORG_MANE), LOGO_BOX),
}


# What each command draws: the art, its viewBox, a summary, and its colours with their defaults. Art on nothing
# also takes each colour for a dark page.
COMMANDS = {
    "banner": (banner_art, BANNER_BOX, "the woven O and r beginning the name", {"wires": "orange", "letters": "ink"}),
    "mark": (mark_art, MARK_BOX, "the woven O and r at icon weight", {"wires": "orange", "letter": "ink"}),
    "seal": (seal, LOGO_BOX, "the round logo", {"disc": "rust", "ink": "cream"}),
    "tile": (tile, LOGO_BOX, "the app icon", {"ground": "ink", "wires": "orange", "letter": "cream"}),
}


def colour(value):
    """A colour named in `COLOURS`, or a hex colour."""
    if re.fullmatch(r"#(?:[0-9a-fA-F]{3}){1,2}", value):
        return value
    if value in COLOURS:
        return COLOURS[value]
    raise argparse.ArgumentTypeError(f"{value!r} is not a hex colour or one of: {', '.join(COLOURS)}")


def parse(argv):
    names = "colours are hex or one of:\n" + "\n".join(f"  {k:<14}{v}" for k, v in COLOURS.items())
    p = argparse.ArgumentParser(prog="draw.py", description="Draw every file here, or one piece in any colours.",
                                epilog=names, formatter_class=argparse.RawDescriptionHelpFormatter)
    sub = p.add_subparsers(dest="art")
    for name, (_, _, summary, colours) in COMMANDS.items():
        c = sub.add_parser(name, help=summary, epilog=names, formatter_class=p.formatter_class)
        c.add_argument("-o", "--out", metavar="FILE", help="standard output if left out")
        c.add_argument("--width", type=float, metavar="PX")
        for key, default in colours.items():
            c.add_argument(f"--{key}", type=colour, metavar="COLOUR", default=COLOURS[default],
                           help=f"default: {default}")
            if name in ("banner", "mark"):
                c.add_argument(f"--dark-{key}", type=colour, metavar="COLOUR", help="on a dark page")
    return p.parse_args(argv)


if __name__ == "__main__":
    args = parse(sys.argv[1:])
    if args.art is None:
        for name, (body, box) in FILES.items():
            with open(os.path.join(HERE, name + ".svg"), "w") as f:
                f.write(svg(body, box))
    else:
        draw, box, _, _ = COMMANDS[args.art]
        given = {k: v for k, v in vars(args).items() if k not in ("art", "out", "width")}
        out = svg(draw(**given), box, args.width)
        if args.out:
            with open(args.out, "w") as f:
                f.write(out)
        else:
            sys.stdout.write(out)
