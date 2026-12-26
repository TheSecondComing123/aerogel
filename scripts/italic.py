#!/usr/bin/env -S uv run --with fonttools
"""Makes crates/app/fonts/AerogelSansItalic.ttf: Mona Sans, slanted as a browser would.
Its license wants another name for a changed font."""
import math
from pathlib import Path
from fontTools.ttLib import TTFont
from fontTools.varLib.instancer import instantiateVariableFont

FONTS = Path(__file__).parents[1] / "crates/app/fonts"
ANGLE = 10
lean = math.tan(math.radians(ANGLE))

font = instantiateVariableFont(TTFont(FONTS / "MonaSans.ttf"), {"wdth": 100})
glyf = font["glyf"]
for name in font.getGlyphOrder():
    glyph = glyf[name]
    changes = font["gvar"].variations.get(name, [])
    # Points it leaves out follow their neighbors. Written out, or they would follow the leaning ones.
    points, control = glyf._getCoordinatesAndControls(name, font["hmtx"].metrics)
    for change in changes:
        change.calcInferredDeltas(points, control.endPts)
    if glyph.isComposite():
        for part in glyph.components:
            part.x += round(part.y * lean)
    elif glyph.numberOfContours > 0:
        glyph.coordinates.transform(((1, 0), (lean, 1)))
        glyph.coordinates.toInt()
    glyph.recalcBounds(glyf)
    # Or it is drawn that much to the side.
    font["hmtx"][name] = (font["hmtx"][name][0], getattr(glyph, "xMin", 0))
    for change in changes:
        # The last four are the metrics, which stay.
        points = change.coordinates[:-4]
        change.coordinates[:-4] = [(x + y * lean, y) for x, y in points]
        change.roundDeltas()

FAMILY = "Aerogel Sans Italic"
names = font["name"]
names.names = [n for n in names.names if n.nameID not in (3, 16, 17, 21, 22)]
for n in names.names:
    said = {1: FAMILY, 2: "Italic", 4: FAMILY, 6: "AerogelSans-Italic", 25: "AerogelSansItalic"}.get(n.nameID)
    if said:
        n.string = said
font["post"].italicAngle = -ANGLE
font["head"].macStyle |= 2
font["OS/2"].fsSelection = font["OS/2"].fsSelection & ~64 | 1
font.save(FONTS / "AerogelSansItalic.ttf")
