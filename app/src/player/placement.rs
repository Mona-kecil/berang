//! Native window geometry for the Place and PlaceMemory models.
// Screens and docking drive the macOS and Windows desktops; Linux places the player through the compositor.
#![cfg_attr(not(any(target_os = "macos", target_os = "windows")), allow(dead_code))]

use std::collections::BTreeMap;

use gpui::{Bounds, DisplayId, Pixels, Point, Size, point, px, size};
use serde::{Deserialize, Serialize};

use super::{COLLAPSED, MARGIN};

#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "lowercase")]
pub(super) enum Side {
    Left,
    #[default]
    Right,
}

#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Serialize)]
struct Spot {
    side: Side,
    top: f32,
}

#[derive(Default, Deserialize, Serialize)]
pub(crate) struct Memory {
    preferred: Option<String>,
    spots: BTreeMap<String, Spot>,
}

/// Bounds and usable room in the native desktop's coordinates. Scale converts GPUI points
/// to those coordinates (one on macOS, the monitor's DPI scale on Windows).
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Screen {
    pub id: DisplayId,
    pub key: String,
    pub frame: Bounds<Pixels>,
    pub room: Bounds<Pixels>,
    pub scale: f32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Dock<'a> {
    pub screen: &'a Screen,
    spot: Spot,
}

impl Memory {
    #[cfg(target_os = "macos")]
    pub(crate) fn is_empty(&self) -> bool {
        self.preferred.is_none() && self.spots.is_empty()
    }

    /// A place the Swift app saved, as the first thing the player remembers (PlaceMemory.tla, Drag). `top` is how far
    /// down the display's usable room the player sits, from 0 to 1.
    #[cfg(target_os = "macos")]
    pub(crate) fn remember_swift_spot(&mut self, display: &str, left: bool, top: f64) {
        let key = display.to_lowercase();
        self.spots.insert(
            key.clone(),
            Spot {
                side: if left { Side::Left } else { Side::Right },
                top: (top as f32).clamp(0.0, 1.0),
            },
        );
        self.preferred = Some(key);
    }

    /// PlaceMemory.tla, Show, Plug and Unplug. Looking up a fallback never saves it.
    pub(super) fn dock<'a>(&self, screens: &'a [Screen]) -> Option<Dock<'a>> {
        if let Some(id) = &self.preferred
            && let Some(screen) = screens.iter().find(|screen| &screen.key == id)
            && let Some(&spot) = self.spots.get(id)
        {
            return Some(Dock { screen, spot });
        }
        let screen = screens.first()?;
        let bar_height = (COLLAPSED.height - px(2.0 * MARGIN)) * screen.scale;
        Some(Dock {
            screen,
            spot: Spot {
                side: Side::Right,
                top: ((screen.room.size.height - bar_height) / 2.0 / screen.room.size.height)
                    .max(0.0),
            },
        })
    }

    /// PlaceMemory.tla, Drag. Commit only on release after a deliberate drag.
    pub(super) fn drop_at(&mut self, screen: &Screen, frame: Bounds<Pixels>, projected_x: Pixels) {
        let side = if projected_x < screen.room.center().x {
            Side::Left
        } else {
            Side::Right
        };
        let top = (frame.origin.y + px(MARGIN * screen.scale) - screen.room.origin.y)
            / screen.room.size.height;
        self.preferred = Some(screen.key.clone());
        self.spots.insert(
            screen.key.clone(),
            Spot {
                side,
                top: top.clamp(0.0, 1.0),
            },
        );
    }
}

impl Dock<'_> {
    pub(super) fn side(self) -> Side {
        self.spot.side
    }

    pub(super) fn frame(self, content: Size<Pixels>) -> Bounds<Pixels> {
        let room = self.screen.room;
        let margin = px(MARGIN * self.screen.scale);
        let width = content.width * self.screen.scale;
        let height = content.height * self.screen.scale;
        let x = match self.spot.side {
            Side::Left => room.left() - margin,
            Side::Right => room.right() + margin - width,
        };
        let min_y = room.top() - margin;
        let max_y = (room.bottom() + margin - height).max(min_y);
        let y = (min_y + room.size.height * self.spot.top).clamp(min_y, max_y);
        Bounds::new(point(x, y), size(width, height))
    }
}

pub(super) fn for_drop(
    screens: &[Screen],
    center: Point<Pixels>,
    pointer: Point<Pixels>,
) -> Option<&Screen> {
    screens
        .iter()
        .find(|screen| screen.frame.contains(&center))
        .or_else(|| {
            screens
                .iter()
                .find(|screen| screen.frame.contains(&pointer))
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn screen(key: &str, x: f32, y: f32) -> Screen {
        let frame = Bounds::new(point(px(x), px(y)), size(px(1000.0), px(700.0)));
        Screen {
            id: DisplayId::new(1),
            key: key.into(),
            frame,
            room: frame,
            scale: 1.0,
        }
    }

    #[test]
    fn unplug_falls_back_and_reconnect_restores_even_after_restart() {
        let laptop = screen("laptop", 0.0, 0.0);
        let external = screen("external", -1000.0, 100.0);
        let screens = [laptop, external.clone()];
        let mut memory = Memory::default();
        let frame = Bounds::new(point(px(-900.0), px(180.0)), COLLAPSED);
        memory.drop_at(&external, frame, frame.center().x);
        let original = memory.dock(&screens).unwrap();
        assert_eq!(original.side(), Side::Left);
        let saved_frame = original.frame(COLLAPSED);

        let saved = serde_json::to_string(&memory).unwrap();
        let fallback = memory.dock(&screens[..1]).unwrap();
        assert_eq!(fallback.screen.key, "laptop");
        assert_eq!(fallback.side(), Side::Right);
        assert_eq!(serde_json::to_string(&memory).unwrap(), saved);

        let reopened: Memory = serde_json::from_str(&saved).unwrap();
        assert_eq!(
            reopened.dock(&screens).unwrap().frame(COLLAPSED),
            saved_frame
        );
        let rearranged = [screens[0].clone(), screen("external", 1000.0, -100.0)];
        let relocated = reopened.dock(&rearranged).unwrap().frame(COLLAPSED);
        assert_eq!(
            relocated.origin,
            saved_frame.origin + point(px(2000.0), px(-200.0))
        );
    }

    #[test]
    fn a_later_drop_keeps_the_other_spot_and_resizing_keeps_the_edge() {
        let screens = [screen("laptop", 0.0, 0.0), screen("external", 1000.0, 0.0)];
        let mut memory = Memory::default();
        memory.drop_at(
            &screens[0],
            Bounds::new(point(px(30.0), px(600.0)), COLLAPSED),
            px(100.0),
        );
        let laptop_spot = memory.spots["laptop"];
        memory.drop_at(
            &screens[1],
            Bounds::new(point(px(1750.0), px(600.0)), COLLAPSED),
            px(1900.0),
        );
        assert_eq!(memory.spots["laptop"], laptop_spot);
        let dock = memory.dock(&screens).unwrap();
        let expanded = dock.frame(size(px(314.0), px(220.0)));
        assert_eq!(dock.screen.key, "external");
        assert_eq!(expanded.right(), screens[1].room.right() + px(MARGIN));
        assert_eq!(expanded.bottom(), screens[1].room.bottom() + px(MARGIN));
    }
}
