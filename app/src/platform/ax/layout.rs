//! Where the text of a page is drawn, asked of the app as it is needed. Mirrors `Geometry.swift`.
//!
//! Rects are in the platform's screen units with the origin at the top left of the main display, y down: points on
//! the Mac, physical pixels on Windows.

use std::ops::Range;

use berang_text::page::start::{BlockExtents, Rect};

use crate::highlight::shape::{line_shape, union};
use crate::highlight::{Marks, Spot};

/// An element that can say where its text is drawn.
pub trait Measure {
    /// Where the text at UTF-16 offsets `location..location + length` of the element's own text is drawn.
    fn bounds_for_range(&self, location: u32, length: u32) -> Option<Rect>;
    /// Where the element is drawn, text or not.
    fn frame(&self) -> Option<Rect>;
}

/// `start..end` (UTF-16 offsets in the block's text) shows the text of `element` from `offset` in its own text.
pub struct Run<M> {
    pub element: M,
    pub start: u32,
    pub end: u32,
    pub offset: u32,
}

impl<M: Measure> Run<M> {
    /// Where the part of the run at `part`, in block text offsets inside the run, is drawn.
    fn frame_of(&self, part: Range<u32>) -> Option<Rect> {
        self.element
            .bounds_for_range(self.offset + part.start - self.start, part.end - part.start)
    }

    /// Where this run's text is drawn, or the element's frame when the app can't say.
    fn frame(&self) -> Option<Rect> {
        self.frame_of(self.start..self.end)
            .or_else(|| self.element.frame())
    }
}

fn unite(rects: impl Iterator<Item = Rect>) -> Option<Rect> {
    rects.reduce(union)
}

/// The blocks of a page and the runs that show them.
pub struct Layout<M> {
    blocks: Vec<Vec<Run<M>>>,
}

impl<M: Measure> Layout<M> {
    pub fn new(blocks: Vec<Vec<Run<M>>>) -> Self {
        Self { blocks }
    }

    pub fn runs(&self, block: usize) -> &[Run<M>] {
        self.blocks.get(block).map_or(&[], Vec::as_slice)
    }

    /// Where each block's first run starts in its element's text, which is where a text area's lines start.
    pub fn first_offsets(&self) -> Vec<u32> {
        self.blocks
            .iter()
            .map(|runs| runs.first().map_or(0, |run| run.offset))
            .collect()
    }

    /// The first block with a run whose element `is`.
    pub fn block_of(&self, mut is: impl FnMut(&M) -> bool) -> Option<usize> {
        self.blocks
            .iter()
            .position(|runs| runs.iter().any(|run| is(&run.element)))
    }

    /// The union of the runs' frames.
    pub fn frame(&self, block: usize) -> Option<Rect> {
        unite(self.runs(block).iter().filter_map(Run::frame))
    }

    /// Where the text at `range`, in the block's UTF-16 offsets, is drawn: the union of its parts in each run.
    pub fn frame_of(&self, block: usize, range: Range<u32>) -> Option<Rect> {
        unite(self.runs(block).iter().filter_map(|run| {
            let (low, high) = (range.start.max(run.start), range.end.min(run.end));
            (low < high).then(|| run.frame_of(low..high)).flatten()
        }))
    }

    /// Where the sentence starts: its first letter.
    pub fn anchor(&self, block: usize, sentence: &Range<u32>) -> Option<Rect> {
        self.frame_of(block, sentence.start..sentence.start + 1)
    }

    /// The sentence as a selection shows it. `first` is [`Layout::anchor`].
    pub fn sentence(&self, block: usize, sentence: &Range<u32>, first: Option<Rect>) -> Vec<Rect> {
        let bounds = self.frame_of(block, sentence.clone());
        let last = self.frame_of(block, sentence.end.saturating_sub(1)..sentence.end);
        match (bounds, first, last) {
            (Some(bounds), Some(first), Some(last)) => line_shape(bounds, first, last),
            // Books gives no frames for parts of a paragraph, only the paragraph's.
            (bounds, ..) => bounds.or_else(|| self.frame(block)).into_iter().collect(),
        }
    }
}

/// From the first run's top to the last run's bottom: two lookups, where `frame` asks every run.
impl<M: Measure> BlockExtents for Layout<M> {
    fn extent(&self, block: u32) -> Option<Rect> {
        let runs = self.runs(block as usize);
        let first = runs.first()?.frame()?;
        Some(match runs.last().filter(|_| runs.len() > 1) {
            Some(last) => last.frame().map_or(first, |last| union(first, last)),
            None => first,
        })
    }
}

/// What was drawn last, so that each tick asks only where the sentence's first letter is.
struct Located {
    spot: Spot,
    /// Where the sentence's first letter was drawn; when it moves, the page or its window moved.
    anchor: Option<Rect>,
    marks: Option<Marks>,
}

/// Where the sentence and word being heard are on screen, asked again for each new word and then each tick while
/// it is heard. Each tick asks only where the sentence's first letter is; the rest is asked again when that moves,
/// as it does when the page scrolls or its window moves.
#[derive(Default)]
pub struct Tracker {
    last: Option<Located>,
}

impl Tracker {
    /// Forgets what was drawn, for a page that is gone or is out of sight.
    pub fn reset(&mut self) {
        self.last = None;
    }

    /// `viewport` says which part of the page is on screen, and is asked only when the sentence is asked again.
    /// None when the spot isn't known or can't be seen.
    pub fn locate<M: Measure>(
        &mut self,
        layout: &Layout<M>,
        spot: &Spot,
        viewport: impl FnOnce() -> Option<Rect>,
    ) -> Option<Marks> {
        let block = spot.block as usize;
        let sentence = spot.sentence.start..spot.sentence.end;
        let first = layout.anchor(block, &sentence);
        let previous = self
            .last
            .take()
            .filter(|last| last.anchor == first && same_sentence(&last.spot, spot));
        let marks = match previous {
            // Nothing marked is asked again, because the page may have come into view.
            Some(last) if last.spot.word == spot.word && last.marks.is_some() => last.marks,
            changed => {
                let word = spot
                    .word
                    .and_then(|word| layout.frame_of(block, word.start..word.end));
                match changed.and_then(|last| last.marks) {
                    // The sentence stayed where it was, and only the word moved on.
                    Some(marks) => Some(Marks { word, ..marks }),
                    None => viewport().map(|viewport| Marks {
                        viewport,
                        sentence: layout.sentence(block, &sentence, first),
                        word,
                    }),
                }
            }
        };
        self.last = Some(Located {
            spot: *spot,
            anchor: first,
            marks: marks.clone(),
        });
        marks
    }
}

fn same_sentence(a: &Spot, b: &Spot) -> bool {
    a.page == b.page && a.block == b.block && a.sentence == b.sentence
}

/// The part of `frame` inside `bounds`, or `frame` when the clip has no frame. None when they don't meet.
pub fn visible(frame: Option<Rect>, bounds: Option<Rect>) -> Option<Rect> {
    let (Some(frame), Some(bounds)) = (frame, bounds) else {
        return frame;
    };
    let (x, y) = (frame.x.max(bounds.x), frame.y.max(bounds.y));
    let right = (frame.x + frame.width).min(bounds.x + bounds.width);
    let bottom = (frame.y + frame.height).min(bounds.y + bounds.height);
    (right > x && bottom > y).then_some(Rect {
        x,
        y,
        width: right - x,
        height: bottom - y,
    })
}

#[cfg(test)]
mod tests {
    use std::rc::Rc;

    use berang_text::speakable::SourceSpan;

    use super::*;

    /// An element whose text is laid out on a grid of `COLUMNS` cells a line, 10 by 20 points each.
    #[derive(Clone)]
    struct Grid {
        origin: (f64, f64),
        /// Whether the app answers for ranges, or only for the whole element.
        ranges: bool,
        asked: Rc<std::cell::Cell<u32>>,
        length: u32,
    }

    const COLUMNS: u32 = 10;

    impl Grid {
        fn new(x: f64, y: f64, length: u32) -> Self {
            Self {
                origin: (x, y),
                ranges: true,
                asked: Rc::default(),
                length,
            }
        }

        fn cell(&self, offset: u32) -> Rect {
            Rect {
                x: self.origin.0 + f64::from(offset % COLUMNS) * 10.0,
                y: self.origin.1 + f64::from(offset / COLUMNS) * 20.0,
                width: 10.0,
                height: 20.0,
            }
        }
    }

    impl Measure for Grid {
        fn bounds_for_range(&self, location: u32, length: u32) -> Option<Rect> {
            self.asked.set(self.asked.get() + 1);
            if !self.ranges {
                return None;
            }
            let (first, last) = (self.cell(location), self.cell(location + length - 1));
            let rows = first.y != last.y;
            let (x, width) = if rows {
                (self.origin.0, f64::from(COLUMNS) * 10.0)
            } else {
                (first.x, last.x + 10.0 - first.x)
            };
            Some(Rect {
                x,
                width,
                height: last.y + 20.0 - first.y,
                ..first
            })
        }

        fn frame(&self) -> Option<Rect> {
            Some(Rect {
                x: self.origin.0,
                y: self.origin.1,
                width: f64::from(COLUMNS) * 10.0,
                height: f64::from(self.length.div_ceil(COLUMNS)) * 20.0,
            })
        }
    }

    fn run(element: Grid, start: u32, end: u32, offset: u32) -> Run<Grid> {
        Run {
            element,
            start,
            end,
            offset,
        }
    }

    fn one_run(length: u32) -> Layout<Grid> {
        Layout::new(vec![vec![run(
            Grid::new(100.0, 200.0, length),
            0,
            length,
            0,
        )]])
    }

    #[test]
    fn a_word_on_one_line_is_its_cells() {
        let layout = one_run(40);
        assert_eq!(
            layout.frame_of(0, 12..15),
            Some(Rect {
                x: 120.0,
                y: 220.0,
                width: 30.0,
                height: 20.0
            })
        );
    }

    #[test]
    fn a_run_offset_into_its_element_asks_for_that_part() {
        let element = Grid::new(0.0, 0.0, 40);
        // The block's text "abc def" shows the element's text from offset 20 on, split in two runs.
        let layout = Layout::new(vec![vec![
            run(element.clone(), 0, 4, 20),
            run(element, 4, 7, 30),
        ]]);
        let word = layout.frame_of(0, 4..7).unwrap();
        assert_eq!((word.x, word.y, word.width), (0.0, 60.0, 30.0));
        let across = layout.frame_of(0, 2..5).unwrap();
        assert_eq!(
            across,
            union(
                layout.frame_of(0, 2..4).unwrap(),
                layout.frame_of(0, 4..5).unwrap()
            )
        );
    }

    #[test]
    fn a_text_areas_lines_start_where_their_first_runs_do() {
        let element = Grid::new(0.0, 0.0, 90);
        let layout = Layout::new(vec![
            vec![run(element.clone(), 0, 30, 0)],
            vec![],
            vec![run(element.clone(), 0, 30, 31), run(element, 30, 40, 70)],
        ]);
        assert_eq!(layout.first_offsets(), [0, 0, 31]);
    }

    #[test]
    fn a_selected_element_is_found_in_the_block_that_shows_it() {
        let (first, second) = (Grid::new(0.0, 0.0, 10), Grid::new(0.0, 40.0, 10));
        let layout = Layout::new(vec![
            vec![run(first.clone(), 0, 10, 0)],
            vec![run(second.clone(), 0, 5, 0), run(first.clone(), 5, 10, 0)],
        ]);
        let is = |wanted: &Grid| {
            let wanted = wanted.asked.clone();
            move |element: &Grid| Rc::ptr_eq(&element.asked, &wanted)
        };
        assert_eq!(layout.block_of(is(&first)), Some(0));
        assert_eq!(layout.block_of(is(&second)), Some(1));
        assert_eq!(layout.block_of(is(&Grid::new(0.0, 0.0, 1))), None);
    }

    #[test]
    fn a_sentence_on_one_line_is_one_rect() {
        let layout = one_run(40);
        let sentence = 12..17;
        let first = layout.anchor(0, &sentence);
        assert_eq!(layout.sentence(0, &sentence, first).len(), 1);
    }

    #[test]
    fn a_sentence_over_three_lines_has_a_full_line_between() {
        let layout = one_run(60);
        let sentence = 8..42;
        let first = layout.anchor(0, &sentence);
        let shape = layout.sentence(0, &sentence, first);
        assert_eq!(shape.len(), 3);
        assert_eq!((shape[0].x, shape[0].width), (180.0, 20.0));
        assert_eq!(
            (shape[1].x, shape[1].width, shape[1].height),
            (100.0, 100.0, 60.0)
        );
        assert_eq!((shape[2].x, shape[2].width), (100.0, 20.0));
    }

    /// Books gives no frames for parts of a paragraph, only the paragraph's.
    #[test]
    fn an_app_that_frames_only_whole_elements_marks_the_block() {
        let mut element = Grid::new(100.0, 200.0, 40);
        element.ranges = false;
        let layout = Layout::new(vec![vec![run(element.clone(), 0, 40, 0)]]);
        let sentence = 5..15;
        let first = layout.anchor(0, &sentence);
        assert_eq!(first, None);
        assert_eq!(
            layout.sentence(0, &sentence, first),
            [element.frame().unwrap()]
        );
        assert_eq!(layout.frame_of(0, 5..8), None);
    }

    #[test]
    fn a_block_nowhere_has_no_shape() {
        let layout = Layout::<Grid>::new(vec![vec![]]);
        assert_eq!(layout.frame(0), None);
        assert_eq!(layout.sentence(0, &(0..4), None), []);
        assert_eq!(layout.extent(3), None);
    }

    #[test]
    fn a_blocks_extent_asks_only_its_first_and_last_runs() {
        let (a, b, c) = (
            Grid::new(0.0, 0.0, 10),
            Grid::new(0.0, 20.0, 10),
            Grid::new(0.0, 40.0, 10),
        );
        let layout = Layout::new(vec![vec![
            run(a.clone(), 0, 10, 0),
            run(b.clone(), 10, 20, 0),
            run(c.clone(), 20, 30, 0),
        ]]);
        assert_eq!(
            layout.extent(0),
            Some(Rect {
                x: 0.0,
                y: 0.0,
                width: 100.0,
                height: 60.0
            })
        );
        assert_eq!((a.asked.get(), b.asked.get(), c.asked.get()), (1, 0, 1));
    }

    fn spot(sentence: Range<u32>, word: Option<Range<u32>>) -> Spot {
        let span = |range: Range<u32>| SourceSpan {
            start: range.start,
            end: range.end,
        };
        Spot {
            page: 1,
            block: 0,
            sentence: span(sentence),
            word: word.map(span),
        }
    }

    const SCREEN: Rect = Rect {
        x: 0.0,
        y: 0.0,
        width: 800.0,
        height: 600.0,
    };

    #[test]
    fn a_tick_asks_only_where_the_sentence_starts() {
        let layout = one_run(60);
        let element = layout.runs(0)[0].element.clone();
        let mut tracker = Tracker::default();
        let heard = spot(8..42, Some(12..15));
        let first = tracker.locate(&layout, &heard, || Some(SCREEN)).unwrap();
        assert_eq!(first.sentence.len(), 3);
        element.asked.set(0);
        let again = tracker.locate(&layout, &heard, || unreachable!("the page didn't move"));
        assert_eq!(again, Some(first));
        assert_eq!(element.asked.get(), 1);
    }

    #[test]
    fn the_next_word_of_a_sentence_asks_only_for_the_word() {
        let layout = one_run(60);
        let mut tracker = Tracker::default();
        let before = tracker
            .locate(&layout, &spot(8..42, Some(12..15)), || Some(SCREEN))
            .unwrap();
        let after = tracker
            .locate(&layout, &spot(8..42, Some(16..19)), || {
                unreachable!("the sentence didn't move")
            })
            .unwrap();
        assert_eq!(after.sentence, before.sentence);
        assert_eq!(after.viewport, before.viewport);
        assert_ne!(after.word, before.word);
    }

    #[test]
    fn a_page_that_scrolls_moves_the_sentence_with_it() {
        let heard = spot(8..42, Some(12..15));
        let mut tracker = Tracker::default();
        let before = tracker
            .locate(&one_run(60), &heard, || Some(SCREEN))
            .unwrap();
        let scrolled = Layout::new(vec![vec![run(Grid::new(100.0, 150.0, 60), 0, 60, 0)]]);
        let after = tracker.locate(&scrolled, &heard, || Some(SCREEN)).unwrap();
        assert_eq!(after.word.unwrap().y, before.word.unwrap().y - 50.0);
        assert_eq!(after.sentence[0].y, before.sentence[0].y - 50.0);
    }

    #[test]
    fn a_sentence_off_screen_is_not_marked_until_it_is_seen() {
        let layout = one_run(60);
        let mut tracker = Tracker::default();
        assert_eq!(tracker.locate(&layout, &spot(8..42, None), || None), None);
        // The viewport is asked again, because nothing was marked.
        assert!(
            tracker
                .locate(&layout, &spot(8..42, None), || Some(SCREEN))
                .is_some()
        );
    }

    #[test]
    fn a_reset_asks_everything_again() {
        let layout = one_run(60);
        let mut tracker = Tracker::default();
        let heard = spot(8..42, Some(12..15));
        tracker.locate(&layout, &heard, || Some(SCREEN));
        tracker.reset();
        let mut asked = false;
        tracker.locate(&layout, &heard, || {
            asked = true;
            Some(SCREEN)
        });
        assert!(asked);
    }

    #[test]
    fn the_visible_part_of_a_page_is_where_frame_and_clip_meet() {
        let page = Rect {
            x: 0.0,
            y: -2000.0,
            width: 800.0,
            height: 5000.0,
        };
        let clip = Rect {
            x: 10.0,
            y: 100.0,
            width: 780.0,
            height: 600.0,
        };
        assert_eq!(visible(Some(page), Some(clip)), Some(clip));
        assert_eq!(visible(Some(page), None), Some(page));
        assert_eq!(visible(None, Some(clip)), None);
        let elsewhere = Rect { y: 5000.0, ..clip };
        assert_eq!(visible(Some(page), Some(elsewhere)), None);
    }
}
