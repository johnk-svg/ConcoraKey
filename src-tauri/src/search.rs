//! Finds verses from remembered wording, e.g. "god so loved the world he gave his son".
//!
//! Matching is forgiving:
//! - old and modern word forms count as the same word (thee/you, loveth/loves, spake/spoke),
//! - small typos are tolerated ("shepard" finds "shepherd"),
//! - the last word can be half-typed while the user is still typing,
//! - rare words count for more than common ones, and words in the right order score higher.

use crate::bible::{Translation, BOOKS};
use crate::reference::{display, Passage, Segment};
use std::collections::{HashMap, HashSet};
use std::sync::{Mutex, OnceLock};

/// Search data for one translation, built once on first use.
pub struct Index {
    /// (book, chapter, verse) of every verse, in Bible order.
    verses: Vec<(usize, usize, usize)>,
    /// Each verse's words as term ids, in order.
    words: Vec<Vec<u32>>,
    terms: HashMap<String, u32>,
    term_names: Vec<String>,
    /// Verses containing each term.
    postings: Vec<Vec<u32>>,
}

impl Index {
    fn build(t: &dyn Translation) -> Self {
        let mut idx = Index {
            verses: Vec::new(),
            words: Vec::new(),
            terms: HashMap::new(),
            term_names: Vec::new(),
            postings: Vec::new(),
        };
        for book in 0..BOOKS.len() {
            for ch in 1..=t.chapter_count(book) {
                for v in 1..=t.verse_count(book, ch) {
                    let Some(text) = t.verse(book, ch, v) else { continue };
                    let id = idx.verses.len() as u32;
                    let mut ids = Vec::new();
                    for (_, _, word) in tokens(text) {
                        let term = idx.term_id(stem(&word));
                        ids.push(term);
                        let list = &mut idx.postings[term as usize];
                        if list.last() != Some(&id) {
                            list.push(id);
                        }
                    }
                    idx.verses.push((book, ch, v));
                    idx.words.push(ids);
                }
            }
        }
        idx
    }

    fn term_id(&mut self, term: String) -> u32 {
        if let Some(&id) = self.terms.get(&term) {
            return id;
        }
        let id = self.term_names.len() as u32;
        self.terms.insert(term.clone(), id);
        self.term_names.push(term);
        self.postings.push(Vec::new());
        id
    }

    /// How much a match on this term is worth: rare words count for more.
    fn idf(&self, term: u32) -> f32 {
        let n = self.verses.len() as f32;
        let df = self.postings[term as usize].len() as f32;
        ((n + 1.0) / (df + 0.5)).ln().max(0.05)
    }
}

/// The search index for a translation, built the first time it is needed.
pub fn index(t: &'static dyn Translation) -> &'static Index {
    static CACHE: OnceLock<Mutex<HashMap<String, &'static Index>>> = OnceLock::new();
    let mut cache = CACHE.get_or_init(Default::default).lock().unwrap_or_else(|e| e.into_inner());
    cache
        .entry(t.code().to_string())
        .or_insert_with(|| Box::leak(Box::new(Index::build(t))))
}

// ---------------------------------------------------------------------------
// Words
// ---------------------------------------------------------------------------

fn is_word_char(c: char) -> bool {
    c.is_alphanumeric() || c == '\'' || c == '\u{2019}'
}

/// Words in `text` as (start byte, end byte, cleaned word).
fn tokens(text: &str) -> Vec<(usize, usize, String)> {
    let mut out = Vec::new();
    let mut start = None;
    for (i, c) in text.char_indices().chain(std::iter::once((text.len(), ' '))) {
        match (is_word_char(c), start) {
            (true, None) => start = Some(i),
            (false, Some(s)) => {
                if let Some(w) = clean(&text[s..i]) {
                    out.push((s, i, w));
                }
                start = None;
            }
            _ => {}
        }
    }
    out
}

/// Lowercase, drop a possessive "'s" and any other apostrophes.
fn clean(raw: &str) -> Option<String> {
    let lower = raw.to_lowercase().replace('\u{2019}', "'");
    let lower = lower.trim_matches('\'');
    let base = lower.strip_suffix("'s").unwrap_or(lower);
    let w: String = base.chars().filter(|c| c.is_alphanumeric()).collect();
    (!w.is_empty()).then_some(w)
}

/// Old and modern forms that should match each other, mapped to one shared form.
/// Irregular verbs live here too, since suffix stripping can't connect "gave" and "give".
fn modernize(w: &str) -> &str {
    match w {
        "thee" | "thou" | "ye" | "you" | "thy" | "thine" | "your" | "yours" | "thyself"
        | "yourself" | "yourselves" | "u" => "you",
        "hath" | "hast" | "has" | "have" | "had" | "hadst" | "having" => "have",
        "doth" | "dost" | "does" | "do" | "doeth" | "didst" | "did" | "done" => "do",
        "art" | "are" | "is" | "am" | "be" | "was" | "were" | "wast" | "wert" | "been" => "be",
        "shalt" | "shall" => "shall",
        "wilt" | "will" => "will",
        "canst" | "can" => "can",
        "couldest" | "could" => "could",
        "wouldest" | "would" => "would",
        "shouldest" | "should" => "should",
        "mayest" | "mayst" | "may" => "may",
        "mightest" | "might" => "might",
        "mine" | "my" => "my",
        "unto" | "to" => "to",
        "saith" | "say" | "says" | "said" | "sayest" => "say",
        "spake" | "spoke" | "spoken" | "speak" => "speak",
        "shew" | "shewed" | "shewn" | "sheweth" | "show" | "showed" | "shown" => "show",
        "whoso" | "whosoever" | "whoever" => "whoever",
        "whatsoever" | "whatever" => "whatever",
        "o" | "oh" => "oh",
        "goes" | "goeth" | "went" | "gone" | "go" => "go",
        "seeth" | "saw" | "seen" | "see" => "see",
        "gave" | "given" => "give",
        "came" => "come",
        "made" => "make",
        "took" | "taken" => "take",
        "knew" | "known" => "know",
        "sent" => "send",
        "brought" => "bring",
        "thought" => "think",
        "found" => "find",
        "told" => "tell",
        "heard" => "hear",
        "ate" | "eaten" => "eat",
        "sat" => "sit",
        "stood" => "stand",
        "wrote" | "written" => "write",
        "arose" | "risen" | "rose" => "rise",
        "fell" | "fallen" => "fall",
        "kept" => "keep",
        "led" => "lead",
        "laid" => "lay",
        "slew" | "slain" => "slay",
        "forgave" | "forgiven" => "forgive",
        "chose" | "chosen" => "choose",
        "drank" | "drunk" => "drink",
        "sang" | "sung" => "sing",
        "ran" => "run",
        "sware" | "swore" | "sworn" => "swear",
        // The WEB writes God's name where other translations have "the LORD".
        "yahweh" | "jehovah" => "lord",
        "ere" => "before",
        "nigh" => "near",
        _ => w,
    }
}

/// Reduce a cleaned word to a shared form, so "loveth", "loves", "loved" and "love" all match.
fn stem(word: &str) -> String {
    let w = modernize(word);
    if w.len() <= 3 || w.chars().any(|c| c.is_ascii_digit()) {
        return w.to_string();
    }
    let mut s = w.to_string();
    // Strip `suffix` (adding `repl`) if at least 3 letters are left.
    let strip = |s: &mut String, suffix: &str, repl: &str| -> bool {
        if s.ends_with(suffix) && s.len() - suffix.len() + repl.len() >= 3 {
            s.truncate(s.len() - suffix.len());
            s.push_str(repl);
            true
        } else {
            false
        }
    };

    // 1. Plurals and modern verb endings: "cries" -> "cry", "priests" -> "priest".
    if !strip(&mut s, "ies", "y")
        && s.ends_with('s')
        && !s.ends_with("ss")
        && !s.ends_with("us")
        && !s.ends_with("is")
    {
        strip(&mut s, "s", "");
    }

    // 2. Old and modern verb endings: "crieth" -> "cry", "believeth" -> "believ".
    let mut stripped = false;
    for (suffix, repl) in [("ieth", "y"), ("iest", "y"), ("ied", "y"), ("eth", ""), ("est", ""), ("ing", ""), ("ed", "")] {
        if strip(&mut s, suffix, repl) {
            stripped = true;
            break;
        }
    }

    // 3. Undo a doubled consonant: "sinneth" -> "sinn" -> "sin". Not ll/ss/ff/zz ("filled" -> "fill").
    if stripped {
        let b = s.as_bytes();
        let n = b.len();
        if n >= 4 && b[n - 1] == b[n - 2] && !b"aeioulsfz".contains(&b[n - 1]) {
            s.pop();
        }
    }

    // 4. Silent e: "love" -> "lov", matching "loved" -> "lov".
    if s.len() > 3 && s.ends_with('e') {
        s.pop();
    }
    s
}

// ---------------------------------------------------------------------------
// Matching
// ---------------------------------------------------------------------------

/// Edit distance with adjacent swaps counted as one edit, giving up past `max`.
fn edit_distance(a: &str, b: &str, max: usize) -> usize {
    let a: Vec<char> = a.chars().collect();
    let b: Vec<char> = b.chars().collect();
    if a.len().abs_diff(b.len()) > max {
        return max + 1;
    }
    let mut prev2 = vec![0usize; b.len() + 1];
    let mut prev: Vec<usize> = (0..=b.len()).collect();
    let mut cur = vec![0usize; b.len() + 1];
    for i in 1..=a.len() {
        cur[0] = i;
        let mut row_min = cur[0];
        for j in 1..=b.len() {
            let cost = usize::from(a[i - 1] != b[j - 1]);
            cur[j] = (prev[j] + 1).min(cur[j - 1] + 1).min(prev[j - 1] + cost);
            if i > 1 && j > 1 && a[i - 1] == b[j - 2] && a[i - 2] == b[j - 1] {
                cur[j] = cur[j].min(prev2[j - 2] + 1);
            }
            row_min = row_min.min(cur[j]);
        }
        if row_min > max {
            return max + 1;
        }
        std::mem::swap(&mut prev2, &mut prev);
        std::mem::swap(&mut prev, &mut cur);
    }
    prev[b.len()]
}

/// One word of the query and the index terms that count as a match for it.
struct QueryTerm {
    /// (term id, match quality: 1.0 exact, less for prefix or typo matches).
    alts: Vec<(u32, f32)>,
    /// What a full match on this word is worth.
    weight: f32,
}

impl QueryTerm {
    fn quality(&self, term: u32) -> Option<f32> {
        self.alts.iter().find(|a| a.0 == term).map(|a| a.1)
    }
}

const PREFIX_QUALITY: f32 = 0.9;
const TYPO_QUALITY: f32 = 0.7;
/// Weight given to a word that isn't in the Bible at all, so it doesn't sink every result.
const UNKNOWN_WEIGHT: f32 = 1.0;

fn query_term(idx: &Index, word: &str, partial: bool) -> QueryTerm {
    let s = stem(word);
    let mut alts: Vec<(u32, f32)> = Vec::new();
    if let Some(&id) = idx.terms.get(&s) {
        alts.push((id, 1.0));
    }

    // The word still being typed: anything it could become.
    if partial && word.len() >= 3 {
        for (i, name) in idx.term_names.iter().enumerate() {
            let id = i as u32;
            if (name.starts_with(word) || name.starts_with(&s)) && !alts.iter().any(|a| a.0 == id) {
                alts.push((id, PREFIX_QUALITY));
            }
        }
    }

    // Unknown word: look for a close spelling.
    if alts.is_empty() {
        let max = match s.chars().count() {
            0..=3 => 0,
            4..=7 => 1,
            _ => 2,
        };
        if max > 0 {
            for (i, name) in idx.term_names.iter().enumerate() {
                if edit_distance(&s, name, max) <= max {
                    alts.push((i as u32, TYPO_QUALITY));
                }
            }
        }
    }

    // Worth as much as its most common match, so a short prefix like "the" stays cheap.
    let weight = alts
        .iter()
        .map(|a| idx.idf(a.0))
        .fold(f32::INFINITY, f32::min);
    let weight = if weight.is_finite() { weight } else { UNKNOWN_WEIGHT };
    QueryTerm { alts, weight }
}

/// A piece of verse text, marked if it matched the query.
#[derive(serde::Serialize, Debug, Clone)]
pub struct Part {
    pub text: String,
    pub hit: bool,
}

#[derive(serde::Serialize, Debug, Clone)]
pub struct Hit {
    /// Display reference, which the reference parser also accepts ("John 3:16").
    pub reference: String,
    /// Verse text (trimmed to start near the first match) split into matched/unmatched parts.
    pub parts: Vec<Part>,
}

/// Most results returned to the bar.
pub const MAX_HITS: usize = 20;
/// Candidates re-scored for word order before picking the final list.
const RESCORE: usize = 400;

/// Find verses matching `query`. `partial` means the last word may still be half-typed.
pub fn search(query: &str, partial: bool, t: &'static dyn Translation) -> Vec<Hit> {
    let idx = index(t);
    let words: Vec<String> = tokens(query).into_iter().map(|(_, _, w)| w).collect();
    if words.is_empty() {
        return Vec::new();
    }
    let last = words.len() - 1;
    let ordered: Vec<QueryTerm> = words
        .iter()
        .enumerate()
        .map(|(i, w)| query_term(idx, w, partial && i == last))
        .collect();

    // Score each distinct word once, however often it was typed.
    let mut seen = HashSet::new();
    let distinct: Vec<&QueryTerm> = ordered
        .iter()
        .zip(&words)
        .filter(|(_, w)| seen.insert(stem(w)))
        .map(|(q, _)| q)
        .collect();
    let total: f32 = distinct.iter().map(|q| q.weight).sum();
    let known = distinct.iter().filter(|q| !q.alts.is_empty()).count();
    if known == 0 {
        return Vec::new();
    }

    // Weighted share of the query found in each verse.
    let n = idx.verses.len();
    let mut score = vec![0f32; n];
    let mut matched = vec![0u8; n];
    let mut best = vec![0f32; n];
    let mut touched: Vec<u32> = Vec::new();
    for q in &distinct {
        for &(term, quality) in &q.alts {
            for &v in &idx.postings[term as usize] {
                let b = &mut best[v as usize];
                if *b == 0.0 {
                    touched.push(v);
                }
                *b = b.max(quality);
            }
        }
        for v in touched.drain(..) {
            let v = v as usize;
            score[v] += q.weight * best[v];
            matched[v] += 1;
            best[v] = 0.0;
        }
    }

    // Long queries may miss a few words (memory is fuzzy); short ones must mostly match.
    let need_words = match distinct.len() {
        1 => 1,
        2..=3 => 2,
        k => (k + 1) / 2,
    };
    // Low enough that a lone misspelt word (typo quality 0.7) still counts.
    let need_share = if distinct.len() <= 2 { 0.65 } else { 0.5 };
    let mut candidates: Vec<(usize, f32)> = (0..n)
        .filter(|&v| matched[v] as usize >= need_words.min(known))
        .map(|v| (v, score[v] / total))
        .filter(|&(_, share)| share >= need_share)
        .collect();
    candidates.sort_by(|a, b| b.1.total_cmp(&a.1));
    candidates.truncate(RESCORE);

    // Bonus for query words appearing next to each other in the same order, plus a small
    // nudge towards shorter verses, which are usually what a short phrase was quoting.
    let mut ranked: Vec<(usize, f32)> = candidates
        .into_iter()
        .map(|(v, share)| {
            let order = order_score(&ordered, &idx.words[v]);
            let len = idx.words[v].len() as f32;
            (v, share + 0.3 * order - 0.0005 * len)
        })
        .collect();
    ranked.sort_by(|a, b| b.1.total_cmp(&a.1));
    ranked.truncate(MAX_HITS);

    ranked
        .into_iter()
        .map(|(v, _)| {
            let (book, ch, verse) = idx.verses[v];
            let passage = Passage {
                book,
                segments: vec![Segment { start: (ch, verse), end: (ch, verse), whole_chapters: false }],
            };
            let text = t.verse(book, ch, verse).unwrap_or_default();
            Hit { reference: display(&passage, t), parts: highlight(text, &ordered, idx) }
        })
        .collect()
}

/// Share of neighbouring query words that also sit together, in order, in the verse.
/// One extra word in between is allowed ("only Son" still matches "only begotten Son").
fn order_score(query: &[QueryTerm], verse: &[u32]) -> f32 {
    if query.len() < 2 {
        return 0.0;
    }
    let positions: Vec<Vec<usize>> = query
        .iter()
        .map(|q| (0..verse.len()).filter(|&p| q.quality(verse[p]).is_some()).collect())
        .collect();
    let pairs = positions
        .windows(2)
        .filter(|w| w[0].iter().any(|&a| w[1].iter().any(|&b| b > a && b - a <= 2)))
        .count();
    pairs as f32 / (query.len() - 1) as f32
}

/// Words shown before the first match when a long verse is trimmed.
const LEAD_WORDS: usize = 4;
/// Trim the start of the verse if the first match is further in than this many words.
const TRIM_AFTER: usize = 10;

/// Split verse text into matched and unmatched parts, trimming a long lead-in.
fn highlight(text: &str, query: &[QueryTerm], idx: &Index) -> Vec<Part> {
    let toks = tokens(text);
    let is_hit = |w: &str| {
        idx.terms
            .get(&stem(w))
            .is_some_and(|&id| query.iter().any(|q| q.quality(id).is_some()))
    };
    let hits: Vec<bool> = toks.iter().map(|(_, _, w)| is_hit(w)).collect();

    let mut parts = Vec::new();
    let mut pos = 0;
    if let Some(first) = hits.iter().position(|&h| h) {
        if first > TRIM_AFTER {
            pos = toks[first - LEAD_WORDS].0;
            parts.push(Part { text: "…".into(), hit: false });
        }
    }
    for ((start, end, _), hit) in toks.iter().zip(&hits) {
        if *start < pos || !hit {
            continue;
        }
        if *start > pos {
            parts.push(Part { text: text[pos..*start].to_string(), hit: false });
        }
        parts.push(Part { text: text[*start..*end].to_string(), hit: true });
        pos = *end;
    }
    if pos < text.len() {
        parts.push(Part { text: text[pos..].to_string(), hit: false });
    }
    parts
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bible::kjv;

    /// References of the top `n` results.
    fn top(q: &str, partial: bool, n: usize) -> Vec<String> {
        search(q, partial, kjv()).into_iter().take(n).map(|h| h.reference).collect()
    }

    #[track_caller]
    fn first(q: &str, expect: &str) {
        let got = top(q, false, 5);
        assert_eq!(got.first().map(String::as_str), Some(expect), "{q:?} gave {got:?}");
    }

    #[track_caller]
    fn within(q: &str, partial: bool, n: usize, expect: &str) {
        let got = top(q, partial, n);
        assert!(got.iter().any(|r| r == expect), "{q:?} gave {got:?}");
    }

    #[test]
    fn stems_match_old_and_new_forms() {
        for group in [
            ["loveth", "loves", "loved", "love"],
            ["believeth", "believes", "believed", "believing"],
            ["crieth", "cries", "cried", "cry"],
            ["blesseth", "blessed", "blesses", "bless"],
            ["sinneth", "sinned", "sins", "sin"],
            ["thee", "thou", "you", "your"],
            ["spake", "spoke", "spoken", "speak"],
            ["priests", "priest", "priest", "priest"],
        ] {
            let s: Vec<String> = group.iter().map(|w| stem(w)).collect();
            assert!(s.iter().all(|x| *x == s[0]), "{group:?} -> {s:?}");
        }
    }

    #[test]
    fn kjv_wording() {
        first("for god so loved the world", "John 3:16");
        first("the lord is my shepherd", "Psalm 23:1");
        first("jesus wept", "John 11:35");
        first("i can do all things through christ", "Philippians 4:13");
        first("all things work together for good", "Romans 8:28");
        first("be still and know that i am god", "Psalm 46:10");
    }

    #[test]
    fn modern_wording() {
        first("your word is a lamp to my feet", "Psalm 119:105");
        first("trust in the lord with all your heart", "Proverbs 3:5");
        // John 3:15 has the same words, so either may rank first.
        within("whoever believes in him should not perish", false, 2, "John 3:16");
        within("god so loved the world that he gave his one and only son", false, 3, "John 3:16");
        within("i am the way the truth and the life", false, 3, "John 14:6");
    }

    #[test]
    fn other_translations() {
        use crate::bible::{bsb, web};
        let first_in = |t: &'static dyn Translation, q: &str| {
            search(q, false, t).first().map(|h| h.reference.clone()).unwrap_or_default()
        };
        assert_eq!(first_in(bsb(), "god so loved the world that he gave his one and only son"), "John 3:16");
        assert_eq!(first_in(bsb(), "the lord is my shepherd"), "Psalm 23:1");
        // The WEB says "Yahweh"; searching "the lord" still finds it.
        assert_eq!(first_in(web(), "the lord is my shepherd"), "Psalm 23:1");
        assert_eq!(first_in(web(), "jesus wept"), "John 11:35");
    }

    #[test]
    fn typos_and_half_typed_words() {
        first("the lord is my shepard", "Psalm 23:1");
        first("for god so lovd the wrold", "John 3:16");
        within("the lord is my shep", true, 3, "Psalm 23:1");
        within("in the beginning was the wo", true, 3, "John 1:1");
        assert!(!top("wrold", false, 1).is_empty(), "a lone typo should still find verses");
    }

    #[test]
    fn highlights_matched_words() {
        let hit = &search("jesus wept", false, kjv())[0];
        let marked: Vec<&str> = hit.parts.iter().filter(|p| p.hit).map(|p| p.text.as_str()).collect();
        assert_eq!(marked, ["Jesus", "wept"]);
        let joined: String = hit.parts.iter().map(|p| p.text.as_str()).collect();
        assert_eq!(joined, "Jesus wept.");
    }

    #[test]
    fn nothing_for_nonsense() {
        assert!(search("qwxz zzvv", false, kjv()).is_empty());
        assert!(search("   ", false, kjv()).is_empty());
    }
}

#[cfg(test)]
mod timing {
    /// Run with `cargo test --release --lib timing -- --ignored --nocapture`.
    #[test]
    #[ignore]
    fn search_speed() {
        let t = crate::bible::kjv();
        let start = std::time::Instant::now();
        super::index(t);
        println!("index built in {:?}", start.elapsed());
        for q in ["the", "for god so loved the world that he gave his one and only son", "the lord is my shep", "wrold"] {
            let start = std::time::Instant::now();
            let n = super::search(q, true, t).len();
            println!("{q:?}: {n} hits in {:?}", start.elapsed());
        }
    }
}
