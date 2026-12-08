use std::cell::Cell;
use std::rc::Rc;

use berang_session::{Command, Permission, Snapshot, Status};
use gpui::prelude::FluentBuilder as _;
use gpui::{
    AccessibleAction, Bounds, Context, Div, FontFeatures, FontWeight, InteractiveElement,
    IntoElement, MouseButton, ParentElement, Pixels, Role, StatefulInteractiveElement, Styled, div,
    px,
};

use super::{Player, button, speed_label};
use crate::main_window::{ButtonPress as _, Theme};
use crate::{learn_tip, send, tips::Tip};

const PANEL: f32 = 208.0;
const MIN: f32 = 0.5;
const MAX: f32 = 3.0;
const PRESETS: [f32; 5] = [1.0, 1.5, 2.0, 2.5, 3.0];

#[derive(Default)]
pub(super) struct Panel {
    speed: bool,
    tip: Option<Tip>,
    file: Option<(String, u32)>,
    resumed: bool,
    recognizing: bool,
    failure: Option<String>,
    /// The permission the failure is about, which its button opens the pane of.
    permission: Option<Permission>,
}

impl Panel {
    pub(super) fn new(
        snapshot: Option<&Snapshot>,
        tip: Option<Tip>,
        hover: bool,
        speed: bool,
    ) -> Self {
        let reading = snapshot.and_then(|snapshot| snapshot.reading.as_ref());
        let file = reading
            .filter(|reading| hover && reading.file)
            .map(|reading| {
                (
                    reading.title.clone(),
                    reading.block.saturating_mul(100) / reading.total.max(1),
                )
            });
        let failed = snapshot.and_then(|snapshot| snapshot.failure.as_ref());
        let failure = failed.map(|failure| failure.message.clone());
        Self {
            speed,
            tip: tip.filter(|_| failure.is_none()),
            file,
            resumed: reading.is_some_and(|reading| reading.resumed_at.is_some()),
            recognizing: snapshot.is_some_and(|snapshot| snapshot.status == Status::Recognizing),
            failure,
            permission: failed.and_then(|failure| failure.permission),
        }
    }

    fn wide(&self) -> bool {
        self.speed || self.tip.is_some() || self.file.is_some() || self.failure.is_some()
    }

    pub(super) fn visible(&self) -> bool {
        self.wide() || self.resumed || self.recognizing
    }

    pub(super) fn render(
        &self,
        speed: f32,
        pace: Option<f64>,
        t: Theme,
        cx: &mut Context<Player>,
    ) -> Div {
        div()
            .p(px(11.0))
            .flex()
            .flex_col()
            .gap(px(12.0))
            .text_size(px(11.5))
            .line_height(px(15.0))
            .text_color(t.ink)
            .when(self.wide(), |panel| panel.w(px(PANEL + 24.0)))
            .when(self.resumed, |panel| {
                panel.child(start_over("Start over", t).px_2().h(px(24.0)).self_end())
            })
            .when(self.recognizing, |panel| panel.child("Reading screen…"))
            .when_some(self.failure.as_ref(), |panel, failure| {
                panel.child(
                    div()
                        .flex()
                        .items_start()
                        .gap_1()
                        .child(
                            div()
                                .id("reading-error")
                                .role(Role::Alert)
                                .min_w_0()
                                .flex_1()
                                .aria_label(failure.clone())
                                .child(failure.clone()),
                        )
                        .child(
                            button("dismiss-error", "Dismiss", t)
                                .size(px(22.0))
                                .flex_none()
                                .child("×")
                                .on_press(|_, _, cx| send(Command::Stop, cx)),
                        ),
                )
            })
            .when_some(self.permission, |panel, permission| {
                panel.child(open_settings(permission, t))
            })
            .when_some(self.file.as_ref(), |panel, (name, percent)| {
                panel.child(
                    div()
                        .flex()
                        .items_center()
                        .gap_2()
                        .child(
                            div()
                                .flex()
                                .flex_col()
                                .min_w_0()
                                .flex_1()
                                .child(
                                    div()
                                        .text_size(px(12.5))
                                        .font_weight(FontWeight::BOLD)
                                        .truncate()
                                        .child(name.clone()),
                                )
                                .child(
                                    div()
                                        .text_size(px(11.0))
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(t.teal)
                                        .font_features(tabular())
                                        .child(format!("{percent}%")),
                                ),
                        )
                        .when(!self.resumed, |row| {
                            row.child(start_over("↺", t).size(px(26.0)))
                        }),
                )
            })
            .when(self.speed, |panel| {
                panel.child(speed_panel(speed, pace, t, cx))
            })
            .when_some(self.tip, |panel, tip| {
                panel.child(
                    div()
                        .flex()
                        .items_start()
                        .gap_1()
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .text_color(t.soft)
                                .child(tip.text(&crate::tip_keys(cx))),
                        )
                        .child(
                            button("dismiss-tip", "Dismiss tip", t)
                                .size(px(24.0))
                                .flex_none()
                                .text_size(px(11.0))
                                .text_color(t.soft)
                                .child("×")
                                .on_press(move |_, _, cx| learn_tip(tip, cx)),
                        ),
                )
            })
    }
}

fn open_settings(permission: Permission, t: Theme) -> gpui::Stateful<Div> {
    let label = format!(
        "Open {} Settings",
        match permission {
            Permission::Accessibility => "Accessibility",
            Permission::ScreenRecording => "Screen Recording",
        }
    );
    button("open-settings", label.clone(), t)
        .self_start()
        .h(px(26.0))
        .px_2()
        .rounded(px(8.0))
        .bg(t.mint)
        .text_color(t.teal)
        .text_size(px(12.0))
        .font_weight(FontWeight::BOLD)
        .child(label)
        .on_press(move |_, _, cx| crate::open_settings(permission, cx))
}

fn start_over(glyph: &'static str, t: Theme) -> gpui::Stateful<Div> {
    button("start-over", "Start over", t)
        .text_color(t.teal)
        .text_size(px(12.0))
        .on_press(|_, _, cx| {
            send(Command::StartOver, cx);
            learn_tip(Tip::StartOver, cx);
        })
        .child(glyph)
}

fn speed_panel(speed: f32, pace: Option<f64>, t: Theme, cx: &mut Context<Player>) -> Div {
    let steps = |id, label, glyph, delta| {
        button(id, label, t)
            .size(px(32.0))
            .rounded(px(10.0))
            .bg(t.mint)
            .text_color(t.teal)
            .font_weight(FontWeight::EXTRA_BOLD)
            .child(glyph)
            .on_press(move |_, _, cx| step(delta, cx))
    };
    div()
        .flex()
        .flex_col()
        .gap(px(10.0))
        .font_features(tabular())
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .child(steps("slower", "Slower", "−", -0.1))
                .child(
                    button(
                        "reset-speed",
                        format!("Speed {}. Back to 1×", speed_label(speed)),
                        t,
                    )
                    .flex_col()
                    .px_2()
                    .py(px(2.0))
                    .on_press(|_, _, cx| change_speed(1.0, cx))
                    .child(
                        div()
                            .text_size(px(22.0))
                            .line_height(px(25.0))
                            .font_weight(FontWeight::EXTRA_BOLD)
                            .child(speed_label(speed)),
                    )
                    .child(
                        div()
                            .h(px(14.0))
                            .text_size(px(11.0))
                            .text_color(t.soft)
                            .font_weight(FontWeight::BOLD)
                            .children(
                                pace.map(|pace| {
                                    format!("≈ {:.0} words/min", pace * f64::from(speed))
                                }),
                            ),
                    ),
                )
                .child(steps("faster", "Faster", "+", 0.1)),
        )
        .child(slider(speed, t, cx))
        .child(div().flex().gap(px(5.0)).children(PRESETS.map(|preset| {
            let selected = (speed - preset).abs() < 0.01;
            let label = speed_label(preset);
            div()
                .id(("preset", (preset * 10.0) as usize))
                .role(Role::Button)
                .aria_label(label.clone())
                .aria_selected(selected)
                .cursor_pointer()
                .flex_1()
                .flex()
                .items_center()
                .justify_center()
                .h(px(24.0))
                .rounded(px(8.0))
                .font_weight(FontWeight::EXTRA_BOLD)
                .bg(if selected { t.teal } else { t.mint })
                .text_color(if selected {
                    gpui::white()
                } else {
                    t.teal.into()
                })
                .active(|style| style.opacity(0.7))
                .child(label)
                .on_press(move |_, _, cx| change_speed(preset, cx))
        })))
}

fn slider(speed: f32, t: Theme, cx: &mut Context<Player>) -> impl IntoElement {
    let fraction = ((speed - MIN) / (MAX - MIN)).clamp(0.0, 1.0);
    let track = Rc::new(Cell::new(Bounds::default()));
    let observe_track = track.clone();
    let drag_track = track.clone();
    div()
        .relative()
        .w_full()
        .h(px(14.0))
        .flex()
        .items_center()
        .child(
            div()
                .relative()
                .w_full()
                .h(px(4.0))
                .rounded_full()
                .bg(t.hair)
                .child(
                    div()
                        .absolute()
                        .left_0()
                        .top_0()
                        .h_full()
                        .w(gpui::relative(fraction))
                        .rounded_full()
                        .bg(t.teal),
                )
                .child(
                    div()
                        .absolute()
                        .left(gpui::relative(fraction))
                        .top(px(-4.0))
                        .ml(px(-6.0))
                        .size(px(12.0))
                        .rounded_full()
                        .bg(t.teal),
                ),
        )
        .on_children_prepainted(move |children, _, _| {
            if let Some(bounds) = children.first() {
                observe_track.set(*bounds);
            }
        })
        .id("speed-slider")
        .role(Role::Slider)
        .aria_label("Speed")
        .aria_min_numeric_value(f64::from(MIN))
        .aria_max_numeric_value(f64::from(MAX))
        .aria_numeric_value_step(0.1)
        .aria_numeric_value(f64::from(speed))
        .aria_value(speed_label(speed))
        .cursor_pointer()
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(move |this, event: &gpui::MouseDownEvent, _, cx| {
                this.slider_held = true;
                drag_speed(event.position.x, track.get(), cx);
            }),
        )
        .on_mouse_move(
            cx.listener(move |this, event: &gpui::MouseMoveEvent, _, cx| {
                if this.slider_held && event.dragging() {
                    drag_speed(event.position.x, drag_track.get(), cx);
                }
            }),
        )
        .on_a11y_action(AccessibleAction::Increment, |_, _, cx| step(0.1, cx))
        .on_a11y_action(AccessibleAction::Decrement, |_, _, cx| step(-0.1, cx))
}

fn drag_speed(x: Pixels, track: Bounds<Pixels>, cx: &mut gpui::App) {
    if track.size.width > px(0.0) {
        let fraction = ((x - track.left()) / track.size.width).clamp(0.0, 1.0);
        change_speed(MIN + fraction * (MAX - MIN), cx);
    }
}

fn change_speed(speed: f32, cx: &mut gpui::App) {
    send(Command::Speed(speed), cx);
    learn_tip(Tip::SpeedPanel, cx);
}

fn step(delta: f32, cx: &mut gpui::App) {
    send(Command::Nudge(delta), cx);
    learn_tip(Tip::SpeedPanel, cx);
}

pub(super) fn tabular() -> FontFeatures {
    FontFeatures(vec![("tnum".into(), 1)].into())
}
