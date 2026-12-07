//! Words whose sound depends on the sentence, as Kitten should say them.
//!
//! The rules and their tests come from Berang’s original Swift text front end.
//!
//! Misaki picks a heteronym's sound from a part-of-speech tagger. `mark` writes Misaki's `[word](/phonemes/)` markup
//! around the words a rule is sure of and leaves every other word to Misaki. A rule that is unsure leaves the word
//! alone.

use regex::Regex;
use std::collections::HashSet;
use std::sync::LazyLock;

/// `text` with an override around each word the rules are sure of.
pub fn mark(text: &str) -> String {
    let words = split(text);
    let mut marked = String::new();
    let mut copied = 0;
    for i in 0..words.len() {
        let word = &words[i];
        let context = Context { words: &words, i };
        if context.joined() || is_linked(text, word.start, word.end) {
            continue;
        }
        let Some(sound) = sound_of(&context) else {
            continue;
        };
        marked.push_str(&text[copied..word.start]);
        marked.push_str(&format!("[{}](/{}/)", word.text, sound));
        copied = word.end;
    }
    marked.push_str(&text[copied..]);
    marked
}

/// `text` with "read" marked as present tense wherever it is not marked yet.
///
/// Apple's tagger, under the Swift Misaki, never reports a past tense, so "read" is "reed" unless `mark` is sure it is
/// "red". `misaki-rs` has a spaCy-style tagger that does report one, and takes "I read every night" for the past. This
/// gives the Rust build the Swift build's default. Run it after the hyphens are gone, so "read-only" is two words.
pub fn mark_read_present(text: &str) -> String {
    let words = split(text);
    let mut marked = String::new();
    let mut copied = 0;
    for word in &words {
        if word.lower != "read" || is_linked(text, word.start, word.end) {
            continue;
        }
        marked.push_str(&text[copied..word.start]);
        marked.push_str(&format!("[{}](/ɹˈid/)", word.text));
        copied = word.end;
    }
    marked.push_str(&text[copied..]);
    marked
}

// MARK: Words

/// What lies between a word and the next.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Gap {
    Space,
    Comma,
    Hyphen,
    Apostrophe,
    /// Anything that ends a sentence or a clause, and the end of the text.
    Stop,
}

/// Swift's `CharacterSet.whitespaces`: spaces and tabs, but not line breaks.
fn is_blank(c: char) -> bool {
    c.is_whitespace()
        && !matches!(
            c,
            '\n' | '\r' | '\u{b}' | '\u{c}' | '\u{85}' | '\u{2028}' | '\u{2029}'
        )
}

impl Gap {
    fn of(between: &str, at_end: bool) -> Gap {
        let marks = between.trim_matches(is_blank);
        if between.contains('\n') {
            Gap::Stop
        } else if marks.is_empty() {
            if at_end { Gap::Stop } else { Gap::Space }
        } else if marks == "," {
            Gap::Comma
        } else if between == "-" {
            Gap::Hyphen
        } else if marks == "'" || marks == "\u{2019}" {
            Gap::Apostrophe
        } else {
            Gap::Stop
        }
    }
}

struct Word {
    start: usize,
    end: usize,
    text: String,
    lower: String,
    after: Gap,
}

impl Word {
    fn is_capital_letter(&self) -> bool {
        self.text.chars().count() == 1 && self.text.chars().next().is_some_and(char::is_uppercase)
    }
    fn is_all_caps(&self) -> bool {
        self.text.chars().count() > 1 && self.text.chars().all(char::is_uppercase)
    }
    fn is_capitalized(&self) -> bool {
        self.text.chars().count() > 1
            && self.text.chars().next().is_some_and(char::is_uppercase)
            && !self.is_all_caps()
    }
}

static WORD: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"[A-Za-z]+(?:['\u{2019}][A-Za-z]+)*").unwrap());

fn split(text: &str) -> Vec<Word> {
    let found: Vec<_> = WORD.find_iter(text).collect();
    (0..found.len())
        .map(|i| {
            let m = &found[i];
            let end = found.get(i + 1).map_or(text.len(), |next| next.start());
            let said = m.as_str().to_string();
            Word {
                start: m.start(),
                end: m.end(),
                lower: said.to_lowercase().replace('\u{2019}', "'"),
                text: said,
                after: Gap::of(&text[m.end()..end], i + 1 == found.len()),
            }
        })
        .collect()
}

/// Whether the word sits in Misaki's own `[word](phonemes)` markup.
fn is_linked(text: &str, start: usize, end: usize) -> bool {
    text[..start].ends_with('[') || text[end..].starts_with(']')
}

fn is_adverb(word: &str) -> bool {
    ADVERBS.contains(word)
        || (word.chars().count() > 4 && word.ends_with("ly") && !NOT_ADVERBS.contains(word))
}

/// One word and the words around it.
struct Context<'a> {
    words: &'a [Word],
    i: usize,
}

impl Context<'_> {
    fn word(&self) -> &Word {
        &self.words[self.i]
    }
    /// The next word, when nothing but a space comes between.
    fn next(&self) -> Option<&Word> {
        if self.word().after == Gap::Space {
            self.words.get(self.i + 1)
        } else {
            None
        }
    }
    fn next_lower(&self) -> &str {
        self.next().map_or("", |w| w.lower.as_str())
    }
    fn clause_end(&self) -> bool {
        matches!(self.word().after, Gap::Comma | Gap::Stop)
    }
    /// A hyphen joins the word to another, and Berang says a joined word as two words in a row.
    fn joined(&self) -> bool {
        self.word().after == Gap::Hyphen
            || (self.i > 0 && self.words[self.i - 1].after == Gap::Hyphen)
    }
    fn starts_sentence(&self) -> bool {
        self.i == 0 || self.words[self.i - 1].after == Gap::Stop
    }

    /// Up to `n` words before this one in the same clause, nearest first.
    fn before(&self, n: usize) -> Vec<&Word> {
        let mut found = Vec::new();
        let mut j = self.i;
        while j > 0 && self.words[j - 1].after == Gap::Space && found.len() < n {
            j -= 1;
            found.push(&self.words[j]);
        }
        found
    }

    /// Up to `n` words before this one with the adverbs next to it left out, nearest first, and whether there were any.
    fn before_adverbs(&self, n: usize) -> (Vec<&str>, bool) {
        let mut found: Vec<&str> = Vec::new();
        let mut skipped = false;
        for w in self.before(n + 4) {
            if found.len() >= n {
                continue;
            }
            if found.is_empty() && is_adverb(&w.lower) {
                skipped = true;
            } else {
                found.push(&w.lower);
            }
        }
        (found, skipped)
    }

    /// Whether the sentence names a time in the past: "yesterday", "ago", "last week".
    fn sentence_has_past_time(&self) -> bool {
        let (mut start, mut end) = (self.i, self.i);
        while start > 0 && self.words[start - 1].after != Gap::Stop {
            start -= 1;
        }
        while end + 1 < self.words.len() && self.words[end].after != Gap::Stop {
            end += 1;
        }
        (start..=end).any(|j| {
            PAST_TIMES.contains(self.words[j].lower.as_str())
                || (self.words[j].lower == "last"
                    && j < end
                    && TIMES.contains(self.words[j + 1].lower.as_str()))
        })
    }
}

// MARK: Rules

fn sound_of(c: &Context) -> Option<&'static str> {
    if c.word().text == "A" {
        return letter_a(c);
    }
    match c.word().lower.as_str() {
        "lives" => lives(c),
        "live" => live(c),
        "read" => read(c),
        "content" => content(c),
        "minute" => minute(c),
        "wound" => wound(c),
        _ => None,
    }
}

/// "lives": the plural of life after a determiner, an adjective, a possessive, or a verb that takes lives; the verb
/// after a pronoun, or after a noun when the clause ends or a place follows.
fn lives(c: &Context) -> Option<&'static str> {
    if c.i > 0 && c.words[c.i - 1].after == Gap::Apostrophe {
        return Some("lˈIvz");
    }
    let p = c.before(1).first()?.lower.as_str();
    if p.ends_with("'s") || LIVES_NOUN_LEADS.contains(p) {
        return Some("lˈIvz");
    }
    if p.ends_with("ed") || p.ends_with("ing") {
        return None;
    }
    if SUBJECTS.contains(p) {
        return Some("lˈɪvz");
    }
    noun_subject(c, true).then_some("lˈɪvz")
}

/// "live": the verb after "to", a modal, "do", or a subject pronoun, and after a noun the way "lives" is; the
/// adjective after an article or possessive, and after "go", "play", "broadcast", or "be".
fn live(c: &Context) -> Option<&'static str> {
    let p = c.before(1).first()?.lower.as_str();
    if LIVE_VERB_LEADS.contains(p) || p.ends_with("'ll") || p.ends_with("'d") {
        return Some("lˈɪv");
    }
    if LIVE_ADJECTIVE_LEADS.contains(p) {
        return Some("lˈIv");
    }
    let asked = c
        .before(5)
        .iter()
        .any(|w| matches!(w.lower.as_str(), "do" | "does" | "did"));
    noun_subject(c, asked).then_some("lˈɪv")
}

/// Whether the word after a noun is its verb: a determiner, a possessive, or "where" starts the noun phrase, and a
/// preposition or place follows, or the clause ends and `end_counts`.
fn noun_subject(c: &Context, end_counts: bool) -> bool {
    if !c
        .before(3)
        .iter()
        .any(|w| NOUN_PHRASE_STARTS.contains(w.lower.as_str()))
    {
        return false;
    }
    PLACES.contains(c.next_lower()) || (c.clause_end() && end_counts)
}

/// "read": past after "have", "has", "had", "was", "were", or "been", also across a subject as in "Have you read";
/// and after a subject pronoun when the sentence names a time in the past. Present otherwise, which is Misaki's own
/// choice.
fn read(c: &Context) -> Option<&'static str> {
    let (lead, _) = c.before_adverbs(2);
    let p = *lead.first()?;
    if PAST_AUXILIARIES.contains(p) || p.ends_with("'ve") {
        return Some("ɹˈɛd");
    }
    if !PRONOUN_SUBJECTS.contains(p) {
        return None;
    }
    if lead.len() > 1 && PAST_AUXILIARIES.contains(lead[1]) {
        return Some("ɹˈɛd");
    }
    let blocked = c
        .before(5)
        .iter()
        .any(|w| BLOCKERS.contains(w.lower.as_str()));
    (!blocked && c.sentence_has_past_time()).then_some("ɹˈɛd")
}

/// "content", unlike its noun, after a verb that links it to its subject and before "with", "to", and the like.
fn content(c: &Context) -> Option<&'static str> {
    let (lead, skipped) = c.before_adverbs(1);
    let p = *lead.first()?;
    let tail = c.clause_end() || CONTENT_TAILS.contains(c.next_lower());
    if LINKING.contains(p) {
        return tail.then_some("kəntˈɛnt");
    }
    if COPULAS.contains(p) || p.ends_with("'m") || p.ends_with("'re") {
        return (CONTENT_PREPOSITIONS.contains(c.next_lower()) || (skipped && tail))
            .then_some("kəntˈɛnt");
    }
    None
}

/// "minute", tiny, only when a verb that links it to its subject comes before it and the clause ends.
fn minute(c: &Context) -> Option<&'static str> {
    let (lead, _) = c.before_adverbs(1);
    let p = *lead.first()?;
    if !(COPULAS.contains(p) || LINKING.contains(p)) {
        return None;
    }
    (c.clause_end() || matches!(c.next_lower(), "in" | "compared" | "relative" | "when"))
        .then_some("mInˈut")
}

/// "wound", the past of wind, after "he", "she", or "it", and after "have" or "be", where the verb that hurts is
/// "wounded".
fn wound(c: &Context) -> Option<&'static str> {
    let (lead, _) = c.before_adverbs(1);
    let p = *lead.first()?;
    (matches!(p, "he" | "she" | "it") || PAST_AUXILIARIES.contains(p) || p.ends_with("'ve"))
        .then_some("wˈWnd")
}

/// "A" as a letter. After another capital letter, as in "U S A" or "L A Lakers". At the start of a sentence, where an
/// article is capitalised too, only when the spelled word is plainly one: "A I", or "A T and T" but not "A Q and A"
/// from "A Q&A". Anywhere else in a sentence, since an article is capitalised only to start a sentence or a title:
/// "Vitamin A helps" and "Q and A", but not "WHAT A DAY" or "Man Bites A Dog".
fn letter_a(c: &Context) -> Option<&'static str> {
    let letter = "ˈA";
    if c.i > 0 {
        let prev = &c.words[c.i - 1];
        if prev.after == Gap::Space && prev.is_capital_letter() && prev.text != "I" {
            return Some(letter);
        }
    }
    if c.starts_sentence() {
        let next = c.next()?;
        if !next.is_capital_letter() || next.after == Gap::Hyphen {
            return None;
        }
        if next.text == "I" {
            return Some(letter);
        }
        let run: Vec<&Word> = c.words[c.i + 1..].iter().take(3).collect();
        if run.len() != 3 || !run.iter().take(2).all(|w| w.after == Gap::Space) {
            return None;
        }
        let (and, last) = (run[1], run[2]);
        return (and.lower == "and"
            && last.is_capital_letter()
            && last.text != "A"
            && last.after != Gap::Hyphen)
            .then_some(letter);
    }
    let before = &c.words[c.i - 1];
    if before.is_all_caps() {
        return None;
    }
    if let Some(next) = c.next() {
        if next.is_all_caps() || next.is_capitalized() {
            return None;
        }
    }
    Some(letter)
}

// MARK: Word lists

fn list(words: &str) -> HashSet<&'static str> {
    // The lists are literals, so leaking them keeps every set a `HashSet<&'static str>`.
    let words: &'static str = Box::leak(words.to_string().into_boxed_str());
    words.split(' ').filter(|w| !w.is_empty()).collect()
}

fn union(a: &HashSet<&'static str>, b: &HashSet<&'static str>) -> HashSet<&'static str> {
    a.union(b).copied().collect()
}

static ARTICLES: LazyLock<HashSet<&str>> = LazyLock::new(|| list("the a an this these those"));
static POSSESSIVES: LazyLock<HashSet<&str>> =
    LazyLock::new(|| list("my your his her its our their whose"));
static QUANTIFIERS: LazyLock<HashSet<&str>> = LazyLock::new(|| {
    list(concat!(
        "some any no every each all both many most few several more other another such countless numerous one two three four ",
        "five six seven eight nine ten eleven twelve dozen dozens hundred hundreds thousand thousands million millions"
    ))
});
/// Words that start a noun phrase, so the word after a noun inside one is a verb.
static NOUN_PHRASE_STARTS: LazyLock<HashSet<&str>> = LazyLock::new(|| {
    union(
        &union(&ARTICLES, &POSSESSIVES),
        &union(&QUANTIFIERS, &list("that where")),
    )
});

static LIVES_ADJECTIVES: LazyLock<HashSet<&str>> = LazyLock::new(|| {
    list(concat!(
        "daily everyday ordinary private personal whole entire own real public professional working digital past previous future ",
        "early later young old new little human innocent normal busy separate happy healthy long short better social other ",
        "full good hard easy quiet simple comfortable meaningful different same regular modern fulfilling second double"
    ))
});
static LIVES_VERBS: LazyLock<HashSet<&str>> = LazyLock::new(|| {
    list(concat!(
        "save saves saved saving risk risks risked risking lose loses lost losing claim claims claimed ruin ruins ruined threaten ",
        "threatens threatened change changes changed changing improve improves improved transform transforms transformed ",
        "touch touches touched shape shapes shaped spend spends spent give gives gave giving sacrifice sacrificed end ends ",
        "ended take takes took taking enrich enriched protect protects protected endanger endangers endangered rebuild ",
        "rebuilt build builds built of"
    ))
});
static LIVES_NOUN_LEADS: LazyLock<HashSet<&str>> = LazyLock::new(|| {
    let articles: HashSet<&str> = ARTICLES.iter().copied().filter(|w| *w != "that").collect();
    union(
        &union(
            &union(&articles, &POSSESSIVES),
            &union(&QUANTIFIERS, &LIVES_ADJECTIVES),
        ),
        &LIVES_VERBS,
    )
});
static SUBJECTS: LazyLock<HashSet<&str>> = LazyLock::new(|| {
    list(
        "he she it who which that everyone everybody someone somebody anyone anybody nobody everything something nothing",
    )
});
static PLACES: LazyLock<HashSet<&str>> = LazyLock::new(|| {
    list(concat!(
        "in on at near with inside outside within under beside behind between among around across through here there alone nearby ",
        "abroad together next off by from upstairs downstairs somewhere elsewhere overseas"
    ))
});

static LIVE_VERB_LEADS: LazyLock<HashSet<&str>> = LazyLock::new(|| {
    list(concat!(
        "to we they you i who do does did don't doesn't didn't can could will would shall should must may might cannot can't won't ",
        "wouldn't couldn't not let's please"
    ))
});
static LIVE_ADJECTIVE_LEADS: LazyLock<HashSet<&str>> = LazyLock::new(|| {
    list(concat!(
        "a an the this its their our my your his her ",
        "go goes went going gone play plays played playing broadcast broadcasts broadcasted stream streams streamed streaming ",
        "perform performs performed performing air airs aired airing watch watched watching is are was were be been being"
    ))
});

static PAST_AUXILIARIES: LazyLock<HashSet<&str>> =
    LazyLock::new(|| list("have has had haven't hasn't hadn't was were wasn't weren't been"));
static PRONOUN_SUBJECTS: LazyLock<HashSet<&str>> = LazyLock::new(|| {
    list("i you we they he she it who anyone anybody everyone everybody someone somebody nobody")
});
static BLOCKERS: LazyLock<HashSet<&str>> = LazyLock::new(|| {
    list(
        "to will would can could should must may might shall do does did don't doesn't didn't won't can't cannot let's please if whenever unless",
    )
});
static PAST_TIMES: LazyLock<HashSet<&str>> =
    LazyLock::new(|| list("yesterday ago earlier already"));
static TIMES: LazyLock<HashSet<&str>> = LazyLock::new(|| {
    list(concat!(
        "night week month year summer winter spring autumn fall weekend century decade time semester quarter monday tuesday ",
        "wednesday thursday friday saturday sunday january february march april may june july august september october november december"
    ))
});

static ADVERBS: LazyLock<HashSet<&str>> = LazyLock::new(|| {
    list(concat!(
        "already just never ever not also still only finally previously recently once yet really actually always all both ",
        "very quite perfectly entirely rather more less pretty so too fairly reasonably completely now simply extremely relatively then"
    ))
});
static NOT_ADVERBS: LazyLock<HashSet<&str>> =
    LazyLock::new(|| list("family reply supply apply assembly italy belly jelly rally ally"));

static LINKING: LazyLock<HashSet<&str>> = LazyLock::new(|| {
    list(
        "seem seems seemed feel feels felt look looks looked remain remains remained stay stays stayed become becomes became",
    )
});
static COPULAS: LazyLock<HashSet<&str>> =
    LazyLock::new(|| list("be is are was were been am being"));
static CONTENT_PREPOSITIONS: LazyLock<HashSet<&str>> =
    LazyLock::new(|| list("with to that in about enough being"));
static CONTENT_TAILS: LazyLock<HashSet<&str>> = LazyLock::new(|| {
    union(
        &CONTENT_PREPOSITIONS,
        &list("when after until because now here there again today tonight"),
    )
});
