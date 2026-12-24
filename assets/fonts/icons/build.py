"""Makes FlyleafIcons.ttf, the few icons flyleaf draws, from Microsoft's Fluent UI System Icons (MIT):

    pip install fonttools
    python assets/fonts/icons/build.py <folder with FluentSystemIcons-Regular.ttf and .json>

Both files are in the fonts folder of github.com/microsoft/fluentui-system-icons.

Each icon goes where Segoe Fluent Icons, the font that comes with Windows 11, has the same one. Plugins name
their icons by those characters, so a plugin.json means the same on every system. src/ui/icons.rs has the
names flyleaf uses.
"""
import json, pathlib, sys
from fontTools.pens.recordingPen import DecomposingRecordingPen
from fontTools.pens.transformPen import TransformPen
from fontTools.pens.ttGlyphPen import TTGlyphPen
from fontTools.fontBuilder import FontBuilder
from fontTools.ttLib import TTFont

ICONS = {
    0xE700: "navigation",
    0xE70B: "note",
    0xE70D: "chevron_down",
    0xE70E: "chevron_up",
    0xE710: "add",
    0xE711: "dismiss",
    0xE713: "settings",
    0xE71B: "link",
    0xE721: "search",
    0xE72C: "arrow_clockwise",
    0xE738: "subtract",
    0xE73E: "checkmark",
    0xE74D: "delete",
    0xE76C: "chevron_right",
    0xE76E: "emoji",
    0xE793: "dark_theme",
    0xE7BA: "warning",
    0xE7C3: "document",
    0xE89A: "book_open",
    0xE8E7: "font_decrease",
    0xE8E8: "font_increase",
    0xE8F2: "chat_multiple",
    0xEA86: "puzzle_piece",
}
SIZE, EM = 20, 2048

source = pathlib.Path(sys.argv[1])
theirs = TTFont(source / "FluentSystemIcons-Regular.ttf")
codes = json.loads((source / "FluentSystemIcons-Regular.json").read_text())
glyphs, cmap = theirs.getGlyphSet(), theirs.getBestCmap()
head, hhea = theirs["head"], theirs["hhea"]
# Theirs leave a margin around the drawing and Segoe's hardly do, so make them a little bigger.
scale = EM / head.unitsPerEm * 1.2
middle = (hhea.ascent + hhea.descent) / 2

# On a Mac, GPUI measures fonts by their `m` and won't load one without it. A blank does.
drawn = {".notdef": TTGlyphPen(None).glyph(), "m": TTGlyphPen(None).glyph()}
widths = {".notdef": (EM, 0), "m": (EM, 0)}
for code, name in ICONS.items():
    glyph = glyphs[cmap[codes[f"ic_fluent_{name}_{SIZE}_regular"]]]
    outline = DecomposingRecordingPen(glyphs)
    glyph.draw(outline)
    pen = TTGlyphPen(None)
    outline.replay(TransformPen(pen, (scale, 0, 0, scale, (EM - glyph.width * scale) / 2, EM / 2 - middle * scale)))
    drawn[name] = pen.glyph()
    drawn[name].recalcBounds(None)
    widths[name] = (EM, drawn[name].xMin)

font = FontBuilder(EM, isTTF=True)
font.setupGlyphOrder(list(drawn))
font.setupCharacterMap({ord("m"): "m", **ICONS})
font.setupGlyf(drawn)
font.setupHorizontalMetrics(widths)
font.setupHorizontalHeader(ascent=EM, descent=0)
font.setupNameTable({
    "familyName": "Flyleaf Icons",
    "styleName": "Regular",
    "uniqueFontIdentifier": "Flyleaf Icons",
    "fullName": "Flyleaf Icons",
    "psName": "FlyleafIcons-Regular",
    "version": "Version 1.0",
    "copyright": "Copyright (c) 2020 Microsoft Corporation. MIT licence.",
})
font.setupOS2(sTypoAscender=EM, sTypoDescender=0, usWinAscent=EM, usWinDescent=0)
font.setupPost()
font.font["head"].created = font.font["head"].modified = 0
font.font.recalcTimestamp = False
out = pathlib.Path(__file__).with_name("FlyleafIcons.ttf")
font.save(out)
print(out.name, len(ICONS), "icons,", out.stat().st_size, "bytes")
