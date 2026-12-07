//! Draws the sentence and the word from screen rectangles. Shared by every platform's overlay window.

use berang_text::page::start::Rect;
use gpui::{Context, IntoElement, ParentElement as _, Render, Rgba, Styled as _, Window, div, px};

/// What to draw: the part of the page on screen, the shape of the sentence, and the word. Rects are in
/// screen points with the origin at the top left, y down.
#[derive(Clone, Debug, PartialEq)]
pub struct Marks {
    pub viewport: Rect,
    pub sentence: Vec<Rect>,
    pub word: Option<Rect>,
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
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let mut view = div().relative().size_full();
        if let Some(marks) = &self.marks {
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
