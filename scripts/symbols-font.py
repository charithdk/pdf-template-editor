"""Makes the font Template Symbols out of Google's Noto fonts.

It has the signs that the other fonts lack, such as ₺, ✓ and ☐, and nothing else. Templates have it as a fallback font.
This script is only needed to change which signs there are, because the font is in the repository. It needs npm, and
fontTools (pip install fonttools==4.69.1).
"""

import subprocess
import tarfile
import tempfile
from pathlib import Path

from fontTools.fontBuilder import FontBuilder
from fontTools.pens.recordingPen import DecomposingRecordingPen
from fontTools.pens.ttGlyphPen import TTGlyphPen
from fontTools.ttLib import TTFont

FAMILY = "Template Symbols"
VERSION = "1.000"
OUT = Path(__file__).parent.parent / "packages/pdf-template-editor/fonts"
COPYRIGHT = "Copyright 2022 The Noto Project Authors (https://github.com/notofonts). Signs from several Noto fonts."
LICENCE = "This Font Software is licensed under the SIL Open Font License, Version 1.1."


def span(first, last):
    return range(first, last + 1)


# The versions of the packages, the fonts in them, and which signs are taken from each one.
SOURCES = [
    # Currencies, small numbers, marks such as ℃ and №, fractions, dashes, quotation marks and bullets.
    ("noto-sans", "0.4.2", "NotoSans", [
        *span(0x20A0, 0x20C0), *span(0x2070, 0x209C), *span(0x2100, 0x214F), *span(0x2150, 0x215E), 0x2189,
        *span(0x2010, 0x2027), *span(0x2030, 0x205E),
    ]),
    # ৳ and ฿
    ("noto-sans-bengali", "0.4.4", "NotoSansBengali", [0x09F3]),
    ("noto-sans-thai", "0.4.2", "NotoSansThai", [0x0E3F]),
    # The marks in numbers with Arabic digits. Many Arabic fonts have only the digits.
    ("noto-sans-arabic", "0.4.3", "NotoSansArabic", [*span(0x066A, 0x066C)]),
    # Shapes, check marks and boxes, stars, and what else is among the symbols.
    ("noto-sans-symbols-2", "0.4.1", "NotoSansSymbols2", [
        *span(0x25A0, 0x25FF), *span(0x2600, 0x26FF), *span(0x2700, 0x27BF), *span(0x2B05, 0x2B07), 0x2B1B, 0x2B1C,
        0x2B50, 0x2B55, 0x231A, 0x231B, 0x23F0, 0x23F1, 0x23F3, 0x23CE,
    ]),
    # ① to ⑳, and ✂, ✉ and others.
    ("noto-sans-symbols", "0.4.1", "NotoSansSymbols", [*span(0x2460, 0x2473), *span(0x2700, 0x27BF)]),
    # Arrows and mathematical signs.
    ("noto-sans-math", "0.4.2", "NotoSansMath", [
        *span(0x2190, 0x21FF), *span(0x2200, 0x22FF), 0x2300, 0x2302, *span(0x2308, 0x230B), 0x2318, 0x2325, 0x232B,
    ]),
]


def load(folder, package, version, name, style):
    """One font of a package, or nothing if there's none in this style."""
    subprocess.run(["npm", "pack", "--silent", f"@expo-google-fonts/{package}@{version}"], cwd=folder, check=True, stdout=subprocess.DEVNULL)
    with tarfile.open(folder / f"expo-google-fonts-{package}-{version}.tgz") as archive:
        wanted = f"package/{style}/{name}_{style}.ttf"
        if wanted not in archive.getnames():
            return None
        archive.extract(wanted, folder / package, filter="data")
    return TTFont(folder / package / wanted)


def outline(font, name):
    """A glyph on its own, without other glyphs that it's made of."""
    record = DecomposingRecordingPen(font.getGlyphSet())
    font.getGlyphSet()[name].draw(record)
    pen = TTGlyphPen(None)
    record.replay(pen)
    return pen.glyph()


def make(folder, style, source_style):
    glyphs = {".notdef": TTGlyphPen(None).glyph()}
    widths = {".notdef": 500}
    signs = {}
    for package, version, name, codes in SOURCES:
        font = load(folder, package, version, name, source_style)
        if font is None:
            continue
        assert font["head"].unitsPerEm == 1000
        known = font.getBestCmap()
        for code in codes:
            if code in signs or code not in known:
                continue
            signs[code] = glyph = f"uni{code:04X}"
            glyphs[glyph] = outline(font, known[code])
            widths[glyph] = font["hmtx"][known[code]][0]

    builder = FontBuilder(1000, isTTF=True)
    builder.setupGlyphOrder([".notdef", *(signs[code] for code in sorted(signs))])
    builder.setupCharacterMap(signs)
    builder.setupGlyf(glyphs)
    table = builder.font["glyf"]
    builder.setupHorizontalMetrics({name: (width, getattr(table[name], "xMin", 0)) for name, width in widths.items()})
    # A little less than the other fonts have, so that a sign never makes a line higher.
    ascent, descent = 890, -215
    builder.setupHorizontalHeader(ascent=ascent, descent=descent)
    head = builder.font["head"]
    builder.setupOS2(
        sTypoAscender=ascent, sTypoDescender=descent, sTypoLineGap=0, usWinAscent=head.yMax, usWinDescent=-head.yMin,
        usWeightClass=700 if style == "Bold" else 400, fsSelection=0x20 if style == "Bold" else 0x40, fsType=0,
        sxHeight=536, sCapHeight=714, yStrikeoutPosition=259, yStrikeoutSize=50,
    )
    builder.setupPost(keepGlyphNames=False, underlinePosition=-60, underlineThickness=60)
    builder.setupNameTable({
        "copyright": COPYRIGHT, "familyName": FAMILY, "styleName": style, "uniqueFontIdentifier": f"{VERSION};{FAMILY} {style}",
        "fullName": f"{FAMILY} {style}".removesuffix(" Regular"), "version": f"Version {VERSION}",
        "psName": f"{FAMILY.replace(' ', '')}-{style}", "licenseDescription": LICENCE, "licenseInfoURL": "https://openfontlicense.org",
    }, mac=False)
    head.macStyle = 1 if style == "Bold" else 0
    # The same signs always give the same file.
    head.created = head.modified = 3_850_070_400
    builder.font.recalcTimestamp = False
    path = OUT / f"{FAMILY.replace(' ', '')}-{style}.ttf"
    builder.save(path)
    print(f"{path.name}: {len(signs)} signs, {path.stat().st_size} bytes")


with tempfile.TemporaryDirectory() as temporary:
    make(Path(temporary), "Regular", "400Regular")
    make(Path(temporary), "Bold", "700Bold")
