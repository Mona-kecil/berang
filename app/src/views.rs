use gpui::prelude::FluentBuilder as _;
use gpui::{
    Context, InteractiveElement, IntoElement, ParentElement, Render, Role, SharedString,
    StatefulInteractiveElement, Styled, Window, div, px, rgba,
};

use crate::main_window::ButtonPress as _;
use crate::{Command, Shell};
use berang_session::Status;

/// The floating player, 64 x 200 pt: Play or Pause, and Close.
pub struct Player;

fn button(id: &'static str, label: &'static str, glyph: &'static str) -> gpui::Stateful<gpui::Div> {
    div()
        .id(id)
        .role(Role::Button)
        .focusable()
        .tab_stop(true)
        .aria_label(SharedString::from(label))
        .size(px(44.0))
        .flex()
        .items_center()
        .justify_center()
        .rounded_full()
        .bg(rgba(0xffffff1f))
        .hover(|style| style.bg(rgba(0xffffff40)))
        .text_color(gpui::white())
        .text_size(px(20.0))
        .cursor_pointer()
        .child(glyph)
}

impl Render for Player {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let shell = cx.global::<Shell>();
        let snapshot = shell.snapshot.as_ref();
        let (label, glyph) = if snapshot.is_some_and(|s| s.status == Status::Playing) {
            ("Pause", "⏸")
        } else {
            ("Play", "▶")
        };
        let tip = shell.tip;
        let failed = snapshot.and_then(|s| s.failure.as_ref()).is_some();
        div()
            .size_full()
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .gap_3()
            .rounded(px(24.0))
            .bg(rgba(0x1c1c1ee6))
            .border_1()
            .border_color(rgba(0xffffff26))
            .when(!failed, |player| {
                player.child(
                    button("play", label, glyph)
                        .on_press(|_, _, cx| cx.defer(|cx| crate::run(Command::Toggle, cx))),
                )
            })
            .when(failed, |player| {
                player.child(
                    button("show-error", "Show reading error", "!")
                        .on_press(|_, _, cx| cx.defer(|cx| crate::run(Command::ShowWindow, cx))),
                )
            })
            .child(
                button("close", "Close", "✕")
                    .on_press(|_, _, cx| cx.defer(|cx| crate::run(Command::Close, cx))),
            )
            .when_some(tip.filter(|_| !failed), |player, tip| {
                player.child(
                    div()
                        .px(px(5.0))
                        .text_center()
                        .text_size(px(9.0))
                        .line_height(px(11.0))
                        .text_color(gpui::white())
                        .child(tip),
                )
            })
    }
}
