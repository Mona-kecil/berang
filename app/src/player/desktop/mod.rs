#[cfg(target_os = "macos")]
mod macos;
#[cfg(target_os = "windows")]
mod windows;

#[cfg(target_os = "macos")]
use macos as native;
#[cfg(target_os = "windows")]
use windows as native;

use std::time::{Duration, Instant};

use gpui::{
    App, Bounds, Context, Pixels, Point, Size, SpringConfig, SpringState, Task, Window, point, px,
};

use super::placement::{Memory, Screen, Side, for_drop};
use super::{COLLAPSED, Player};
use crate::{Shell, tips::Tip};

pub(super) use native::reduce_motion;

const SNAP: SpringConfig = SpringConfig::new(1600.0, 80.0, 1.0);
const DRAG_THRESHOLD: Pixels = px(4.0);

pub(super) struct Desktop {
    screens: Vec<Screen>,
    side: Side,
    content: Size<Pixels>,
    press: Option<Press>,
    track: Option<Task<()>>,
    snap: Option<Task<()>>,
    _displays: Task<()>,
}

struct Press {
    pointer: Point<Pixels>,
    frame: Bounds<Pixels>,
    previous: (Point<Pixels>, Instant),
    velocity: f32,
    dragging: bool,
}

impl Desktop {
    pub(super) fn new(window: &mut Window, cx: &mut Context<Player>) -> Self {
        native::prepare(window);
        let screens = native::screens(cx);
        let dock = cx
            .global::<Shell>()
            .data
            .preferences
            .player_spots
            .dock(&screens);
        let side = dock.map_or(Side::Right, |dock| dock.side());
        if let Some(dock) = dock {
            native::set_frame(window, dock.frame(COLLAPSED), cx);
        }
        let displays = cx.spawn_in(window, async move |this, cx| {
            let executor = cx.background_executor().clone();
            loop {
                executor.timer(Duration::from_millis(250)).await;
                if this
                    .update_in(cx, |this, window, cx| {
                        this.desktop.refresh_displays(window, cx);
                    })
                    .is_err()
                {
                    break;
                }
            }
        });
        Self {
            screens,
            side,
            content: COLLAPSED,
            press: None,
            track: None,
            snap: None,
            _displays: displays,
        }
    }

    pub(super) fn side(&self) -> Side {
        self.side
    }

    pub(super) fn dragging(&self) -> bool {
        self.press.as_ref().is_some_and(|press| press.dragging)
    }

    /// PlaceMemory.tla, Plug and Unplug. Layout changes never write preferences.
    fn refresh_displays(&mut self, window: &Window, cx: &mut Context<Player>) {
        let screens = native::screens(cx);
        if screens.is_empty() || screens == self.screens {
            return;
        }
        self.press = None;
        self.track = None;
        self.snap = None;
        self.screens = screens;
        self.place(window, cx);
        cx.notify();
    }

    fn place(&mut self, window: &Window, cx: &App) {
        if let Some(dock) = cx
            .global::<Shell>()
            .data
            .preferences
            .player_spots
            .dock(&self.screens)
        {
            self.side = dock.side();
            native::set_frame(window, dock.frame(self.content), cx);
        }
    }

    pub(super) fn fit(&mut self, content: Size<Pixels>, window: &Window, cx: &App) {
        self.content = content;
        if !self.dragging() && self.snap.is_none() {
            self.place(window, cx);
        }
    }

    pub(super) fn press(&mut self, window: &mut Window, cx: &mut Context<Player>) {
        let (Some(pointer), Some(frame)) = (native::pointer(), native::frame(window)) else {
            return;
        };
        self.press = Some(Press {
            pointer,
            frame,
            previous: (pointer, Instant::now()),
            velocity: 0.0,
            dragging: false,
        });
        self.track = Some(cx.spawn_in(window, async move |this, cx| {
            let executor = cx.background_executor().clone();
            loop {
                executor.timer(Duration::from_millis(12)).await;
                let held = this.update_in(cx, |this, window, cx| {
                    if !native::left_button_down() {
                        this.desktop.release(window, cx);
                        return false;
                    }
                    if this.desktop.drag(window, cx) {
                        this.speed_open = false;
                        cx.notify();
                    }
                    true
                });
                if !matches!(held, Ok(true)) {
                    break;
                }
            }
        }));
    }

    fn drag(&mut self, window: &Window, cx: &App) -> bool {
        let (Some(press), Some(pointer)) = (&mut self.press, native::pointer()) else {
            return false;
        };
        let delta = pointer - press.pointer;
        if !press.dragging && delta.x.abs().max(delta.y.abs()) < DRAG_THRESHOLD {
            return false;
        }
        if press.dragging && pointer == press.previous.0 {
            return false;
        }
        self.snap = None;
        press.dragging = true;
        let now = Instant::now();
        let elapsed = (now - press.previous.1).as_secs_f32();
        if elapsed > 0.001 {
            let speed = (pointer.x - press.previous.0.x).as_f32() / elapsed;
            press.velocity = press.velocity * 0.55 + speed * 0.45;
        }
        press.previous = (pointer, now);
        native::set_frame(
            window,
            Bounds::new(press.frame.origin + delta, press.frame.size),
            cx,
        );
        true
    }

    pub(super) fn release(&mut self, window: &mut Window, cx: &mut Context<Player>) {
        self.track = None;
        let Some(press) = self.press.take().filter(|press| press.dragging) else {
            return;
        };
        let (Some(frame), Some(pointer)) = (native::frame(window), native::pointer()) else {
            return;
        };
        let Some(screen) =
            for_drop(&self.screens, frame.center(), pointer).or(self.screens.first())
        else {
            return;
        };
        let speed = if press.previous.1.elapsed() < Duration::from_millis(100) {
            press.velocity
        } else {
            0.0
        };
        let data = &mut cx.global_mut::<Shell>().data;
        let memory: &mut Memory = &mut data.preferences.player_spots;
        memory.drop_at(screen, frame, frame.center().x + px(speed * 0.2));
        let dock = memory
            .dock(&self.screens)
            .expect("drop display is connected");
        self.side = dock.side();
        data.store_preferences();
        crate::learn_tip(Tip::Move, cx);
        cx.notify();

        if native::reduce_motion() || cx.reduce_motion() {
            self.place(window, cx);
            return;
        }
        let mut x = SpringState {
            position: frame.left().as_f32(),
            velocity: speed,
        };
        let mut y = SpringState {
            position: frame.top().as_f32(),
            velocity: 0.0,
        };
        let started = Instant::now();
        let mut last = started;
        self.snap = Some(cx.spawn_in(window, async move |this, cx| {
            let executor = cx.background_executor().clone();
            loop {
                executor.timer(Duration::from_millis(16)).await;
                let now = Instant::now();
                let dt = (now - last).as_secs_f32();
                last = now;
                let done = now - started >= Duration::from_millis(260);
                let updated = this.update_in(cx, |this, window, cx| {
                    let desktop = &mut this.desktop;
                    let memory = &cx.global::<Shell>().data.preferences.player_spots;
                    let Some(dock) = memory.dock(&desktop.screens) else {
                        return;
                    };
                    let target = dock.frame(desktop.content);
                    x = SNAP.step(x, target.left().as_f32(), dt);
                    y = SNAP.step(y, target.top().as_f32(), dt);
                    let animated = Bounds::new(point(px(x.position), px(y.position)), target.size);
                    native::set_frame(window, if done { target } else { animated }, cx);
                    if done {
                        desktop.snap = None;
                    }
                });
                if done || updated.is_err() {
                    break;
                }
            }
        }));
    }
}

/// Convert from native desktop coordinates to GPUI's initial placement coordinates.
pub(super) fn initial_bounds(cx: &App) -> Option<(gpui::DisplayId, Bounds<Pixels>)> {
    let screens = native::screens(cx);
    let dock = cx
        .global::<Shell>()
        .data
        .preferences
        .player_spots
        .dock(&screens)?;
    let frame = dock.frame(COLLAPSED);
    #[cfg(target_os = "macos")]
    let frame = Bounds::new(frame.origin - dock.screen.frame.origin, frame.size);
    #[cfg(target_os = "windows")]
    let frame = Bounds::new(
        frame.origin.map(|pixel| pixel / dock.screen.scale),
        frame.size.map(|pixel| pixel / dock.screen.scale),
    );
    Some((dock.screen.id, frame))
}

pub(super) fn pointer_inside(window: &Window) -> bool {
    native::pointer()
        .zip(native::frame(window))
        .is_some_and(|(point, frame)| frame.contains(&point))
}
