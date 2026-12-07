//! A debug-only stand-in for another app's text, so the overlay can be tried before the Mac adapters (M1) can
//! say where a word is. `--test-highlight` lays every block out as a grid of fixed cells in a fixed viewport: a
//! block's offset `n` is column `n % COLUMNS` of row `n / COLUMNS`, in one of `BANDS` bands, one per block in turn.

use std::sync::atomic::{AtomicBool, Ordering};

use berang_text::page::start::Rect;
use berang_text::speakable::SourceSpan;

use super::shape::{line_shape, union};
use super::{Marks, Spot};

static ON: AtomicBool = AtomicBool::new(false);

const VIEWPORT: Rect = Rect {
    x: 160.0,
    y: 160.0,
    width: COLUMNS as f64 * CELL.0,
    height: BANDS as f64 * ROWS as f64 * CELL.1,
};
const CELL: (f64, f64) = (9.0, 18.0);
const COLUMNS: u32 = 64;
const ROWS: u32 = 8;
const BANDS: u32 = 3;

/// Eight paragraphs, over 500 words together and each short enough for a band.
pub fn sample() -> String {
    const SENTENCES: [&str; 6] = [
        "The harbor was quiet before the first boats went out.",
        "A thin line of light crossed the water, and the gulls began to circle.",
        "Nobody on the pier spoke for a while, because the morning asked for silence.",
        "Then a bell rang twice, and the whole town woke up at once.",
        "Fishermen carried their nets down the stairs, laughing about last night's storm.",
        "By noon the market was loud, and the harbor was only a memory of itself.",
    ];
    (0..8)
        .map(|block| {
            (0..5)
                .map(|i| SENTENCES[(block + i * 2) % SENTENCES.len()])
                .collect::<Vec<_>>()
                .join(" ")
        })
        .collect::<Vec<_>>()
        .join("\n\n")
}

pub fn enable() {
    ON.store(true, Ordering::Relaxed);
}

pub fn marks(spot: &Spot) -> Option<Marks> {
    ON.load(Ordering::Relaxed).then(|| layout(spot))
}

fn layout(spot: &Spot) -> Marks {
    let band = spot.block % BANDS;
    let cell = |offset: u32| {
        let at = offset.min(COLUMNS * ROWS - 1);
        let (row, column) = (at / COLUMNS, at % COLUMNS);
        Rect {
            x: VIEWPORT.x + f64::from(column) * CELL.0,
            y: VIEWPORT.y + f64::from(band * ROWS + row) * CELL.1,
            width: CELL.0,
            height: CELL.1,
        }
    };
    let span = |span: SourceSpan| {
        let (first, last) = (
            cell(span.start),
            cell(span.end.saturating_sub(1).max(span.start)),
        );
        let rows = (span.start.min(COLUMNS * ROWS - 1) / COLUMNS)
            ..=(span
                .end
                .saturating_sub(1)
                .max(span.start)
                .min(COLUMNS * ROWS - 1)
                / COLUMNS);
        let bounds = if rows.start() == rows.end() {
            union(first, last)
        } else {
            Rect {
                x: VIEWPORT.x,
                width: VIEWPORT.width,
                ..union(first, last)
            }
        };
        (bounds, first, last)
    };
    let (bounds, first, last) = span(spot.sentence);
    let word = spot.word.map(|word| {
        let (_, first, last) = span(word);
        // A word that wraps shows on its first line.
        if first.y == last.y {
            union(first, last)
        } else {
            first
        }
    });
    Marks {
        viewport: VIEWPORT,
        sentence: line_shape(bounds, first, last),
        word,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn spot(block: u32, sentence: (u32, u32), word: (u32, u32)) -> Spot {
        Spot {
            block,
            sentence: SourceSpan {
                start: sentence.0,
                end: sentence.1,
            },
            word: Some(SourceSpan {
                start: word.0,
                end: word.1,
            }),
        }
    }

    #[test]
    fn a_sentence_on_one_row_is_one_rect_around_its_word() {
        let marks = layout(&spot(0, (3, 20), (8, 13)));
        assert_eq!(marks.sentence.len(), 1);
        let word = marks.word.unwrap();
        assert_eq!(word.x, VIEWPORT.x + 8.0 * CELL.0);
        assert_eq!(word.width, 5.0 * CELL.0);
        assert!(marks.sentence[0].x <= word.x);
        assert!(marks.sentence[0].x + marks.sentence[0].width >= word.x + word.width);
    }

    #[test]
    fn a_sentence_over_three_rows_has_a_full_row_between() {
        let marks = layout(&spot(1, (60, 140), (130, 135)));
        assert_eq!(marks.sentence.len(), 3);
        assert_eq!(marks.sentence[1].width, VIEWPORT.width);
        assert_eq!(
            marks.sentence[1].y,
            VIEWPORT.y + f64::from(ROWS + 1) * CELL.1
        );
    }

    #[test]
    fn the_sample_is_long_and_each_paragraph_fits_a_band() {
        let text = sample();
        let paragraphs: Vec<_> = text.split("\n\n").collect();
        assert_eq!(paragraphs.len(), 8);
        assert!(
            paragraphs
                .iter()
                .all(|p| p.encode_utf16().count() <= (COLUMNS * ROWS) as usize)
        );
        assert!(text.split_whitespace().count() >= 500);
    }

    #[test]
    fn each_block_has_its_own_band() {
        let a = layout(&spot(0, (0, 5), (0, 5))).sentence[0];
        let b = layout(&spot(1, (0, 5), (0, 5))).sentence[0];
        assert_eq!(b.y - a.y, f64::from(ROWS) * CELL.1);
    }
}
