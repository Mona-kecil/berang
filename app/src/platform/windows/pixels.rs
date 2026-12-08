//! Where text is on a Windows screen, in physical pixels. UI Automation reports the process's physical pixels,
//! with the origin at the top left of the virtual screen, which is where the highlight's window is placed too.
//! Each window has its scale, from the display it is mostly on, so the highlight turns pixels into its own points
//! only when it draws (`highlight::Marks::in_points`).

use berang_text::page::start::Rect;

use crate::highlight::shape::union;

/// The lines of text a range covers, from `GetBoundingRectangles`: `left, top, width, height` for each line.
/// A line with no area, or one UI Automation couldn't place, is left out.
pub fn lines(values: &[f64]) -> Vec<Rect> {
    values
        .as_chunks::<4>()
        .0
        .iter()
        .filter_map(|&[x, y, width, height]| {
            ([x, y, width, height].iter().all(|value| value.is_finite())
                && width > 0.0
                && height > 0.0)
                .then_some(Rect {
                    x,
                    y,
                    width,
                    height,
                })
        })
        .collect()
}

/// The smallest rectangle around every line of the range.
pub fn bounds(values: &[f64]) -> Option<Rect> {
    lines(values).into_iter().reduce(union)
}

/// A window's place on the screen, in whole physical pixels.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Pixels {
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
}

/// The window that covers `viewport`. Each edge goes out to the pixel it falls in, so no part of the page is left
/// uncovered, and the window is at least one pixel.
pub fn window_pixels(viewport: Rect) -> Pixels {
    let (left, top) = (viewport.x.floor(), viewport.y.floor());
    let (right, bottom) = (
        (viewport.x + viewport.width).ceil(),
        (viewport.y + viewport.height).ceil(),
    );
    Pixels {
        x: left as i32,
        y: top as i32,
        width: ((right - left) as i32).max(1),
        height: ((bottom - top) as i32).max(1),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rect(x: f64, y: f64, width: f64, height: f64) -> Rect {
        Rect {
            x,
            y,
            width,
            height,
        }
    }

    #[test]
    fn a_range_on_two_lines_is_two_rectangles() {
        let values = [100.0, 200.0, 300.0, 20.0, 40.0, 220.0, 60.0, 20.0];
        assert_eq!(
            lines(&values),
            [
                rect(100.0, 200.0, 300.0, 20.0),
                rect(40.0, 220.0, 60.0, 20.0)
            ]
        );
        assert_eq!(bounds(&values), Some(rect(40.0, 200.0, 360.0, 40.0)));
    }

    #[test]
    fn a_range_nowhere_has_no_bounds() {
        assert_eq!(bounds(&[]), None);
        // A range scrolled out of view has no area, or none UI Automation could place.
        assert_eq!(bounds(&[10.0, 10.0, 0.0, 0.0]), None);
        assert_eq!(bounds(&[10.0, 10.0, -5.0, 20.0]), None);
        assert_eq!(bounds(&[f64::NAN, 10.0, 5.0, 20.0]), None);
        assert_eq!(bounds(&[f64::INFINITY, 10.0, 5.0, 20.0]), None);
    }

    #[test]
    fn a_trailing_part_of_a_rectangle_is_ignored() {
        let values = [10.0, 20.0, 30.0, 40.0, 1.0, 2.0];
        assert_eq!(lines(&values), [rect(10.0, 20.0, 30.0, 40.0)]);
    }

    #[test]
    fn a_blank_line_between_lines_doesnt_stretch_the_bounds() {
        let values = [10.0, 20.0, 30.0, 40.0, 5000.0, 5000.0, 0.0, 0.0];
        assert_eq!(bounds(&values), Some(rect(10.0, 20.0, 30.0, 40.0)));
    }

    #[test]
    fn the_window_covers_every_pixel_the_viewport_touches() {
        assert_eq!(
            window_pixels(rect(100.4, 50.6, 800.0, 600.0)),
            Pixels {
                x: 100,
                y: 50,
                width: 801,
                height: 601
            }
        );
        assert_eq!(
            window_pixels(rect(10.0, 20.0, 300.0, 200.0)),
            Pixels {
                x: 10,
                y: 20,
                width: 300,
                height: 200
            }
        );
    }

    #[test]
    fn a_display_left_of_the_main_one_has_negative_pixels() {
        assert_eq!(
            window_pixels(rect(-1920.0, 10.0, 1920.0, 1080.0)),
            Pixels {
                x: -1920,
                y: 10,
                width: 1920,
                height: 1080
            }
        );
    }

    #[test]
    fn the_window_is_never_empty() {
        let tiny = window_pixels(rect(5.0, 5.0, 0.0, 0.0));
        assert_eq!((tiny.width, tiny.height), (1, 1));
    }
}
