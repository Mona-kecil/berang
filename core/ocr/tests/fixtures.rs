use std::path::Path;

use berang_ocr::Recognizer;
use berang_text::page::BlockKind;
use unicode_segmentation::UnicodeSegmentation as _;

// The assertions and image generators in OCRTests.swift provide the Vision reference.
const CANVAS: &str = "Meeting notes
The team met to plan the next release. We agreed to ship the reader first and the voice picker after it.
Budget: about forty percent of last quarter goes to testing devices, and the rest to the voice work.";

const OTTERS: &str = "Field Notes on Otters
Life in the Water
Otters are distinguished by their long, slim bodies, powerful webbed feet for swimming, and their dense fur, which keeps them warm and buoyant.
Some species are adapted to cold waters and need a high metabolic rate to stay warm. They eat fish, frogs, birds, and shellfish, depending on where they live and what the season";

#[test]
#[ignore = "downloads the published OCR models"]
fn reads_the_vision_fixtures_within_two_percent_word_error() {
    let root = tempfile::tempdir().unwrap();
    berang_voice::ocr::install(root.path(), |_| true).unwrap();
    let recognizer = Recognizer::load(&berang_voice::ocr::models(root.path())).unwrap();
    let fixtures =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../mac/Tests/TextGrabTests/Pages/fixtures");
    for (file, expected) in [("canvas.png", CANVAS), ("otters.png", OTTERS)] {
        let paragraphs = recognizer.open(&fixtures.join(file)).unwrap();
        let actual = paragraphs
            .iter()
            .map(|paragraph| paragraph.text.as_str())
            .collect::<Vec<_>>()
            .join("\n");
        let expected = expected.unicode_words().collect::<Vec<_>>();
        let words = actual.unicode_words().collect::<Vec<_>>();
        let errors = word_edits(&expected, &words);
        let rate = 100.0 * errors as f64 / expected.len() as f64;
        println!("{file}: {rate:.2}% ({errors}/{} words)", expected.len());
        assert!(rate <= 2.0, "{file} gave:\n{actual}");
        assert_eq!(
            paragraphs
                .iter()
                .filter(|p| p.kind == BlockKind::Text)
                .count(),
            2,
            "{file} gave:\n{actual}"
        );
    }
}

fn word_edits(expected: &[&str], actual: &[&str]) -> usize {
    let mut previous = (0..=actual.len()).collect::<Vec<_>>();
    let mut next = previous.clone();
    for (i, reference) in expected.iter().enumerate() {
        next[0] = i + 1;
        for (j, word) in actual.iter().enumerate() {
            let substitute = usize::from(!reference.eq_ignore_ascii_case(word));
            next[j + 1] = (previous[j] + substitute)
                .min(previous[j + 1] + 1)
                .min(next[j] + 1);
        }
        std::mem::swap(&mut previous, &mut next);
    }
    previous[actual.len()]
}
