//! Where to start reading a page: the selected text, a click that is still on screen, or the top of the screen.

/// Where the user is on the page: text they selected, or a caret left by a click.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Selection {
    Range { block: u32 },
    Caret { block: u32 },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum StartPoint {
    Selection,
    Click,
    Screen,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Start {
    pub block: u32,
    pub point: StartPoint,
}

/// A rectangle on screen, with the origin at the top left and y down.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rect {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

impl Rect {
    fn max_y(&self) -> f64 {
        self.y + self.height
    }

    fn intersects(&self, other: &Rect) -> bool {
        self.x < other.x + other.width
            && other.x < self.x + self.width
            && self.y < other.max_y()
            && other.y < self.max_y()
    }
}

/// UTF-16 offsets in a text area's text: `location` and `length`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TextRange {
    pub location: u32,
    pub length: u32,
}

/// Where the blocks of a page are on screen. Asking costs a round trip to the app, so it is asked as little as it can be.
pub trait BlockExtents {
    /// From the block's first run's top to its last run's bottom.
    fn extent(&self, block: u32) -> Option<Rect>;
}

/// The block to start reading at: the selected text, the clicked block if it is still on screen, or else the first
/// block on screen.
fn choose(
    selection: Option<Selection>,
    first_visible: impl FnOnce() -> usize,
    is_visible: impl FnOnce(usize) -> bool,
) -> (usize, StartPoint) {
    match selection {
        Some(Selection::Range { block }) => (block as usize, StartPoint::Selection),
        Some(Selection::Caret { block }) if is_visible(block as usize) => {
            (block as usize, StartPoint::Click)
        }
        _ => (first_visible(), StartPoint::Screen),
    }
}

/// The first index in `0..count` for which `is_above` is false. `is_above` holds for a prefix of the indices, as it
/// does for blocks in reading order above the top of the screen.
pub fn first_index(count: usize, is_above: impl Fn(usize) -> bool) -> usize {
    let (mut low, mut high) = (0, count);
    while low < high {
        let mid = (low + high) / 2;
        if is_above(mid) {
            low = mid + 1;
        } else {
            high = mid;
        }
    }
    low
}

/// Past the last block, as when the user is in the References, reading starts over.
fn within(count: usize, (block, point): (usize, StartPoint)) -> Start {
    if block < count {
        Start {
            block: block as u32,
            point,
        }
    } else {
        Start {
            block: 0,
            point: StartPoint::Screen,
        }
    }
}

/// Where to start reading `count` blocks of a web page or a PDF, shown on `screen`.
pub fn web_start(
    count: u32,
    screen: Rect,
    selection: Option<Selection>,
    extents: &dyn BlockExtents,
) -> Start {
    let count = count as usize;
    // A block that only peeks in at the top, like the last line of a paragraph, counts as above the screen.
    let is_above = |i: usize| {
        extents
            .extent(i as u32)
            .is_none_or(|e| e.max_y() <= screen.y + (e.height / 2.0).min(24.0))
    };
    let start = choose(
        selection,
        || first_index(count, is_above),
        |block| {
            extents
                .extent(block as u32)
                .is_some_and(|e| e.intersects(&screen))
        },
    );
    within(count, start)
}

/// The line of a text area that holds `location`. Each block is a line, and `line_offsets` has where each starts.
pub fn text_area_line(line_offsets: &[u32], location: u32) -> u32 {
    first_index(line_offsets.len(), |i| line_offsets[i] <= location).saturating_sub(1) as u32
}

/// Where to start reading a text area, whose lines are its blocks. `visible` is the text on screen, and `selected`
/// the selection or the caret.
pub fn text_area_start(
    line_offsets: &[u32],
    visible: Option<TextRange>,
    selected: Option<TextRange>,
) -> Start {
    let line = |offset: u32| text_area_line(line_offsets, offset);
    // A caret at the very start is where a document opens, not a click.
    let selection = selected.and_then(|s| {
        if s.length > 0 {
            Some(Selection::Range {
                block: line(s.location),
            })
        } else if s.location > 0 {
            Some(Selection::Caret {
                block: line(s.location),
            })
        } else {
            None
        }
    });
    let start = choose(
        selection,
        || {
            visible.map_or(0, |v| {
                first_index(line_offsets.len(), |i| line_offsets[i] < v.location)
            })
        },
        |_| match (visible, selected) {
            (Some(v), Some(s)) => s.location >= v.location && s.location <= v.location + v.length,
            _ => true,
        },
    );
    within(line_offsets.len(), start)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn starts_at_the_selected_text() {
        assert_eq!(
            choose(Some(Selection::Range { block: 7 }), || 3, |_| false),
            (7, StartPoint::Selection)
        );
    }

    #[test]
    fn starts_at_a_click_on_screen() {
        assert_eq!(
            choose(Some(Selection::Caret { block: 5 }), || 3, |b| b == 5),
            (5, StartPoint::Click)
        );
    }

    #[test]
    fn ignores_a_click_scrolled_off_screen() {
        assert_eq!(
            choose(Some(Selection::Caret { block: 1 }), || 3, |b| b >= 3),
            (3, StartPoint::Screen)
        );
    }

    #[test]
    fn starts_at_the_top_of_the_screen_without_a_selection() {
        assert_eq!(choose(None, || 3, |_| true), (3, StartPoint::Screen));
    }

    #[test]
    fn finds_the_first_block_below_the_top() {
        for top in [0, 1, 5, 9, 10] {
            assert_eq!(first_index(10, |i| i < top), top);
        }
    }

    struct Column(Vec<Rect>);

    impl BlockExtents for Column {
        fn extent(&self, block: u32) -> Option<Rect> {
            self.0.get(block as usize).copied()
        }
    }

    fn column() -> Column {
        Column(
            (0..10)
                .map(|i| Rect {
                    x: 0.0,
                    y: i as f64 * 50.0,
                    width: 400.0,
                    height: 40.0,
                })
                .collect(),
        )
    }

    #[test]
    fn a_block_that_peeks_in_at_the_top_counts_as_above() {
        let screen = Rect {
            x: 0.0,
            y: 205.0,
            width: 400.0,
            height: 300.0,
        };
        assert_eq!(
            web_start(10, screen, None, &column()),
            Start {
                block: 4,
                point: StartPoint::Screen
            }
        );
        let peeking = Rect { y: 230.0, ..screen };
        assert_eq!(web_start(10, peeking, None, &column()).block, 5);
    }

    #[test]
    fn a_page_scrolled_past_its_last_block_starts_over() {
        let screen = Rect {
            x: 0.0,
            y: 5000.0,
            width: 400.0,
            height: 300.0,
        };
        assert_eq!(
            web_start(10, screen, None, &column()),
            Start {
                block: 0,
                point: StartPoint::Screen
            }
        );
    }

    #[test]
    fn a_text_area_starts_at_its_selection_or_its_visible_lines() {
        let lines = [0, 10, 25, 40];
        let none = TextRange {
            location: 0,
            length: 0,
        };
        assert_eq!(
            text_area_start(&lines, None, Some(none)).point,
            StartPoint::Screen
        );
        let selected = TextRange {
            location: 27,
            length: 4,
        };
        assert_eq!(
            text_area_start(&lines, None, Some(selected)),
            Start {
                block: 2,
                point: StartPoint::Selection
            }
        );
        let visible = TextRange {
            location: 12,
            length: 20,
        };
        assert_eq!(
            text_area_start(&lines, Some(visible), None),
            Start {
                block: 2,
                point: StartPoint::Screen
            }
        );
        let caret = TextRange {
            location: 12,
            length: 0,
        };
        assert_eq!(
            text_area_start(&lines, Some(visible), Some(caret)),
            Start {
                block: 1,
                point: StartPoint::Click
            }
        );
        let hidden = TextRange {
            location: 40,
            length: 0,
        };
        assert_eq!(
            text_area_start(&lines, Some(visible), Some(hidden)).point,
            StartPoint::Screen
        );
    }
}
