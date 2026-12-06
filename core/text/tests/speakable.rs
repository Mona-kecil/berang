use std::sync::LazyLock;

use berang_text::speakable::{Chunk, SourceSpan, UrlStyle, prepare, word_starts};
use serde_json::Value;

static CASES: LazyLock<Value> = LazyLock::new(|| {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../bench/clean/cases.json");
    serde_json::from_str(&std::fs::read_to_string(path).expect("cases.json"))
        .expect("cases.json is JSON")
});

fn strings(v: &Value) -> Vec<String> {
    v.as_array()
        .expect("array")
        .iter()
        .map(|s| s.as_str().expect("string").to_string())
        .collect()
}

fn texts(chunks: &[Chunk]) -> Vec<&str> {
    chunks.iter().map(|c| c.text.as_str()).collect()
}

fn utf16_slice(src: &str, span: SourceSpan) -> String {
    let units: Vec<u16> = src.encode_utf16().collect();
    String::from_utf16(&units[span.start as usize..span.end as usize])
        .expect("a span between characters")
}

fn inputs() -> Vec<String> {
    ["text", "chunks"]
        .iter()
        .flat_map(|k| CASES[k].as_array().expect("array").iter())
        .map(|c| c["in"].as_str().expect("in").to_string())
        .collect()
}

#[test]
fn speaks_every_text_case() {
    let cases = CASES["text"].as_array().expect("text cases");
    assert!(cases.len() >= 60);
    let failures: Vec<String> = cases
        .iter()
        .filter_map(|c| {
            let (input, want) = (c["in"].as_str()?, c["out"].as_str()?);
            let got = texts(&prepare(input, UrlStyle::Domain)).join(" ");
            (got != want).then(|| format!("in:   {input:?}\nwant: {want:?}\ngot:  {got:?}"))
        })
        .collect();
    assert!(
        failures.is_empty(),
        "{} failed\n{}",
        failures.len(),
        failures.join("\n\n")
    );
}

#[test]
fn splits_every_chunk_case() {
    let cases = CASES["chunks"].as_array().expect("chunk cases");
    assert!(cases.len() >= 8);
    for c in cases {
        let input = c["in"].as_str().expect("in");
        let got: Vec<String> = prepare(input, UrlStyle::Domain)
            .into_iter()
            .map(|c| c.text)
            .collect();
        assert_eq!(got, strings(&c["out"]), "{input:?}");
    }
}

#[test]
fn chunks_map_back_to_their_source() {
    let src = CASES["spans"]["in"].as_str().expect("in");
    let got: Vec<Vec<String>> = prepare(src, UrlStyle::Domain)
        .into_iter()
        .map(|c| vec![c.text, utf16_slice(src, c.source)])
        .collect();
    let want: Vec<Vec<String>> = CASES["spans"]["out"]
        .as_array()
        .expect("out")
        .iter()
        .map(strings)
        .collect();
    assert_eq!(got, want);
}

#[test]
fn spans_count_utf16() {
    let src = "Built with ❤️ by us. Then $5.";
    let chunk = prepare(src, UrlStyle::Domain).pop().expect("a chunk");
    assert_eq!(utf16_slice(src, chunk.source), "Then $5.");
}

#[test]
fn skips_urls_when_asked() {
    assert_eq!(
        texts(&prepare("See https://example.com now.", UrlStyle::Skip)),
        ["See now."]
    );
}

#[test]
fn says_a_money_amount_and_highlights_the_source() {
    let src = "It cost $3.5M last year.";
    let chunks = prepare(src, UrlStyle::Domain);
    assert_eq!(
        texts(&chunks),
        ["It cost three point five million dollars last year."]
    );
    let words: Vec<String> = chunks[0]
        .words
        .iter()
        .map(|w| utf16_slice(src, *w))
        .collect();
    assert_eq!(&words[2..7], ["$3.5M"; 5]);
}

#[test]
fn words_map_back_to_their_source() {
    let src = "In 1969, Apollo 11 landed. It was July 20, 1969.";
    let got: Vec<Vec<String>> = prepare(src, UrlStyle::Domain)
        .iter()
        .map(|c| c.words.iter().map(|w| utf16_slice(src, *w)).collect())
        .collect();
    let want = [
        vec!["In", "1969", "1969,", "Apollo", "11", "landed."],
        vec![
            "It",
            "was",
            "July 20, 1969",
            "July 20, 1969",
            "July 20, 1969",
            "July 20, 1969.",
        ],
    ];
    assert_eq!(got, want);
    assert_eq!(
        texts(&prepare(src, UrlStyle::Domain)),
        [
            "In nineteen sixty-nine, Apollo eleven landed.",
            "It was July twentieth, nineteen sixty-nine."
        ]
    );
}

#[test]
fn every_word_has_a_source() {
    for src in inputs() {
        for c in prepare(&src, UrlStyle::Domain) {
            assert_eq!(
                c.words.len(),
                c.text.split_whitespace().count(),
                "{}",
                c.text
            );
            assert!(
                c.words.iter().all(|w| (c.source.start..=c.source.end).contains(&w.start) || w.start == w.end),
                "{}",
                c.text
            );
        }
    }
}

fn bursts(starts: &[f64], length: f64, total: f64) -> Vec<f32> {
    (0..(total * 24_000.0) as usize)
        .map(|i| {
            let t = i as f64 / 24_000.0;
            if starts.iter().any(|s| t >= *s && t < s + length) {
                (2.0 * std::f64::consts::PI * 220.0 * t).sin() as f32 * 0.5
            } else {
                0.0
            }
        })
        .collect()
}

#[test]
fn finds_words_at_the_starts_of_speech() {
    let truth = [0.2, 0.7, 1.2];
    let got = word_starts("one two three", &bursts(&truth, 0.35, 1.8), 24_000.0);
    assert_eq!(got.len(), 3);
    for (g, t) in got.iter().zip(truth) {
        assert!((g - t).abs() < 0.06, "{got:?}");
    }
}

#[test]
fn starts_silence_at_zero() {
    assert_eq!(
        word_starts("quiet words", &vec![0.0; 24_000], 24_000.0),
        [0.0, 0.0]
    );
    assert!(word_starts("", &[], 24_000.0).is_empty());
}
