"""Convert the public-domain BSB and WEB source texts into the app's bundled format.

The app stores each translation as JSON: [book][chapter][verse] -> text, with the
66 books in the same order as BOOKS in src-tauri/src/bible.rs. A verse a translation
leaves out (e.g. Matthew 17:21 in the BSB) is kept as "" so verse numbers still line up.

Psalm headings ("A Psalm of David.") are joined onto verse 1 in the plain-text files.
Printed Bibles show them as headings, and the bundled KJV leaves them out, so they are
removed, using the headings marked with \\d in each translation's USFM edition.

Sources (all public domain):
  BSB  https://bereanbible.com/bsb.txt                 tab-separated, "Genesis 1:1<TAB>text"
       https://ebible.org/Scriptures/engbsb_usfm.zip   only 20-PSAengbsb.usfm is used
  WEB  https://ebible.org/Scriptures/eng-web_vpl.zip   eng-web_vpl.txt, "GEN 1:1 text"
       https://ebible.org/Scriptures/eng-web_usfm.zip  only 20-PSAeng-web.usfm is used

Usage:
  python -I scripts/convert_bibles.py <bsb.txt> <20-PSAengbsb.usfm> <eng-web_vpl.txt> <20-PSAeng-web.usfm>

Writes src-tauri/data/bsb.json and src-tauri/data/web.json, then prints how each one's
chapter and verse counts differ from the KJV, so the differences can be checked by eye.
"""

import difflib
import json
import re
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
DATA = ROOT / "src-tauri" / "data"
PSALMS = 18

# Book names in app order, as the BSB file spells them.
BSB_NAMES = [
    "Genesis", "Exodus", "Leviticus", "Numbers", "Deuteronomy", "Joshua", "Judges", "Ruth",
    "1 Samuel", "2 Samuel", "1 Kings", "2 Kings", "1 Chronicles", "2 Chronicles", "Ezra",
    "Nehemiah", "Esther", "Job", "Psalm", "Proverbs", "Ecclesiastes", "Song of Solomon",
    "Isaiah", "Jeremiah", "Lamentations", "Ezekiel", "Daniel", "Hosea", "Joel", "Amos",
    "Obadiah", "Jonah", "Micah", "Nahum", "Habakkuk", "Zephaniah", "Haggai", "Zechariah",
    "Malachi", "Matthew", "Mark", "Luke", "John", "Acts", "Romans", "1 Corinthians",
    "2 Corinthians", "Galatians", "Ephesians", "Philippians", "Colossians", "1 Thessalonians",
    "2 Thessalonians", "1 Timothy", "2 Timothy", "Titus", "Philemon", "Hebrews", "James",
    "1 Peter", "2 Peter", "1 John", "2 John", "3 John", "Jude", "Revelation",
]

# The eBible VPL codes for the same 66 books. Its deuterocanonical books are skipped.
WEB_CODES = [
    "GEN", "EXO", "LEV", "NUM", "DEU", "JOS", "JDG", "RUT", "1SA", "2SA", "1KI", "2KI",
    "1CH", "2CH", "EZR", "NEH", "EST", "JOB", "PSA", "PRO", "ECC", "SOL", "ISA", "JER",
    "LAM", "EZE", "DAN", "HOS", "JOE", "AMO", "OBA", "JON", "MIC", "NAH", "HAB", "ZEP",
    "HAG", "ZEC", "MAL", "MAT", "MAR", "LUK", "JOH", "ACT", "ROM", "1CO", "2CO", "GAL",
    "EPH", "PHI", "COL", "1TH", "2TH", "1TI", "2TI", "TIT", "PHM", "HEB", "JAM", "1PE",
    "2PE", "1JO", "2JO", "3JO", "JUD", "REV",
]


def clean(text):
    text = text.replace(" ", " ").strip()
    return re.sub(r"\s+", " ", text)


def psalm_headings(usfm_path):
    r"""[(chapter, verse, heading text)] from the \d lines of a USFM Psalms file. A heading
    belongs to the verse after it: usually verse 1, but Psalm 119 has one every 8 verses."""
    headings = []
    chapter = 0
    pending = None
    for line in Path(usfm_path).read_text(encoding="utf-8-sig").splitlines():
        m = re.match(r"\\c (\d+)", line)
        if m:
            chapter = int(m.group(1))
        elif line.startswith("\\d "):
            text = line[3:]
            text = re.sub(r"\\(f|x) .*?\\\1\*", "", text)                      # footnotes, cross-refs
            text = re.sub(r"\\\+?w ([^|\\]*)(\|[^\\]*)?\\\+?w\*", r"\1", text)  # \w word|...\w*
            text = re.sub(r"\\\+?\w+\*?", "", text)                            # any other marker
            pending = clean(text)
        m = re.search(r"\\v (\d+)", line)
        if m and pending:
            headings.append((chapter, int(m.group(1)), pending))
            pending = None
    return headings


def heading_end(verse, heading):
    """Where `heading` ends at the start of `verse`, or None. Allows a small typo in the
    USFM copy (the BSB's has "A Psalms of David" for Psalm 3), but only if the cut
    lands where the heading's own punctuation does."""
    if verse.startswith(heading):
        return len(heading)
    n = len(heading)
    for k in range(max(1, n - 3), min(len(verse), n + 3) + 1):
        if verse[k - 1] == heading[-1] and difflib.SequenceMatcher(None, heading, verse[:k]).ratio() > 0.95:
            return k
    return None


def strip_headings(books, headings, code):
    """Remove each Psalm heading from the start of the verse it was joined to."""
    missed = []
    for ch, v, heading in headings:
        verses = books[PSALMS][ch - 1]
        end = heading_end(verses[v - 1], heading) if v <= len(verses) else None
        if end is None:
            # The plain text leaves out most of Psalm 119's letter headings already.
            if v == 1:
                missed.append((ch, v, heading))
        else:
            verses[v - 1] = verses[v - 1][end:].strip()
    print(f"{code}: removed Psalm headings, {len(missed)} not found")
    for ch, v, heading in missed:
        print(f"  heading not found at the start of Psalm {ch}:{v}: {heading!r}")


def build(rows, book_index):
    """rows: (book key, chapter, verse, text). Returns [book][chapter][verse]."""
    books = [[] for _ in range(66)]
    for key, ch, v, text in rows:
        b = book_index.get(key)
        if b is None:
            continue
        chapters = books[b]
        while len(chapters) < ch:
            chapters.append([])
        verses = chapters[ch - 1]
        while len(verses) < v:
            verses.append("")
        if verses[v - 1]:
            raise ValueError(f"duplicate verse {key} {ch}:{v}")
        verses[v - 1] = clean(text)
    for b, chapters in enumerate(books):
        # A blank slot at the end of a chapter is a verse this text doesn't have at all
        # (WEB moves Romans 16:25-27 to 14:24-26), so the chapter simply ends earlier.
        for verses in chapters:
            while verses and not verses[-1]:
                verses.pop()
        if not chapters or any(not c for c in chapters):
            raise ValueError(f"book {b} has a missing chapter")
    return books


def read_bsb(path):
    rows = []
    pattern = re.compile(r"^(.+) (\d+):(\d+)$")
    for line in Path(path).read_text(encoding="utf-8-sig").splitlines():
        ref, sep, text = line.partition("\t")
        m = pattern.match(ref)
        if not sep or not m:
            continue  # header lines
        rows.append((m.group(1), int(m.group(2)), int(m.group(3)), text))
    return build(rows, {name: i for i, name in enumerate(BSB_NAMES)})


def read_web(path):
    rows = []
    pattern = re.compile(r"^(\w+) (\d+):(\d+) ?(.*)$")
    for line in Path(path).read_text(encoding="utf-8-sig").splitlines():
        m = pattern.match(line)
        if m:
            rows.append((m.group(1), int(m.group(2)), int(m.group(3)), m.group(4)))
    return build(rows, {code: i for i, code in enumerate(WEB_CODES)})


def report(code, books, kjv):
    total = sum(len(c) for b in books for c in b)
    empty = [(b, ci + 1, vi + 1) for b, bk in enumerate(books) for ci, c in enumerate(bk)
             for vi, v in enumerate(c) if not v]
    print(f"{code}: {total} verse slots ({sum(len(c) for b in kjv for c in b)} in KJV), {len(empty)} empty")
    for b, ch, v in empty:
        print(f"  empty: {BSB_NAMES[b]} {ch}:{v}")
    for b, (mine, theirs) in enumerate(zip(books, kjv)):
        if len(mine) != len(theirs):
            print(f"  chapters differ: {BSB_NAMES[b]} {len(mine)} vs KJV {len(theirs)}")
        for ci, (c1, c2) in enumerate(zip(mine, theirs)):
            if len(c1) != len(c2):
                print(f"  verses differ: {BSB_NAMES[b]} {ci + 1}: {len(c1)} vs KJV {len(c2)}")
    odd = sorted({ch for bk in books for c in bk for v in c for ch in v
                  if not (ch.isalnum() or ch in " .,;:!?'\"()-‘’“”—–…")})
    print(f"  unusual characters: {''.join(odd) or 'none'}")


def main():
    if len(sys.argv) != 5:
        sys.exit(__doc__)
    bsb_txt, bsb_psalms, web_vpl, web_psalms = sys.argv[1:]
    kjv = json.loads((DATA / "kjv.json").read_text(encoding="utf-8"))
    for code, books, psalms in (("BSB", read_bsb(bsb_txt), bsb_psalms), ("WEB", read_web(web_vpl), web_psalms)):
        strip_headings(books, psalm_headings(psalms), code)
        out = DATA / f"{code.lower()}.json"
        out.write_text(json.dumps(books, ensure_ascii=False, separators=(",", ":")), encoding="utf-8")
        print(f"wrote {out.relative_to(ROOT)} ({out.stat().st_size // 1024} KB)")
        report(code, books, kjv)


if __name__ == "__main__":
    main()
