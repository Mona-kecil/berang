use gpui::{
    Context, InteractiveElement, IntoElement, ParentElement, Render, Role, SharedString,
    StatefulInteractiveElement, Styled, Window, div, px, rgba,
};

use crate::read::State;
use crate::{Command, Shell};

/// The floating player, 64 x 200 pt: Play or Pause, and Close.
pub struct Player;

fn button(id: &'static str, label: &'static str, glyph: &'static str) -> gpui::Stateful<gpui::Div> {
    div()
        .id(id)
        .role(Role::Button)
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
        let (label, glyph) = match cx.global::<Shell>().read.state() {
            State::Reading => ("Pause", "⏸"),
            State::Paused | State::Idle => ("Play", "▶"),
        };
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
            .child(
                // The window is borrowed while its own handler runs, so act a turn later.
                button("play", label, glyph)
                    .on_click(|_, _, cx| cx.defer(|cx| crate::run(Command::Toggle, cx))),
            )
            .child(
                button("close", "Close", "✕")
                    .on_click(|_, _, cx| cx.defer(|cx| crate::run(Command::Close, cx))),
            )
    }
}
