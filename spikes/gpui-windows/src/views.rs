use gpui::{
    Context, InteractiveElement, IntoElement, ParentElement, Render, Role, SharedString,
    StatefulInteractiveElement, Styled, Window, div, px, rgba,
};

use crate::{Command, log};

/// The floating player: Play and Close, 64 x 200 pt.
#[derive(Default)]
pub struct Player {
    playing: bool,
}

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
        let (label, glyph) = if self.playing { ("Pause", "⏸") } else { ("Play", "▶") };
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
            .child(button("play", label, glyph).on_click(cx.listener(|this, _, _, cx| {
                this.playing = !this.playing;
                log(&format!("play clicked, playing={}", this.playing));
                cx.notify();
            })))
            .child(button("close", "Close", "✕").on_click(|_, _, cx| {
                log("close clicked");
                // The window is borrowed while its own handler runs, so close it a turn later.
                cx.defer(|cx| crate::run(Command::HidePlayer, cx));
            }))
    }
}

/// A translucent rectangle over another app. It draws and takes no input.
pub struct Highlight;

impl Render for Highlight {
    fn render(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .size_full()
            .rounded(px(4.0))
            .bg(rgba(0xffd60a59))
            .border_2()
            .border_color(rgba(0xffd60aff))
    }
}
