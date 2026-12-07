//! `mac/Tests/HeteronymsTests/HeteronymsTests.swift`, case for case.

use berang_text::heteronyms::{mark, mark_read_present};
use regex::Regex;

const NOUN: &str = "lˈIvz";
const VERB: &str = "lˈɪvz";
const ADJECTIVE: &str = "lˈIv";
const INFINITIVE: &str = "lˈɪv";
const PAST: &str = "ɹˈɛd";
const LETTER: &str = "ˈA";

/// The sentence with `word` marked, which is how `mark` should return it.
fn marked(text: &str, word: &str, sound: Option<&str>) -> String {
    let Some(sound) = sound else {
        return text.to_string();
    };
    let found = Regex::new(&format!(r"\b{word}\b"))
        .unwrap()
        .find(text)
        .expect("word in text");
    format!(
        "{}[{word}](/{sound}/){}",
        &text[..found.start()],
        &text[found.end()..]
    )
}

fn check(cases: &[(&str, &str, Option<&str>)]) {
    for (text, word, sound) in cases {
        assert_eq!(mark(text), marked(text, word, *sound), "{text}");
    }
}

#[test]
fn lives() {
    check(&[
        ("A cat has nine lives.", "lives", Some(NOUN)),
        ("Doctors save lives every day.", "lives", Some(NOUN)),
        (
            "Everyone's lives changed after the move.",
            "lives",
            Some(NOUN),
        ),
        (
            "Their daily lives in the city are quiet.",
            "lives",
            Some(NOUN),
        ),
        (
            "Ordinary people's lives are getting harder.",
            "lives",
            Some(NOUN),
        ),
        ("The kids' lives were quiet.", "lives", Some(NOUN)),
        ("Hundreds died, ruined lives.", "lives", Some(NOUN)),
        (
            "That's where the work lives, and it helps.",
            "lives",
            Some(VERB),
        ),
        (
            "The code lives in a separate repository.",
            "lives",
            Some(VERB),
        ),
        ("Her whole family lives in Bandung.", "lives", Some(VERB)),
        (
            "Nobody knows where the old server lives.",
            "lives",
            Some(VERB),
        ),
        ("Who lives in that house?", "lives", Some(VERB)),
        (
            "Their work lives and home lives blur together.",
            "lives",
            None,
        ),
        ("Lives were lost in the flood.", "lives", None),
        ("Rewrite the [lives](/lˈIvz/) in this line.", "lives", None),
    ]);
}

#[test]
fn live() {
    check(&[
        ("A live wire hung from the pole.", "live", Some(ADJECTIVE)),
        ("The show is broadcast live.", "live", Some(ADJECTIVE)),
        ("The band will play live tonight.", "live", Some(ADJECTIVE)),
        ("The concert goes live at nine.", "live", Some(ADJECTIVE)),
        ("I want to live somewhere warm.", "live", Some(INFINITIVE)),
        ("They live on the third floor.", "live", Some(INFINITIVE)),
        ("Many people live in the city.", "live", Some(INFINITIVE)),
        ("Where do your files live?", "live", Some(INFINITIVE)),
        (
            "People who live alone need company.",
            "live",
            Some(INFINITIVE),
        ),
        // the clause ends, but "live" is an adverb here
        ("Millions watched the match live.", "live", None),
        ("Live updates appear on the front page.", "live", None),
        ("Some live concerts sell out.", "live", None),
        ("Set up a live-stream.", "live", None),
    ]);
}

#[test]
fn read() {
    check(&[
        ("Have you read the docs?", "read", Some(PAST)),
        ("She has already read all of his books.", "read", Some(PAST)),
        ("I've read it twice.", "read", Some(PAST)),
        ("The letter was read aloud.", "read", Some(PAST)),
        ("Yesterday I read the first chapter.", "read", Some(PAST)),
        ("I read that book last year.", "read", Some(PAST)),
        ("She read the whole thing two days ago.", "read", Some(PAST)),
        ("I read every night before bed.", "read", None),
        ("Read the docs first.", "read", None),
        ("Did you read it yesterday?", "read", None),
        ("Yesterday we decided to read the manual.", "read", None),
        ("Books are read more often in winter.", "read", None),
        ("You can read it on your phone.", "read", None),
        ("I will read it tomorrow.", "read", None),
    ]);
}

#[test]
fn others() {
    check(&[
        (
            "He seemed content with the answer.",
            "content",
            Some("kəntˈɛnt"),
        ),
        (
            "She stayed content after dinner.",
            "content",
            Some("kəntˈɛnt"),
        ),
        ("I'm content with that.", "content", Some("kəntˈɛnt")),
        ("The page loads its content slowly.", "content", None),
        ("We publish new content every week.", "content", None),
        ("They became content creators.", "content", None),
        ("The page feels content-heavy.", "content", None),
        ("The difference is minute.", "minute", Some("mInˈut")),
        (
            "These differences are very minute compared to the rest.",
            "minute",
            Some("mInˈut"),
        ),
        ("Wait a minute before trying again.", "minute", None),
        ("Every minute counts.", "minute", None),
        ("He wound the rope around the post.", "wound", Some("wˈWnd")),
        (
            "The road had wound through the hills.",
            "wound",
            Some("wˈWnd"),
        ),
        ("The wound healed in a week.", "wound", None),
        ("A deep wound needs care.", "wound", None),
    ]);
}

#[test]
fn letters() {
    check(&[
        ("A I is changing how we work.", "A", Some(LETTER)),
        ("A T and T raised its prices.", "A", Some(LETTER)),
        ("Shares of A T and T fell.", "A", Some(LETTER)),
        ("The U S A won the match.", "A", Some(LETTER)),
        ("He plays for the L A Lakers.", "A", Some(LETTER)),
        ("Q and A sessions run every Friday.", "A", Some(LETTER)),
        ("Vitamin A helps your eyes.", "A", Some(LETTER)),
        ("Plan A failed, so we tried plan B.", "A", Some(LETTER)),
        ("He said A is for apple.", "A", Some(LETTER)),
        ("I got an A on the test.", "A", Some(LETTER)),
        ("A dog barked at the mailman.", "A", None),
        ("A T-shirt is cheaper than a jacket.", "A", None),
        ("A U S citizen can vote.", "A", None),
        ("Note: A good plan beats luck.", "A", None),
        ("WHAT A DAY it was.", "A", None),
        ("He told Man Bites A Dog.", "A", None),
        ("She is a doctor.", "A", None),
    ]);
}

#[test]
fn spells_only_the_letter_in_a_q_and_a() {
    assert_eq!(
        mark("A Q and A session was held."),
        "A Q and [A](/ˈA/) session was held."
    );
}

#[test]
fn keeps_punctuation_and_spacing() {
    assert_eq!(
        mark("Where it lives, \"and\" more.\n\nNext"),
        "Where it [lives](/lˈɪvz/), \"and\" more.\n\nNext"
    );
    assert_eq!(mark(""), "");
    assert_eq!(
        mark("No heteronyms here — just 3 numbers."),
        "No heteronyms here — just 3 numbers."
    );
}

/// What `mark_read_present` adds for the Rust tagger: "read" says "reed" unless it is marked already.
#[test]
fn read_is_present_unless_marked() {
    assert_eq!(
        mark_read_present("I read every night."),
        "I [read](/ɹˈid/) every night."
    );
    assert_eq!(
        mark_read_present("Have [read](/ɹˈɛd/) it."),
        "Have [read](/ɹˈɛd/) it."
    );
    assert_eq!(
        mark_read_present("Read it, reading reads."),
        "[Read](/ɹˈid/) it, reading reads."
    );
}
