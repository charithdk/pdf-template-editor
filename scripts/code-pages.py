"""Writes which letters somebody can type into the fields of a PDF, besides those of Western Europe.

PDF programs need a font with at most 256 characters for that, and the names that Adobe has given to these. So the
language of a document decides which letters the font has, as on Windows. This script is only needed to change the list,
because the list is in the repository. It needs fontTools (pip install fonttools==4.69.1).
"""

from pathlib import Path

from fontTools import agl

OUT = Path(__file__).parent.parent / "engine/src/pdf/letters.txt"

# The languages of each code page. Those whose letters change next to others, such as Arabic, don't work this way.
PAGES = {
    1250: "bs cs hr hu pl ro sk sl sq",
    1251: "be bg mk mn ru sr uk",
    1253: "el",
    1254: "az tr",
    1255: "he iw yi",
    1257: "et lt lv",
}


def names():
    """The name of each letter. Many have several, and the older ones are known to more programs."""
    known = {}
    for name, letters in agl.LEGACY_AGL2UV.items():
        if len(letters) == 1:
            known.setdefault(letters[0], []).append(name)
    usual = {letter: name for letter, name in agl.UV2AGL.items() if name in known.get(letter, [])}
    return {letter: usual.get(letter) or min(all, key=lambda n: (not n.startswith("afii"), n)) for letter, all in known.items()}


def letter(code, page):
    try:
        return bytes([code]).decode(f"cp{page}")
    except UnicodeDecodeError:
        return None


def main():
    name = names()
    lines = []
    for page, languages in PAGES.items():
        entries = []
        for code in range(128, 256):
            own = letter(code, page)
            # Signs for the direction of text have no look.
            if own and own != letter(code, 1252) and ord(own) not in (0x200E, 0x200F):
                entries.append(f"{code}{own}{name[ord(own)]}")
        lines.append(f"{languages}|{' '.join(entries)}\n")
    OUT.write_text("".join(lines), encoding="utf-8")


main()
