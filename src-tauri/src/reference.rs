//! Turns forgiving input like "jn3 16", "1 cor 13", "rom 8:28-30" or "gen 1:1-2:3"
//! into a validated passage.

use crate::bible::{normalized_name, Translation, BOOKS};

/// An inclusive range of verses, as (chapter, verse) pairs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Segment {
    pub start: (usize, usize),
    pub end: (usize, usize),
    /// Typed as whole chapters ("ps 23"), so the reference is shown without verses.
    pub whole_chapters: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Passage {
    pub book: usize,
    pub segments: Vec<Segment>,
}

pub fn parse(query: &str, t: &dyn Translation) -> Result<Passage, String> {
    let query = query.trim().to_lowercase();
    if query.is_empty() {
        return Err(String::new());
    }
    let (book_part, rest) = split_book(&query);
    let book = resolve_book(book_part)?;
    let segments = parse_numbers(rest, book, t)?;
    Ok(Passage { book, segments })
}

/// Split at the first digit that follows a letter, so "1 cor 13:4" -> ("1 cor ", "13:4").
pub fn split_book(s: &str) -> (&str, &str) {
    let mut seen_letter = false;
    for (i, c) in s.char_indices() {
        if c.is_alphabetic() {
            seen_letter = true;
        } else if c.is_ascii_digit() && seen_letter {
            return (&s[..i], &s[i..]);
        }
    }
    (s, "")
}

pub fn normalize_book(s: &str) -> String {
    let cleaned = s.replace('.', " ");
    let mut words: Vec<&str> = cleaned.split_whitespace().collect();
    if words.len() > 1 {
        let n = match words[0] {
            "i" | "1st" | "first" => Some("1"),
            "ii" | "2nd" | "second" => Some("2"),
            "iii" | "3rd" | "third" => Some("3"),
            _ => None,
        };
        if let Some(n) = n {
            words[0] = n;
        }
    }
    words.concat()
}

pub fn resolve_book(raw: &str) -> Result<usize, String> {
    let key = normalize_book(raw);
    if !key.chars().any(char::is_alphabetic) {
        return Err("Type a book name".into());
    }
    let names: Vec<String> = (0..BOOKS.len()).map(normalized_name).collect();

    if let Some(i) = (0..BOOKS.len()).find(|&i| names[i] == key || BOOKS[i].aliases.contains(&key.as_str())) {
        return Ok(i);
    }
    let matches: Vec<usize> = (0..BOOKS.len())
        .filter(|&i| names[i].starts_with(&key) || BOOKS[i].aliases.iter().any(|a| a.starts_with(&key)))
        .collect();
    match matches.as_slice() {
        [i] => Ok(*i),
        [] => Err(format!("No book called \"{}\"", raw.trim())),
        many => {
            let list: Vec<&str> = many.iter().take(5).map(|&i| BOOKS[i].name).collect();
            let more = if many.len() > 5 { ", …" } else { "" };
            Err(format!("Which book? {}{more}", list.join(", ")))
        }
    }
}

/// Books most often looked up; used to pick which suggestion starts highlighted.
const POPULAR: &[&str] = &[
    "John", "Psalms", "Romans", "Matthew", "Genesis", "Isaiah", "Proverbs", "Luke", "Mark",
    "Acts", "Hebrews", "Ephesians", "Philippians", "1 Corinthians", "James", "Revelation",
];

/// Books matching a partial name, sorted alphabetically (numbered books after their base
/// name), plus the index to highlight first. "j" includes 1-3 John; "1j" only 1 John.
pub fn suggest(raw: &str) -> (Vec<usize>, usize) {
    let key = normalize_book(raw);
    if key.is_empty() {
        return (Vec::new(), 0);
    }
    let key_has_digit = key.starts_with(|c: char| c.is_ascii_digit());
    let mut found: Vec<usize> = (0..BOOKS.len())
        .filter(|&i| {
            let name = normalized_name(i);
            let base = name.trim_start_matches(|c: char| c.is_ascii_digit());
            name.starts_with(&key)
                || BOOKS[i].aliases.iter().any(|a| a.starts_with(&key))
                || (!key_has_digit && base.starts_with(&key))
        })
        .collect();
    let sort_key = |i: &usize| {
        let name = BOOKS[*i].name;
        let (num, base) = match name.split_once(' ') {
            Some((n, b)) if n.chars().all(|c| c.is_ascii_digit()) => (n, b),
            _ => ("", name),
        };
        (base.to_string(), num.to_string())
    };
    found.sort_by_key(sort_key);
    let active = POPULAR
        .iter()
        .find_map(|p| found.iter().position(|&i| BOOKS[i].name == *p))
        .unwrap_or(0);
    (found, active)
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Tok {
    Num(usize),
    Colon,
    Dash,
    Comma,
}

fn tokenize(s: &str) -> Result<Vec<Tok>, String> {
    let mut toks = Vec::new();
    let mut chars = s.chars().peekable();
    let mut gap = false;
    while let Some(c) = chars.next() {
        match c {
            '0'..='9' => {
                let mut n = c.to_digit(10).unwrap() as usize;
                while let Some(d) = chars.peek().and_then(|c| c.to_digit(10)) {
                    n = n.saturating_mul(10).saturating_add(d as usize);
                    chars.next();
                }
                // "jn 3 16" means 3:16.
                if gap && matches!(toks.last(), Some(Tok::Num(_))) {
                    toks.push(Tok::Colon);
                }
                toks.push(Tok::Num(n));
            }
            ':' | '.' => toks.push(Tok::Colon),
            '-' | '–' | '—' => toks.push(Tok::Dash),
            ',' | ';' => toks.push(Tok::Comma),
            c if c.is_whitespace() => {
                gap = true;
                continue;
            }
            _ => return Err("Can't read that reference".into()),
        }
        gap = false;
    }
    // Tolerate a half-typed ending like "jn 3:" or "rom 8:28-".
    while matches!(toks.last(), Some(Tok::Colon | Tok::Dash | Tok::Comma)) {
        toks.pop();
    }
    Ok(toks)
}

/// One comma-separated piece: `a[:b][-c[:d]]`.
struct Part {
    a: usize,
    b: Option<usize>,
    c: Option<usize>,
    d: Option<usize>,
}

fn parse_part(toks: &[Tok]) -> Result<Part, String> {
    use Tok::*;
    let bad = || Err("Can't read that reference".to_string());
    Ok(match *toks {
        [Num(a)] => Part { a, b: None, c: None, d: None },
        [Num(a), Colon, Num(b)] => Part { a, b: Some(b), c: None, d: None },
        [Num(a), Dash, Num(c)] => Part { a, b: None, c: Some(c), d: None },
        [Num(a), Colon, Num(b), Dash, Num(c)] => Part { a, b: Some(b), c: Some(c), d: None },
        [Num(a), Colon, Num(b), Dash, Num(c), Colon, Num(d)] => {
            Part { a, b: Some(b), c: Some(c), d: Some(d) }
        }
        _ => return bad(),
    })
}

fn parse_numbers(rest: &str, book: usize, t: &dyn Translation) -> Result<Vec<Segment>, String> {
    let name = BOOKS[book].name;
    let chapters = t.chapter_count(book);
    let single = chapters == 1;
    let toks = tokenize(rest)?;

    if toks.is_empty() {
        if single {
            return Ok(vec![whole(1, 1, book, t)]);
        }
        return Err(format!("{name}: add a chapter (1-{chapters})"));
    }

    // Chapter that bare verse numbers after a comma belong to ("jn 3:16,18").
    let mut verse_chapter: Option<usize> = None;
    let mut segments = Vec::new();
    for piece in toks.split(|t| *t == Tok::Comma).filter(|p| !p.is_empty()) {
        let p = parse_part(piece)?;
        let seg = match (p.b, p.c, p.d) {
            // Bare numbers: verses if we're in a chapter already (or the book has one chapter).
            (None, c, None) => {
                let ch = verse_chapter.or(single.then_some(1));
                match ch {
                    Some(ch) => verses((ch, p.a), (ch, c.unwrap_or(p.a))),
                    None => whole(p.a, c.unwrap_or(p.a), book, t),
                }
            }
            (Some(b), None, None) => verses((p.a, b), (p.a, b)),
            (Some(b), Some(c), None) => verses((p.a, b), (p.a, c)),
            (Some(b), Some(c), Some(d)) => verses((p.a, b), (c, d)),
            (_, _, Some(_)) => return Err("Can't read that reference".into()),
        };
        validate(&seg, book, t)?;
        if !seg.whole_chapters {
            verse_chapter = Some(seg.end.0);
        }
        segments.push(seg);
    }
    if segments.is_empty() {
        return Err("Can't read that reference".into());
    }
    Ok(segments)
}

fn verses(start: (usize, usize), end: (usize, usize)) -> Segment {
    Segment { start, end, whole_chapters: false }
}

fn whole(first: usize, last: usize, book: usize, t: &dyn Translation) -> Segment {
    Segment { start: (first, 1), end: (last, t.verse_count(book, last)), whole_chapters: true }
}

fn validate(seg: &Segment, book: usize, t: &dyn Translation) -> Result<(), String> {
    let name = BOOKS[book].name;
    let chapters = t.chapter_count(book);
    for &(ch, v) in [&seg.start, &seg.end] {
        if ch == 0 || ch > chapters {
            return Err(if chapters == 1 {
                format!("{name} has only one chapter")
            } else {
                format!("{name} has {chapters} chapters")
            });
        }
        let count = t.verse_count(book, ch);
        if v == 0 || v > count {
            let label = if chapters == 1 { name.to_string() } else { format!("{name} {ch}") };
            return Err(format!("{label} has {count} verses"));
        }
    }
    if seg.start > seg.end {
        return Err("That range runs backwards".into());
    }
    Ok(())
}

/// Every verse in the passage, in order, as (chapter, verse, text).
pub fn verses_of<'a>(p: &Passage, t: &'a dyn Translation) -> Vec<(usize, usize, &'a str)> {
    let mut out = Vec::new();
    for seg in &p.segments {
        for ch in seg.start.0..=seg.end.0 {
            let first = if ch == seg.start.0 { seg.start.1 } else { 1 };
            let last = if ch == seg.end.0 { seg.end.1 } else { t.verse_count(p.book, ch) };
            for v in first..=last {
                if let Some(text) = t.verse(p.book, ch, v) {
                    out.push((ch, v, text));
                }
            }
        }
    }
    out
}

/// Human-readable reference, e.g. "John 3:16, 18", "Psalm 23", "Genesis 1:1-2:3", "Jude 3".
pub fn display(p: &Passage, t: &dyn Translation) -> String {
    let single = t.chapter_count(p.book) == 1;
    let one_chapter = p.segments.iter().all(|s| s.start.0 == s.end.0 && s.start.0 == p.segments[0].start.0);
    let name = match BOOKS[p.book].name {
        "Psalms" if one_chapter => "Psalm",
        n => n,
    };

    let mut out = String::new();
    let mut last_verse_chapter: Option<usize> = None;
    for (i, s) in p.segments.iter().enumerate() {
        let ((c1, v1), (c2, v2)) = (s.start, s.end);
        let (sep, text) = if s.whole_chapters {
            last_verse_chapter = None;
            if single {
                ("", String::new())
            } else if c1 == c2 {
                (", ", c1.to_string())
            } else {
                (", ", format!("{c1}-{c2}"))
            }
        } else {
            let verse_part = if v1 == v2 && c1 == c2 { v1.to_string() } else { format!("{v1}-{v2}") };
            let text = if c1 != c2 {
                format!("{c1}:{v1}-{c2}:{v2}")
            } else if single || last_verse_chapter == Some(c1) {
                verse_part
            } else {
                format!("{c1}:{verse_part}")
            };
            let sep = if last_verse_chapter == Some(c1) || single { ", " } else { "; " };
            last_verse_chapter = Some(c2);
            (sep, text)
        };
        if i > 0 && !text.is_empty() {
            out.push_str(sep);
        }
        out.push_str(&text);
    }
    if out.is_empty() {
        name.to_string()
    } else {
        format!("{name} {out}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bible::kjv;

    fn r(q: &str) -> String {
        let t = kjv();
        match parse(q, t) {
            Ok(p) => display(&p, t),
            Err(e) => format!("ERR {e}"),
        }
    }

    #[test]
    fn aliases_are_unique() {
        let mut seen = std::collections::HashMap::new();
        for (i, b) in BOOKS.iter().enumerate() {
            for key in b.aliases.iter().map(|a| a.to_string()).chain([normalized_name(i)]) {
                if let Some(prev) = seen.insert(key.clone(), i) {
                    assert_eq!(prev, i, "alias {key} used twice");
                }
            }
        }
    }

    #[test]
    fn books() {
        assert_eq!(r("jn 3:16"), "John 3:16");
        assert_eq!(r("jhn 3:16"), "John 3:16");
        assert_eq!(r("john 3:16"), "John 3:16");
        assert_eq!(r("1 cor 13:4"), "1 Corinthians 13:4");
        assert_eq!(r("1co 13:4"), "1 Corinthians 13:4");
        assert_eq!(r("i cor 13:4"), "1 Corinthians 13:4");
        assert_eq!(r("1j 1:9"), "1 John 1:9");
        assert_eq!(r("1 j 1:9"), "1 John 1:9");
        assert_eq!(r("rom 8:28"), "Romans 8:28");
        assert_eq!(r("song 2:4"), "Song of Solomon 2:4");
        assert_eq!(r("song of solomon 2:4"), "Song of Solomon 2:4");
        assert_eq!(r("Phil. 4:13"), "Philippians 4:13");
        assert_eq!(r("rev 22:21"), "Revelation 22:21");
        assert!(r("jo 1:1").starts_with("ERR Which book?"));
        assert!(r("xyz 1:1").starts_with("ERR No book"));
    }

    #[test]
    fn spacing_and_punctuation() {
        assert_eq!(r("jn3:16"), "John 3:16");
        assert_eq!(r("jn 3 16"), "John 3:16");
        assert_eq!(r("john 3.16"), "John 3:16");
        assert_eq!(r("  JN  3 : 16 "), "John 3:16");
        assert_eq!(r("rom 8:28 - 30"), "Romans 8:28-30");
        assert_eq!(r("jn 3:"), "John 3");
        assert_eq!(r("rom 8:28-"), "Romans 8:28");
    }

    #[test]
    fn shapes() {
        assert_eq!(r("ps 23"), "Psalm 23");
        assert_eq!(r("ps 1-2"), "Psalms 1-2");
        assert_eq!(r("rom 8:28-30"), "Romans 8:28-30");
        assert_eq!(r("jn 3:16,18"), "John 3:16, 18");
        assert_eq!(r("jn 3:16-17, 19"), "John 3:16-17, 19");
        assert_eq!(r("jn 3:16; 4:1"), "John 3:16; 4:1");
        assert_eq!(r("gen 1:1-2:3"), "Genesis 1:1-2:3");
    }

    #[test]
    fn one_chapter_books() {
        assert_eq!(r("jude 3"), "Jude 3");
        assert_eq!(r("jude 3-5"), "Jude 3-5");
        assert_eq!(r("jude"), "Jude");
        assert_eq!(r("jude 1:3"), "Jude 3");
        assert_eq!(r("obad 1"), "Obadiah 1");
        assert_eq!(r("3 jn 4"), "3 John 4");
    }

    #[test]
    fn errors() {
        assert_eq!(r("jn 22"), "ERR John has 21 chapters");
        assert_eq!(r("jn 3:37"), "ERR John 3 has 36 verses");
        assert_eq!(r("jude 26"), "ERR Jude has 25 verses");
        assert_eq!(r("rom 8:30-28"), "ERR That range runs backwards");
        assert_eq!(r("john"), "ERR John: add a chapter (1-21)");
        assert_eq!(r("3:16"), "ERR Type a book name");
    }

    #[test]
    fn suggestions() {
        let names = |q: &str| {
            let (b, a) = suggest(q);
            let v: Vec<&str> = b.iter().map(|&i| BOOKS[i].name).collect();
            (v.join(","), a)
        };
        let (j, active) = names("j");
        assert!(j.starts_with("James,Jeremiah,Job,Joel,John,1 John,2 John,3 John,Jonah,Joshua,Jude,Judges"), "{j}");
        assert_eq!(j.split(',').nth(active), Some("John"));
        assert_eq!(names("jo").0, "Job,Joel,John,1 John,2 John,3 John,Jonah,Joshua");
        assert_eq!(names("1j").0, "1 John");
        assert_eq!(names("xyz").0, "");
    }

    #[test]
    fn verse_text() {
        let t = kjv();
        let p = parse("gen 1:31-2:1", t).unwrap();
        let v = verses_of(&p, t);
        assert_eq!(v.len(), 2);
        assert_eq!((v[1].0, v[1].1), (2, 1));
        assert_eq!(verses_of(&parse("ps 119", t).unwrap(), t).len(), 176);
    }
}
