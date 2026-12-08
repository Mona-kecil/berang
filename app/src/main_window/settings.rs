use super::theme::edge;
use super::{ButtonPress, MainWindow, Theme};
use crate::send;
use berang_session::Command;
use gpui::{
    Context, FontWeight, InteractiveElement, IntoElement, ParentElement,
    StatefulInteractiveElement, Styled, div, prelude::FluentBuilder as _, px,
};

const KEEP: &[(u32, &str)] = &[
    (30, "30 sec"),
    (60, "1 min"),
    (300, "5 min"),
    (600, "10 min"),
    (900, "15 min"),
    (0, "Always"),
];

/// A settings row: its name, and its control at the right.
pub(super) fn row(content: impl IntoElement) -> gpui::Div {
    div()
        .px_1()
        .py_2()
        .flex()
        .justify_between()
        .items_center()
        .child(content)
}

pub(super) fn row_label(text: impl Into<gpui::SharedString>) -> gpui::Div {
    div()
        .text_size(px(15.0))
        .font_weight(FontWeight::EXTRA_BOLD)
        .child(text.into())
}

impl MainWindow {
    pub(super) fn settings(
        &self,
        seconds: u32,
        t: Theme,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let label = KEEP
            .iter()
            .find(|(value, _)| *value == seconds)
            .map_or("5 min", |(_, label)| *label);
        let choices = KEEP
            .iter()
            .map(|&(seconds, label)| {
                t.button(("keep", seconds as usize), label, true)
                    .rounded(px(8.0))
                    .justify_end()
                    .px_3()
                    .py_1()
                    .hover(move |style| style.bg(t.mint))
                    .on_press(cx.listener(move |this, _, _, cx| {
                        this.keep_picker = false;
                        send(Command::KeepReady(seconds), cx);
                        cx.notify();
                    }))
                    .child(label)
            })
            .collect::<Vec<_>>();
        div()
            .flex()
            .flex_col()
            .gap(px(14.0))
            .size_full()
            .child(self.header("Settings", t, cx))
            .when(cfg!(target_os = "macos"), |page| {
                // Clicking elsewhere cancels recording a shortcut.
                #[cfg(target_os = "macos")]
                let page = page
                    .on_mouse_down(gpui::MouseButton::Left, |_, window, cx| {
                        crate::platform::macos::shortcuts::cancel_recording(cx);
                        window.refresh();
                    })
                    .child(self.shortcuts(t, cx));
                page
            })
            .children(self.login_row(t, cx))
            .child(
                row(row_label("Keep voice ready")).child(
                    t.button("keep-ready", format!("Keep voice ready, {label}"), true)
                        .aria_expanded(self.keep_picker)
                        .bg(t.card)
                        .shadow(edge(t.edge, 2.0))
                        .rounded(px(9.0))
                        .font_weight(FontWeight::BOLD)
                        .text_size(px(13.0))
                        .text_color(t.teal)
                        .px_3()
                        .py_1()
                        .on_press(cx.listener(|this, _, _, cx| {
                            this.keep_picker = !this.keep_picker;
                            cx.notify();
                        }))
                        .child(format!("{label}  ⌄")),
                ),
            )
            .when(self.keep_picker, |page| {
                page.child(
                    t.card(12.0, 3.0)
                        .flex()
                        .flex_col()
                        .self_end()
                        .min_w(px(106.0))
                        .p_1()
                        .children(choices),
                )
            })
            .children(self.update_rows(t, cx))
    }
}
