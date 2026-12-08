#[cfg(all(test, target_os = "macos"))]
mod assistive_tests;
#[cfg(any(target_os = "macos", target_os = "windows"))]
mod desktop;
mod motion;
mod panel;
mod placement;

use std::time::{Duration, Instant};

use berang_session::{Command, Status};
use gpui::prelude::FluentBuilder as _;
use gpui::{
    App, Bounds, BoxShadow, Context, Div, FontWeight, InteractiveElement, IntoElement, MouseButton,
    ParentElement, Pixels, Render, Role, ScrollDelta, SharedString, Size, Stateful,
    StatefulInteractiveElement, Styled, Task, TouchPhase, Window, WindowBackgroundAppearance,
    WindowBounds, WindowKind, WindowOptions, div, point, px, size,
};

use crate::main_window::{ButtonPress as _, Theme};
#[cfg(target_os = "linux")]
use crate::platform::linux::layer;
use crate::{Shell, send, tips::Tip};
use motion::Reveal;
use panel::Panel;
pub(crate) use placement::Memory;
use placement::Side;

const MARGIN: f32 = 14.0;
const BAR: f32 = 46.0;
const COLLAPSED: Size<Pixels> = Size {
    width: px(BAR + 2.0 * MARGIN),
    height: px(116.0),
};
const HOVER_LINGER: Duration = Duration::from_millis(350);

pub(crate) struct Player {
    hovered: bool,
    speed_open: bool,
    scroll: f32,
    close: Option<Task<()>>,
    bar_reveal: Reveal,
    panel_reveal: Reveal,
    last_panel: Panel,
    measured: Size<Pixels>,
    slider_held: bool,
    #[cfg(any(target_os = "macos", target_os = "windows"))]
    desktop: desktop::Desktop,
}

impl Player {
    pub(crate) fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        window
            .observe_window_appearance(|window, _| window.refresh())
            .detach();
        // Only the macOS and Windows desktops need the context to set up.
        #[cfg(not(any(target_os = "macos", target_os = "windows")))]
        let _ = cx;
        Self {
            hovered: false,
            speed_open: false,
            scroll: 0.0,
            close: None,
            bar_reveal: Reveal::default(),
            panel_reveal: Reveal::default(),
            last_panel: Panel::default(),
            measured: COLLAPSED,
            slider_held: false,
            #[cfg(any(target_os = "macos", target_os = "windows"))]
            desktop: desktop::Desktop::new(window, cx),
        }
    }

    fn hover(&mut self, inside: bool, window: &mut Window, cx: &mut Context<Self>) {
        #[cfg(any(target_os = "macos", target_os = "windows"))]
        self.track_hover(inside, window, cx);
        #[cfg(target_os = "linux")]
        self.track_compositor_hover(inside, window, cx);
    }

    #[cfg(any(target_os = "macos", target_os = "windows"))]
    fn track_hover(&mut self, inside: bool, window: &mut Window, cx: &mut Context<Self>) {
        if !inside || self.hovered {
            return;
        }
        self.hovered = true;
        crate::learn_tip(Tip::More, cx);
        cx.notify();
        self.close = Some(cx.spawn_in(window, async move |this, cx| {
            let executor = cx.background_executor().clone();
            let mut left_at = None;
            loop {
                executor.timer(Duration::from_millis(16)).await;
                let keep_tracking = this.update_in(cx, |this, window, cx| {
                    // An anchored resize can move the tracking area without delivering a leave event.
                    if this.desktop.dragging() || desktop::pointer_inside(window) {
                        left_at = None;
                    } else if left_at.get_or_insert_with(Instant::now).elapsed() >= HOVER_LINGER {
                        this.hovered = false;
                        cx.notify();
                        return false;
                    }
                    true
                });
                if !matches!(keep_tracking, Ok(true)) {
                    break;
                }
            }
        }));
    }

    #[cfg(target_os = "linux")]
    fn track_compositor_hover(
        &mut self,
        inside: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.close = None;
        if inside {
            self.hovered = true;
            crate::learn_tip(Tip::More, cx);
            cx.notify();
        } else if self.hovered {
            self.close = Some(cx.spawn_in(window, async move |this, cx| {
                cx.background_executor().timer(HOVER_LINGER).await;
                let _ = this.update_in(cx, |this, _, cx| {
                    this.hovered = false;
                    cx.notify();
                });
            }));
        }
    }

    fn side(&self) -> Side {
        #[cfg(any(target_os = "macos", target_os = "windows"))]
        return self.desktop.side();
        #[cfg(target_os = "linux")]
        return Side::Right;
    }

    fn dragging(&self) -> bool {
        #[cfg(any(target_os = "macos", target_os = "windows"))]
        return self.desktop.dragging();
        #[cfg(target_os = "linux")]
        return false;
    }

    fn fit(&mut self, size: Size<Pixels>, window: &mut Window, cx: &App) {
        self.measured = size;
        #[cfg(any(target_os = "macos", target_os = "windows"))]
        self.desktop.fit(size, window, cx);
        #[cfg(target_os = "linux")]
        {
            let _ = cx;
            window.resize(size);
        }
    }

    fn bar(
        &self,
        speed: f32,
        status: Status,
        controls: (f32, bool),
        theme: Theme,
        cx: &mut Context<Self>,
    ) -> Div {
        let playing = status == Status::Playing;
        let reading = matches!(status, Status::Playing | Status::Paused);
        let (opacity, keep_controls) = controls;
        let grip = div()
            .id("player-grip")
            .w_full()
            .h(px(10.0))
            .flex()
            .items_center()
            .justify_center()
            .child(div().w(px(16.0)).h(px(4.0)).rounded_full().bg(theme.hair));
        #[cfg(any(target_os = "macos", target_os = "windows"))]
        let grip = grip.cursor(gpui::CursorStyle::OpenHand).on_mouse_down(
            MouseButton::Left,
            cx.listener(|this, _, window, cx| {
                this.desktop.press(window, cx);
            }),
        );
        let action = if playing { "Pause" } else { "Play" };
        div()
            .flex()
            .flex_col()
            .flex_none()
            .items_center()
            .gap(px(2.0))
            .w(px(BAR))
            .py(px(5.0))
            .child(grip)
            .child(
                button("play-pause", action, theme)
                    .size(px(34.0))
                    .rounded_full()
                    .bg(theme.orange)
                    .text_color(gpui::white())
                    .when(!reading, |b| b.cursor(gpui::CursorStyle::Arrow))
                    .child(if playing {
                        "Ⅱ"
                    } else if reading || status == Status::Failed {
                        "▶"
                    } else {
                        "···"
                    })
                    .when(reading, |b| {
                        b.on_press(|_, _, cx| {
                            send(Command::PlayPause, cx);
                            crate::learn_tip(Tip::Playback, cx);
                        })
                    }),
            )
            .child(
                button("speed", format!("Speed, {}", speed_label(speed)), theme)
                    .w(px(40.0))
                    .h(px(28.0))
                    .text_size(px(12.0))
                    .aria_expanded(self.speed_open)
                    .aria_selected(self.speed_open)
                    .when(self.speed_open, |b| b.bg(theme.hair))
                    .font_features(panel::tabular())
                    .child(speed_label(speed))
                    .on_press(cx.listener(|this, _, _, cx| {
                        this.speed_open = !this.speed_open;
                        crate::learn_tip(Tip::Speed, cx);
                        cx.notify();
                    })),
            )
            .when(keep_controls, |bar| {
                bar.child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(2.0))
                        .opacity(opacity)
                        .child(icon(
                            "previous",
                            "Previous paragraph",
                            "◀◀",
                            theme,
                            reading,
                            Command::Move(-1),
                        ))
                        .child(icon(
                            "next",
                            "Next paragraph",
                            "▶▶",
                            theme,
                            reading,
                            Command::Move(1),
                        ))
                        .child(icon("stop", "Stop", "×", theme, true, Command::Stop)),
                )
            })
    }
}

impl Render for Player {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = Theme::for_window(window);
        let shell = cx.global::<Shell>();
        let status = shell
            .snapshot
            .as_ref()
            .map_or(Status::Idle, |snapshot| snapshot.status);
        let speed = shell
            .snapshot
            .as_ref()
            .map_or(1.0, |snapshot| snapshot.speed);
        let pace = shell.snapshot.as_ref().and_then(|snapshot| snapshot.pace);
        // The controls that appear under the pointer, and the file's card with Start over, can't be reached by a
        // screen reader or voice control, which don't use the pointer, so they stay while one is connected. The Swift
        // player offers them as named actions on its bar, which GPUI has no way to expose.
        let assistive = window.is_a11y_active();
        let revealed = self.hovered || assistive;
        let next_panel = Panel::new(
            shell.snapshot.as_ref(),
            shell.tip,
            revealed,
            self.speed_open,
        );
        let open = next_panel.visible();
        if open {
            self.last_panel = next_panel;
        }
        let reduce = cx.reduce_motion();
        #[cfg(any(target_os = "macos", target_os = "windows"))]
        let reduce = reduce || desktop::reduce_motion();
        let now = Instant::now();
        let expanded = revealed || self.speed_open;
        let (bar_alpha, bar_moving) = self.bar_reveal.tick(expanded, reduce, now);
        let (panel_alpha, panel_moving) = self.panel_reveal.tick(open, reduce, now);
        if bar_moving || panel_moving {
            window.request_animation_frame();
        }
        let side = self.side();
        let bar = floating(
            self.bar(
                speed,
                status,
                (bar_alpha, expanded || bar_moving),
                theme,
                cx,
            ),
            theme,
        )
        .when(!self.dragging(), |bar| match side {
            Side::Left => bar.rounded_tl(px(0.0)).rounded_bl(px(0.0)),
            Side::Right => bar.rounded_tr(px(0.0)).rounded_br(px(0.0)),
        });
        let panel = (open || panel_moving).then(|| {
            floating(self.last_panel.render(speed, pace, theme, cx), theme).opacity(panel_alpha)
        });
        let mut row = div().flex().flex_none().items_start().gap(px(8.0));
        row = match side {
            Side::Left => row.child(bar).children(panel),
            Side::Right => row.children(panel).child(bar),
        };
        let this = cx.weak_entity();
        let measured = self.measured;
        let root = div()
            .flex()
            .size_full()
            .items_start()
            .p(px(MARGIN))
            .when(side == Side::Right, |root| root.justify_end())
            .child(row)
            .on_children_prepainted(move |children, window, cx| {
                let Some(child) = children.first() else {
                    return;
                };
                let target = size(
                    (child.size.width + px(2.0 * MARGIN)).ceil(),
                    (child.size.height + px(2.0 * MARGIN)).ceil(),
                );
                if measured != target {
                    let this = this.clone();
                    window.defer(cx, move |window, cx| {
                        let _ = this.update(cx, |this, cx| this.fit(target, window, cx));
                    });
                }
            })
            .when(cfg!(target_os = "macos"), |root| {
                root.font_family(".AppleSystemUIFontRounded")
            })
            .id("floating-player")
            .on_hover(cx.listener(|this, inside, window, cx| this.hover(*inside, window, cx)))
            .on_scroll(cx.listener(|this, event: &gpui::ScrollEvent, _, cx| {
                this.scroll += match event.delta {
                    ScrollDelta::Pixels(delta) => delta.y.as_f32() / 24.0,
                    ScrollDelta::Lines(delta) => delta.y,
                };
                let steps = this.scroll.trunc();
                if steps != 0.0 {
                    send(Command::Nudge(steps / 10.0), cx);
                    crate::learn_tip(Tip::Speed, cx);
                    this.scroll -= steps;
                }
                if matches!(event.touch_phase, TouchPhase::Ended | TouchPhase::Cancelled) {
                    this.scroll = 0.0;
                }
            }))
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|this, _, window, cx| this.release(window, cx)),
            )
            .on_mouse_up_out(
                MouseButton::Left,
                cx.listener(|this, _, window, cx| this.release(window, cx)),
            );

        #[cfg(any(target_os = "macos", target_os = "windows"))]
        let root = root.on_mouse_move(cx.listener(|this, _, window, cx| {
            this.track_hover(true, window, cx);
        }));
        root
    }
}

impl Player {
    fn release(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.slider_held = false;
        #[cfg(any(target_os = "macos", target_os = "windows"))]
        self.desktop.release(window, cx);
        #[cfg(target_os = "linux")]
        let _ = (window, cx);
    }
}

fn floating(card: Div, theme: Theme) -> Div {
    card.flex_none()
        .rounded(px(14.0))
        .bg(theme.glass)
        .border_color(theme.hair)
        .border_1()
        .shadow(vec![BoxShadow {
            color: theme.floating_shadow.into(),
            offset: point(px(0.0), px(3.0)),
            blur_radius: px(6.0),
            inset: false,
            spread_radius: px(0.0),
        }])
}

fn button(id: &'static str, label: impl Into<SharedString>, theme: Theme) -> Stateful<Div> {
    // Expose a named action to assistive technology without installing a keyboard focus handle.
    div()
        .id(id)
        .role(Role::Button)
        .aria_label(label)
        .flex()
        .items_center()
        .justify_center()
        .rounded(px(8.0))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(theme.ink)
        .text_size(px(14.0))
        .cursor_pointer()
        .active(|style| style.opacity(0.7))
}

fn icon(
    id: &'static str,
    label: &'static str,
    glyph: &'static str,
    theme: Theme,
    enabled: bool,
    command: Command,
) -> Stateful<Div> {
    button(id, label, theme)
        .w(px(30.0))
        .h(px(28.0))
        .text_size(px(if glyph == "×" { 17.0 } else { 11.0 }))
        .when(!enabled, |button| {
            button.opacity(0.4).cursor(gpui::CursorStyle::Arrow)
        })
        .when(enabled, |button| {
            let next = match command {
                Command::Move(direction) => Some(direction),
                _ => None,
            };
            button.on_press(move |_, _, cx| send(next.map_or(Command::Stop, Command::Move), cx))
        })
        .child(glyph)
}

/// The speed as "1×" or "2.3×", with the system's decimal separator on the Mac, as the Swift app shows it.
fn speed_label(speed: f32) -> String {
    #[cfg(target_os = "macos")]
    let separator = crate::platform::macos::decimal_separator();
    #[cfg(not(target_os = "macos"))]
    let separator = ".".to_owned();
    speed_label_with(speed, &separator)
}

fn speed_label_with(speed: f32, separator: &str) -> String {
    let label = format!("{speed:.1}");
    let label = label.strip_suffix(".0").unwrap_or(&label);
    format!("{}×", label.replace('.', separator))
}

pub(crate) fn options(cx: &App) -> WindowOptions {
    let screen = cx
        .primary_display()
        .map(|display| display.bounds().size)
        .unwrap_or(size(px(1440.0), px(900.0)));
    let bounds = Bounds::new(
        point(
            screen.width - COLLAPSED.width,
            (screen.height - COLLAPSED.height) / 2.0,
        ),
        COLLAPSED,
    );
    let display_id = None;
    #[cfg(any(target_os = "macos", target_os = "windows"))]
    let (display_id, bounds) =
        desktop::initial_bounds(cx).map_or((display_id, bounds), |(id, bounds)| (Some(id), bounds));
    // Linux: a layer-shell surface on the output Hyprland has focused, or a normal window where there is no
    // layer shell. The mark and the player follow platform/linux/layer.rs.
    #[cfg(target_os = "linux")]
    let (display_id, kind) = if layer::uses_layers(cx) {
        (layer::player_display(cx), layer::player_kind())
    } else {
        (display_id, WindowKind::Normal)
    };
    #[cfg(not(target_os = "linux"))]
    let kind = WindowKind::PopUp;
    WindowOptions {
        display_id,
        window_bounds: Some(WindowBounds::Windowed(bounds)),
        titlebar: None,
        focus: false,
        show: true,
        kind,
        is_movable: false,
        is_resizable: false,
        is_minimizable: false,
        window_background: WindowBackgroundAppearance::Transparent,
        app_id: Some("berang".into()),
        ..Default::default()
    }
}

#[cfg(test)]
mod tests {
    use super::speed_label_with;

    #[test]
    fn the_speed_keeps_one_decimal_with_the_systems_separator() {
        assert_eq!(speed_label_with(1.0, "."), "1×");
        assert_eq!(speed_label_with(1.5, "."), "1.5×");
        assert_eq!(speed_label_with(1.5, ","), "1,5×");
        assert_eq!(speed_label_with(3.0, ","), "3×");
        assert_eq!(speed_label_with(0.5, ","), "0,5×");
    }
}
