//! The shortcuts in Settings: click one, then press the new keys. Esc cancels. Mirrors `ShortcutRecorder`. The rules
//! are in `crate::shortcuts`, from model/Shortcuts.tla.

use gpui::{
    Context, FontWeight, InteractiveElement, IntoElement, KeyDownEvent, ParentElement, Role,
    StatefulInteractiveElement, Styled, div, prelude::FluentBuilder as _, px,
};

use super::theme::edge;
use super::{ButtonPress, MainWindow, Theme};
use crate::Shell;
use crate::platform::macos::{hotkey, shortcuts as mac};
use crate::shortcuts::Action;

impl MainWindow {
    /// The four shortcuts, and Reset shortcuts once one differs from the standard.
    pub(super) fn shortcuts(&self, t: Theme, cx: &mut Context<Self>) -> impl IntoElement {
        let customized = cx.global::<Shell>().shortcuts.is_customized();
        let rows: Vec<_> = Action::ALL
            .into_iter()
            .map(|action| self.shortcut(action, t, cx))
            .collect();
        div()
            .flex()
            .flex_col()
            .gap(px(8.0))
            .child(
                t.card(12.0, 3.0)
                    .flex()
                    .flex_col()
                    .px_5()
                    .py_2()
                    .children(rows),
            )
            .when(customized, |column| {
                column.child(
                    t.quiet("reset-shortcuts", "Reset shortcuts", "Reset shortcuts")
                        .self_end()
                        .on_press(cx.listener(|_, _, _, cx| {
                            mac::reset(cx);
                            cx.notify();
                        })),
                )
            })
    }

    fn shortcut(&self, action: Action, t: Theme, cx: &mut Context<Self>) -> gpui::Div {
        let shortcuts = &cx.global::<Shell>().shortcuts;
        let shown = shortcuts.shown(action);
        let recording = shortcuts.recording() == Some(action);
        let working = shortcuts.is_working(action);
        let note = shortcuts.note(action).map(str::to_owned);
        let hint = if recording {
            Some(
                note.clone()
                    .unwrap_or_else(|| "Press the new keys. Esc cancels.".into()),
            )
        } else {
            note.clone()
        };
        let calm = recording && note.is_none();
        div()
            .flex()
            .justify_between()
            .items_center()
            .gap_3()
            .py(px(10.0))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(2.0))
                    .min_w_0()
                    .child(
                        div()
                            .text_size(px(14.0))
                            .font_weight(FontWeight::EXTRA_BOLD)
                            .child(action.title()),
                    )
                    .when_some(hint, |column, hint| {
                        column.child(
                            div()
                                .id(("shortcut-note", action as usize))
                                .role(if calm { Role::Label } else { Role::Alert })
                                .aria_label(hint.clone())
                                .text_size(px(11.5))
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(if calm { t.soft } else { t.alert })
                                .child(hint),
                        )
                    }),
            )
            .child(
                t.button(
                    ("shortcut", action as usize),
                    format!("{}: {shown}. Change", action.title()),
                    true,
                )
                .flex_none()
                .bg(t.card)
                .shadow(edge(t.edge, 2.0))
                .rounded(px(10.0))
                .font_weight(FontWeight::BOLD)
                .text_size(px(13.0))
                .text_color(if recording {
                    t.orange
                } else if working {
                    t.teal
                } else {
                    t.alert
                })
                .px_3()
                .py_1()
                .on_press(cx.listener(move |this, _, window, cx| {
                    // The keys go to the window, wherever its focus was.
                    window.focus(&this.focus, cx);
                    mac::start_recording(action, cx);
                    cx.notify();
                }))
                .child(if recording { "…".to_owned() } else { shown }),
            )
    }

    /// Keys pressed while a shortcut is recording are its new combination, before anything else in the window sees
    /// them: even Tab and ⌘, can be recorded. Esc cancels.
    pub(super) fn record(&mut self, _: &KeyDownEvent, cx: &mut Context<Self>) {
        if cx.global::<Shell>().shortcuts.recording().is_none() {
            return;
        }
        cx.stop_propagation();
        if let Some(combo) = hotkey::typed() {
            if hotkey::is_cancel(&combo) {
                mac::cancel_recording(cx);
            } else {
                mac::offer(&combo, cx);
            }
        }
        // The window is being updated, so the refresh `mac` asks for can't run; this redraws it.
        cx.notify();
    }
}
