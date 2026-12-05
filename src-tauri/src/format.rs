//! Turns a passage into the text that gets pasted. Options are plain data so a
//! settings window can edit and save them later.

use serde::{Deserialize, Serialize};

use crate::bible::Translation;
use crate::reference::{display, verses_of, Passage};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum VerseNumbers {
    /// Only when more than one verse is inserted.
    Auto,
    On,
    Off,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum RefPlacement {
    Before,
    After,
    None,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct FormatOptions {
    pub verse_numbers: VerseNumbers,
    pub reference: RefPlacement,
    pub quotes: bool,
    pub one_verse_per_line: bool,
    pub translation_label: bool,
}

impl Default for FormatOptions {
    fn default() -> Self {
        Self {
            verse_numbers: VerseNumbers::Off,
            reference: RefPlacement::After,
            quotes: false,
            one_verse_per_line: false,
            translation_label: true,
        }
    }
}

pub fn format(p: &Passage, t: &dyn Translation, o: &FormatOptions) -> String {
    let verses = verses_of(p, t);
    let numbered = match o.verse_numbers {
        VerseNumbers::On => true,
        VerseNumbers::Off => false,
        VerseNumbers::Auto => verses.len() > 1,
    };

    let mut prev_chapter = None;
    let parts: Vec<String> = verses
        .iter()
        .map(|&(ch, v, text)| {
            let first_verse = prev_chapter.is_none();
            let label = if prev_chapter.is_some_and(|c| c != ch) || (first_verse && spans_chapters(p)) {
                format!("{ch}:{v}")
            } else {
                v.to_string()
            };
            prev_chapter = Some(ch);
            if numbered { format!("{label} {text}") } else { text.to_string() }
        })
        .collect();

    let mut body = parts.join(if o.one_verse_per_line { "\n" } else { " " });
    if o.quotes {
        body = format!("\u{201C}{body}\u{201D}");
    }

    let mut citation = display(p, t);
    if o.translation_label {
        citation = format!("{citation} {}", t.code());
    }

    match o.reference {
        RefPlacement::None => body,
        RefPlacement::Before => format!("{citation}\n{body}"),
        RefPlacement::After if o.one_verse_per_line => format!("{body}\n({citation})"),
        RefPlacement::After => format!("{body} ({citation})"),
    }
}

fn spans_chapters(p: &Passage) -> bool {
    let first = p.segments[0].start.0;
    p.segments.iter().any(|s| s.start.0 != first || s.end.0 != first)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bible::kjv;
    use crate::reference::parse;

    fn f(q: &str, o: &FormatOptions) -> String {
        let t = kjv();
        format(&parse(q, t).unwrap(), t, o)
    }

    #[test]
    fn single_verse_default() {
        assert_eq!(
            f("jn 11:35", &FormatOptions::default()),
            "Jesus wept. (John 11:35 KJV)"
        );
    }

    #[test]
    fn range_has_no_numbers_by_default() {
        let s = f("jn 11:35-36", &FormatOptions::default());
        assert!(s.starts_with("Jesus wept. Then said the Jews"), "{s}");
    }

    #[test]
    fn range_numbers_when_on() {
        let o = FormatOptions { verse_numbers: VerseNumbers::On, ..Default::default() };
        let s = f("jn 11:35-36", &o);
        assert!(s.starts_with("35 Jesus wept. 36 Then said the Jews"), "{s}");
    }

    #[test]
    fn cross_chapter_labels() {
        let o = FormatOptions { verse_numbers: VerseNumbers::Auto, ..Default::default() };
        let s = f("gen 1:31-2:1", &o);
        assert!(s.starts_with("1:31 And God saw"), "{s}");
        assert!(s.contains(" 2:1 Thus the heavens"), "{s}");
    }

    #[test]
    fn options() {
        let o = FormatOptions {
            verse_numbers: VerseNumbers::Off,
            reference: RefPlacement::Before,
            quotes: true,
            one_verse_per_line: true,
            translation_label: false,
        };
        assert_eq!(f("jn 11:35", &o), "John 11:35\n\u{201C}Jesus wept.\u{201D}");
    }
}
