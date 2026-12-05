//! Book table and translation data. Everything reads verses through `Translation`,
//! so another source (a licensed API, a different bundled text) can be swapped in later.

use std::sync::OnceLock;

pub struct Book {
    pub name: &'static str,
    /// Lowercase, no spaces or dots. Numbered books start with their digit ("1cor").
    pub aliases: &'static [&'static str],
}

macro_rules! books {
    ($($name:literal => [$($alias:literal),*]),* $(,)?) => {
        pub static BOOKS: &[Book] = &[$(Book { name: $name, aliases: &[$($alias),*] }),*];
    };
}

books! {
    "Genesis" => ["gen", "ge", "gn"],
    "Exodus" => ["exo", "ex", "exod"],
    "Leviticus" => ["lev", "le", "lv"],
    "Numbers" => ["num", "nu", "nm", "nb"],
    "Deuteronomy" => ["deut", "de", "dt"],
    "Joshua" => ["josh", "jos", "jsh"],
    "Judges" => ["judg", "jdg", "jg", "jdgs"],
    "Ruth" => ["rth", "ru"],
    "1 Samuel" => ["1sam", "1sa", "1sm", "1s"],
    "2 Samuel" => ["2sam", "2sa", "2sm", "2s"],
    "1 Kings" => ["1kgs", "1ki", "1kg", "1k"],
    "2 Kings" => ["2kgs", "2ki", "2kg", "2k"],
    "1 Chronicles" => ["1chr", "1ch", "1chron"],
    "2 Chronicles" => ["2chr", "2ch", "2chron"],
    "Ezra" => ["ezr"],
    "Nehemiah" => ["neh", "ne"],
    "Esther" => ["est", "esth", "es"],
    "Job" => ["jb"],
    "Psalms" => ["ps", "psa", "psalm", "pss", "psm", "pslm"],
    "Proverbs" => ["prov", "pro", "prv", "pr"],
    "Ecclesiastes" => ["eccl", "ecc", "ec", "eccles", "qoh"],
    "Song of Solomon" => ["song", "sos", "ss", "sng", "songofsongs", "canticles", "cant"],
    "Isaiah" => ["isa", "is"],
    "Jeremiah" => ["jer", "je", "jr"],
    "Lamentations" => ["lam", "la"],
    "Ezekiel" => ["ezek", "eze", "ezk"],
    "Daniel" => ["dan", "da", "dn"],
    "Hosea" => ["hos", "ho"],
    "Joel" => ["jl"],
    "Amos" => ["am"],
    "Obadiah" => ["obad", "ob"],
    "Jonah" => ["jon", "jnh"],
    "Micah" => ["mic", "mc"],
    "Nahum" => ["nah", "na"],
    "Habakkuk" => ["hab", "hb"],
    "Zephaniah" => ["zeph", "zep", "zp"],
    "Haggai" => ["hag", "hg"],
    "Zechariah" => ["zech", "zec", "zc"],
    "Malachi" => ["mal", "ml"],
    "Matthew" => ["matt", "mat", "mt"],
    "Mark" => ["mrk", "mk", "mr"],
    "Luke" => ["luk", "lk"],
    "John" => ["jn", "jhn", "joh"],
    "Acts" => ["act", "ac"],
    "Romans" => ["rom", "ro", "rm"],
    "1 Corinthians" => ["1cor", "1co"],
    "2 Corinthians" => ["2cor", "2co"],
    "Galatians" => ["gal", "ga"],
    "Ephesians" => ["eph", "ephes"],
    "Philippians" => ["phil", "php", "pp"],
    "Colossians" => ["col"],
    "1 Thessalonians" => ["1thess", "1thes", "1th"],
    "2 Thessalonians" => ["2thess", "2thes", "2th"],
    "1 Timothy" => ["1tim", "1ti", "1tm"],
    "2 Timothy" => ["2tim", "2ti", "2tm"],
    "Titus" => ["tit", "ti"],
    "Philemon" => ["philem", "phm", "phlm"],
    "Hebrews" => ["heb"],
    "James" => ["jas", "jm", "jam"],
    "1 Peter" => ["1pet", "1pe", "1pt", "1p"],
    "2 Peter" => ["2pet", "2pe", "2pt", "2p"],
    "1 John" => ["1jn", "1jhn", "1jo", "1joh", "1j"],
    "2 John" => ["2jn", "2jhn", "2jo", "2joh", "2j"],
    "3 John" => ["3jn", "3jhn", "3jo", "3joh", "3j"],
    "Jude" => ["jud", "jde"],
    "Revelation" => ["rev", "re", "rv", "revelations"],
}

/// Book name with spaces removed and lowercased: "1 John" -> "1john".
pub fn normalized_name(book: usize) -> String {
    BOOKS[book].name.replace(' ', "").to_lowercase()
}

/// A source of verse text. Books are 0-based indexes into `BOOKS`; chapters and verses are 1-based.
pub trait Translation: Send + Sync {
    fn code(&self) -> &str;
    fn chapter_count(&self, book: usize) -> usize;
    fn verse_count(&self, book: usize, chapter: usize) -> usize;
    fn verse(&self, book: usize, chapter: usize, verse: usize) -> Option<&str>;
}

/// A translation bundled with the app as `[book][chapter][verse]` JSON.
pub struct Bundled {
    code: &'static str,
    books: Vec<Vec<Vec<String>>>,
}

impl Bundled {
    fn from_json(code: &'static str, json: &str) -> Self {
        let books: Vec<Vec<Vec<String>>> =
            serde_json::from_str(json).expect("bundled translation data is invalid");
        assert_eq!(books.len(), BOOKS.len(), "bundled translation must have 66 books");
        Self { code, books }
    }
}

impl Translation for Bundled {
    fn code(&self) -> &str {
        self.code
    }
    fn chapter_count(&self, book: usize) -> usize {
        self.books.get(book).map_or(0, |b| b.len())
    }
    fn verse_count(&self, book: usize, chapter: usize) -> usize {
        self.books
            .get(book)
            .and_then(|b| b.get(chapter.wrapping_sub(1)))
            .map_or(0, |c| c.len())
    }
    fn verse(&self, book: usize, chapter: usize, verse: usize) -> Option<&str> {
        self.books
            .get(book)?
            .get(chapter.checked_sub(1)?)?
            .get(verse.checked_sub(1)?)
            .map(String::as_str)
    }
}

pub fn kjv() -> &'static Bundled {
    static KJV: OnceLock<Bundled> = OnceLock::new();
    KJV.get_or_init(|| Bundled::from_json("KJV", include_str!("../data/kjv.json")))
}

/// Look up a translation by code. The single entry point for adding more later.
pub fn translation(code: &str) -> Option<&'static dyn Translation> {
    match code.to_ascii_uppercase().as_str() {
        "KJV" => Some(kjv()),
        _ => None,
    }
}
