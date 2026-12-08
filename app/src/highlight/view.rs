//! Draws the sentence and the word from screen rectangles. Shared by every platform's overlay window.

use berang_text::page::start::Rect;
use gpui::{Context, IntoElement, ParentElement as _, Render, Rgba, Styled as _, Window, div, px};

/// What to draw: the part of the page on screen, the shape of the sentence, and the word. Rects are in
/// the platform's screen units, with the origin at the top left, y down: points on the Mac, physical pixels on
/// Windows, where each window can have its own scale.
#[derive(Clone, Debug, PartialEq)]
pub struct Marks {
    pub viewport: Rect,
    pub sentence: Vec<Rect>,
    pub word: Option<Rect>,
}

fn scaled(rect: Rect, unit: f64) -> Rect {
    Rect {
        x: rect.x / unit,
        y: rect.y / unit,
        width: rect.width / unit,
        height: rect.height / unit,
    }
}

impl Marks {
    /// The marks in the window's points, where `unit` is the screen units in one point.
    fn in_points(&self, unit: f64) -> Marks {
        Marks {
            viewport: scaled(self.viewport, unit),
            sentence: self
                .sentence
                .iter()
                .map(|rect| scaled(*rect, unit))
                .collect(),
            word: self.word.map(|rect| scaled(rect, unit)),
        }
    }
}

/// The overlay window's only view. It sets the marks and the window shows or hides itself to match, so a change
/// takes effect on the next frame, with no animation.
#[derive(Default)]
pub struct Overlay {
    marks: Option<Marks>,
    shown: bool,
}

impl Overlay {
    pub fn set(&mut self, marks: Option<Marks>, window: &Window, cx: &mut Context<Self>) {
        match &marks {
            Some(next) => {
                let moved = self.marks.as_ref().map(|marks| marks.viewport) != Some(next.viewport);
                if moved || !self.shown {
                    super::native::place(window, next.viewport, cx);
                    self.shown = true;
                }
            }
            None if self.shown => {
                super::native::hide(window, cx);
                self.shown = false;
            }
            None => {}
        }
        if self.marks != marks {
            self.marks = marks;
            cx.notify();
        }
    }
}

/// The sentence is wider than its text by 2 points on each side; the word also by 1 above and below.
fn grow(rect: Rect, dx: f64, dy: f64) -> Rect {
    Rect {
        x: rect.x - dx,
        y: rect.y - dy,
        width: rect.width + 2.0 * dx,
        height: rect.height + 2.0 * dy,
    }
}

fn mark(rect: Rect, viewport: Rect, color: Rgba, radius: f32) -> impl IntoElement {
    div()
        .absolute()
        .left(px((rect.x - viewport.x) as f32))
        .top(px((rect.y - viewport.y) as f32))
        .w(px(rect.width as f32))
        .h(px(rect.height as f32))
        .rounded(px(radius))
        .bg(color)
}

impl Render for Overlay {
    fn render(&mut self, window: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let mut view = div().relative().size_full();
        let unit = super::native::unit(window);
        if let Some(marks) = self.marks.as_ref().map(|marks| marks.in_points(unit)) {
            let accent = super::accent();
            for rect in &marks.sentence {
                view = view.child(mark(
                    grow(*rect, 2.0, 0.0),
                    marks.viewport,
                    Rgba { a: 0.14, ..accent },
                    0.0,
                ));
            }
            if let Some(word) = marks.word {
                view = view.child(mark(
                    grow(word, 2.0, 1.0),
                    marks.viewport,
                    Rgba { a: 0.35, ..accent },
                    4.0,
                ));
            }
        }
        view
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn marks_in_physical_pixels_are_drawn_in_the_windows_points() {
        let rect = |x: f64, y: f64, width: f64, height: f64| Rect {
            x,
            y,
            width,
            height,
        };
        let marks = Marks {
            viewport: rect(300.0, 150.0, 1500.0, 900.0),
            sentence: vec![rect(450.0, 300.0, 600.0, 45.0)],
            word: Some(rect(600.0, 300.0, 150.0, 45.0)),
        };
        let points = marks.in_points(1.5);
        assert_eq!(points.viewport, rect(200.0, 100.0, 1000.0, 600.0));
        assert_eq!(points.sentence, [rect(300.0, 200.0, 400.0, 30.0)]);
        assert_eq!(points.word, Some(rect(400.0, 200.0, 100.0, 30.0)));
        assert_eq!(marks.in_points(1.0), marks);
    }

    #[test]
    fn the_word_is_a_little_larger_than_its_text() {
        let word = Rect {
            x: 10.0,
            y: 20.0,
            width: 30.0,
            height: 16.0,
        };
        assert_eq!(
            grow(word, 2.0, 1.0),
            Rect {
                x: 8.0,
                y: 19.0,
                width: 34.0,
                height: 18.0
            }
        );
    }
}
