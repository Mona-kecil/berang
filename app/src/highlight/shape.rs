//! Rectangles to line shapes, ported from `lineShape` in `mac/Sources/TextGrab/Geometry.swift`.

use berang_text::page::start::Rect;

/// The smallest rectangle that holds both.
pub fn union(a: Rect, b: Rect) -> Rect {
    let x = a.x.min(b.x);
    let y = a.y.min(b.y);
    Rect {
        x,
        y,
        width: (a.x + a.width).max(b.x + b.width) - x,
        height: (a.y + a.height).max(b.y + b.height) - y,
    }
}

/// The shape of text that starts at `first`, ends at `last`, and fills `bounds`, as a selection shows it: one rect
/// on a single line, else the first line from `first`, the full lines between, and the last line up to `last`.
/// Rects have their origin at the top left, y down.
pub fn line_shape(bounds: Rect, first: Rect, last: Rect) -> Vec<Rect> {
    let mid_last = last.y + last.height / 2.0;
    if mid_last <= first.y + first.height {
        return vec![union(first, last)];
    }
    let top = Rect {
        x: first.x,
        y: first.y,
        width: bounds.x + bounds.width - first.x,
        height: first.height,
    };
    let bottom = Rect {
        x: bounds.x,
        y: last.y,
        width: last.x + last.width - bounds.x,
        height: last.height,
    };
    let top_end = top.y + top.height;
    if bottom.y <= top_end {
        return vec![top, bottom];
    }
    let between = Rect {
        x: bounds.x,
        y: top_end,
        width: bounds.width,
        height: bottom.y - top_end,
    };
    vec![top, between, bottom]
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Lines 20 high from y 100, text from x 10 to x 410.
    fn line(n: u32, from: f64, to: f64) -> Rect {
        Rect {
            x: from,
            y: 100.0 + f64::from(n) * 20.0,
            width: to - from,
            height: 20.0,
        }
    }

    #[test]
    fn one_line_is_one_rect() {
        assert_eq!(
            line_shape(
                line(0, 50.0, 300.0),
                line(0, 50.0, 90.0),
                line(0, 250.0, 300.0)
            ),
            [line(0, 50.0, 300.0)]
        );
    }

    #[test]
    fn two_lines_run_to_the_edges() {
        let bounds = union(line(0, 10.0, 410.0), line(1, 10.0, 410.0));
        assert_eq!(
            line_shape(bounds, line(0, 200.0, 240.0), line(1, 60.0, 120.0)),
            [line(0, 200.0, 410.0), line(1, 10.0, 120.0)]
        );
    }

    #[test]
    fn lines_between_are_full() {
        let bounds = union(line(0, 10.0, 410.0), line(3, 10.0, 410.0));
        assert_eq!(
            line_shape(bounds, line(0, 200.0, 240.0), line(3, 60.0, 120.0)),
            [
                line(0, 200.0, 410.0),
                Rect {
                    x: 10.0,
                    y: 120.0,
                    width: 400.0,
                    height: 40.0
                },
                line(3, 10.0, 120.0)
            ]
        );
    }

    #[test]
    fn a_last_letter_mostly_on_the_first_line_stays_one_rect() {
        let last = Rect {
            y: 110.0,
            ..line(0, 250.0, 300.0)
        };
        let bounds = union(line(0, 10.0, 410.0), last);
        assert_eq!(
            line_shape(bounds, line(0, 200.0, 240.0), last),
            [union(line(0, 200.0, 240.0), last)]
        );
    }
}
