"""Cuts the fallback fonts in this folder from their upstream files (Google Fonts, OFL).

    python3 assets/fonts/subset_fonts.py <folder with the upstream .ttf files>

The folder needs Barlow-Regular.ttf, Barlow-SemiBold.ttf, Rajdhani-Regular.ttf,
Rajdhani-Medium.ttf, Rajdhani-SemiBold.ttf and NotoSans{JP,KR,SC,TC}[wght].ttf, from
https://github.com/google/fonts/tree/main/ofl. Needs fontTools (`pip install fonttools`).

- Latin Extended-A/B (Polish, Turkish…) behind Barlow and Rajdhani, which the bundled
  `*-latin-*` files lack. The Rajdhani cut gets the same +0.03em advance as the bundled
  Rajdhani, which carries the original's letter spacing.
- One CJK font per CJK locale, cut down to the characters its locale file uses: the
  whole fonts are 9–17 MB each. Rerun this after changing a CJK locale file; the
  `locale_text_has_glyphs` test in src/theme.rs fails until then.
- CJK locales also show game text downloaded at run time (item names from DE's export
  in that language, WFCD's world state data: see src/ipc/data_worker.rs), so their fonts
  also carry the script's common set: JIS X 0208's kana and level-1 Kanji, KS X 1001's
  Hangul syllables, GB2312's level-1 Hanzi and Big5's frequent Hanzi. The app shows
  any text these still miss in English.
"""

import json
import sys
from pathlib import Path

from fontTools import subset
from fontTools.ttLib import TTFont
from fontTools.varLib import instancer

HERE = Path(__file__).resolve().parent
LOCALES = HERE.parent / "locales"
LATIN_EXT = set(range(0x0100, 0x0250))
# CJK punctuation and full-width forms, used around any translated text.
CJK_PUNCT = set(range(0x3000, 0x3040)) | set(range(0xFF00, 0xFFF0)) | {0x30FB, 0x2026}
CJK = {"ja": "NotoSansJP", "ko": "NotoSansKR", "zh-Hans": "NotoSansSC", "zh-Hant": "NotoSansTC"}


def common(codec: str, first_lead: int, last_lead: int, first_trail: int = 0xA1) -> set[int]:
    """The characters of a two-byte national standard's rows `first_lead`..`last_lead`."""
    out = set()
    for lead in range(first_lead, last_lead + 1):
        for trail in range(first_trail, 0xFF):
            try:
                out.add(ord(bytes([lead, trail]).decode(codec)))
            except UnicodeDecodeError:
                pass
    return out


# Common sets for run-time game text: EUC-JP rows A4–A5 are the kana and B0–CF the
# 2,965 level-1 Kanji, KS X 1001 rows B0–C8 the 2,350 Hangul syllables, GB2312 rows
# B0–D7 the 3,755 level-1 Hanzi, Big5 leads A4–C6 the 5,401 frequent Hanzi.
GAME_TEXT = {
    "ja": lambda: common("euc-jp", 0xA4, 0xA5) | common("euc-jp", 0xB0, 0xCF),
    "ko": lambda: common("euc-kr", 0xB0, 0xC8),
    "zh-Hans": lambda: common("gb2312", 0xB0, 0xD7),
    "zh-Hant": lambda: common("big5", 0xA4, 0xC6, first_trail=0x40),
}


def strings(value):
    if isinstance(value, dict):
        for v in value.values():
            yield from strings(v)
    elif isinstance(value, list):
        for v in value:
            yield from strings(v)
    elif isinstance(value, str):
        yield value


def cut(font: TTFont, codepoints: set[int], out: Path, letter_spacing: int = 0):
    options = subset.Options()
    options.layout_features = ["*"]
    options.name_IDs = ["*"]
    options.notdef_outline = True
    sub = subset.Subsetter(options)
    sub.populate(unicodes=codepoints)
    sub.subset(font)
    if letter_spacing:
        hmtx = font["hmtx"]
        for glyph, (advance, lsb) in hmtx.metrics.items():
            if advance:
                hmtx.metrics[glyph] = (advance + letter_spacing, lsb)
    font.save(out)
    print(f"{out.name}: {len(font.getGlyphOrder())} glyphs, {out.stat().st_size // 1024} KB")


def main(src: Path):
    for weight, name in [(400, "Regular"), (600, "SemiBold")]:
        cut(TTFont(src / f"Barlow-{name}.ttf"), LATIN_EXT, HERE / f"barlow-latin-ext-{weight}.ttf")
    for weight, name in [(400, "Regular"), (500, "Medium"), (600, "SemiBold")]:
        cut(TTFont(src / f"Rajdhani-{name}.ttf"), LATIN_EXT, HERE / f"rajdhani-latin-ext-{weight}.ttf", letter_spacing=30)
    for code, family in CJK.items():
        text = json.loads((LOCALES / f"{code}.json").read_text(encoding="utf-8"))
        chars = {ord(c) for s in strings(text) for c in s if ord(c) >= 0x2E80}
        if code in GAME_TEXT:
            chars |= GAME_TEXT[code]()
        font = instancer.instantiateVariableFont(TTFont(src / f"{family}[wght].ttf"), {"wght": 400})
        cut(font, chars | CJK_PUNCT, HERE / f"noto-sans-{code.lower()}-400.ttf")


if __name__ == "__main__":
    if len(sys.argv) != 2:
        sys.exit(__doc__)
    main(Path(sys.argv[1]))
