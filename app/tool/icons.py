"""Makes the font with the signs of the app from the drawings in assets/icons, and the list of their names for the code.

    python tool/icons.py        needs `pip install fonttools`

A drawing is called NAME-regular.svg, NAME-bold.svg or NAME-fill.svg. To add one, copy it from Phosphor Icons (see assets/icons/LICENSE.txt) and
run this again. Signs keep their numbers, which come from the alphabet of names, only as long as no name is added before them: font and list
always go together.
"""
import re
from pathlib import Path

from fontTools.fontBuilder import FontBuilder
from fontTools.misc.transform import Transform
from fontTools.pens.cu2quPen import Cu2QuPen
from fontTools.pens.transformPen import TransformPen
from fontTools.pens.ttGlyphPen import TTGlyphPen
from fontTools.svgLib.path import parse_path

APP = Path(__file__).resolve().parent.parent
FIELD, UNITS, FIRST = 256, 1024, 0xE000
WEIGHTS = ("regular", "bold", "fill")
# Signs that point along the direction of reading are turned round for Arabic.
TURNS = {"caret-left", "caret-right", "sign-out", "arrow-square-out", "list-checks"}


def outline(file):
    pen = TTGlyphPen(None)
    scale = UNITS / FIELD
    # A drawing counts from the top, a letter from the bottom.
    target = TransformPen(Cu2QuPen(pen, max_err=1.0, reverse_direction=False), Transform(scale, 0, 0, -scale, 0, UNITS))
    shapes = re.findall(r'<path[^>]*\sd="([^"]+)"', file.read_text(encoding="utf-8"))
    assert shapes, f"{file.name} has no path"
    for d in shapes:
        parse_path(d, target)
    return pen.glyph()


def dart_name(name, weight):
    first, *rest = name.split("-")
    return first + "".join(w.capitalize() for w in rest) + ("" if weight == "regular" else weight.capitalize())


def main():
    files = sorted((APP / "assets/icons").glob("*.svg"))
    glyphs, codes, lines = {".notdef": TTGlyphPen(None).glyph()}, {}, []
    for i, file in enumerate(files):
        name, _, weight = file.stem.rpartition("-")
        assert weight in WEIGHTS, file.name
        glyphs[file.stem] = outline(file)
        codes[FIRST + i] = file.stem
        turns = ", matchTextDirection: true" if name in TURNS else ""
        lines.append(f"  static const {dart_name(name, weight)} = IconData({FIRST + i:#x}, fontFamily: _font{turns});")
    font = FontBuilder(UNITS, isTTF=True)
    font.setupGlyphOrder(list(glyphs))
    font.setupCharacterMap(codes)
    font.setupGlyf(glyphs)
    font.setupHorizontalMetrics({n: (UNITS, getattr(g, "xMin", 0) or 0) for n, g in glyphs.items()})
    font.setupHorizontalHeader(ascent=UNITS, descent=0)
    font.setupNameTable({"familyName": "Orion Signs", "styleName": "Regular", "copyright": "Phosphor Icons, MIT License"})
    font.setupOS2(sTypoAscender=UNITS, sTypoDescender=0, sTypoLineGap=0, usWinAscent=UNITS, usWinDescent=0)
    font.setupPost()
    # The same drawings always give the same file.
    font.font["head"].created = font.font["head"].modified = 0
    font.font.recalcTimestamp = False
    font.save(APP / "assets/fonts/OrionSigns.ttf")
    lines.sort(key=lambda l: l.split()[2].lower())
    (APP / "lib/design/signs.dart").write_text(
        "// Made by tool/icons.py.\n\nimport 'package:flutter/widgets.dart';\n\n/// The signs of the app, from assets/icons.\nabstract final class Signs {\n"
        "  static const _font = 'Orion Signs';\n" + "\n".join(lines) + "\n}\n", encoding="utf-8", newline="\n")
    print(len(files), "signs,", (APP / "assets/fonts/OrionSigns.ttf").stat().st_size, "bytes")


if __name__ == "__main__":
    main()
