use std::sync::{Arc, LazyLock};

use berang_session::{Command, Permission, Snapshot, Status, Voice};
use gpui::{
    Context, FontWeight, Image, ImageFormat, InteractiveElement, IntoElement, ParentElement,
    StatefulInteractiveElement, Styled, div, img, prelude::FluentBuilder as _, px,
};

use super::theme::edge;
use super::{ButtonPress, MainWindow, Page, Theme};
#[cfg(target_os = "macos")]
use crate::shortcuts::Action;
use crate::{send, voices};

/// The Mac app's otter, which peeks over the voice card.
static OTTER: LazyLock<Arc<Image>> = LazyLock::new(|| {
    Arc::new(Image::from_bytes(
        ImageFormat::Png,
        include_bytes!("../../../mac/App/Brand/otter-peeking.png").to_vec(),
    ))
});

/// Its head and paws over the card's top edge. The crop leaves out the sheet the paws hold, which would show as a
/// light line on a dark card.
fn peeking_otter() -> impl IntoElement {
    div()
        .absolute()
        .top(px(-64.0))
        .left(px(28.0))
        .w(px(120.0))
        .h(px(64.0))
        .overflow_hidden()
        .child(img(OTTER.clone()).size(px(120.0)))
}

impl MainWindow {
    pub(super) fn home(
        &self,
        current: &Voice,
        snapshot: Option<&Snapshot>,
        t: Theme,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let busy =
            snapshot.is_some_and(|s| matches!(s.status, Status::Downloading | Status::Loading));
        let ready = self.has_engine(current.engine);
        let instruction = read_instruction(cx);
        let broken = shortcut_broken(cx);
        let attention = needs_attention(cx);
        let title = voices::title(&current.name);
        let voice_label = if ready {
            format!("Voice: {title}. Change")
        } else {
            "Choose a voice".into()
        };
        div()
            .flex()
            .flex_col()
            .size_full()
            .child(
                div().flex().justify_end().child(
                    t.quiet(
                        "settings",
                        if attention {
                            "Settings, a shortcut needs attention"
                        } else {
                            "Settings"
                        },
                        "⚙",
                    )
                    .when(attention, |button| button.text_color(t.alert))
                    .h(px(30.0))
                    .text_size(px(18.0))
                    .on_press(
                        cx.listener(|this, _, window, cx| this.go(Page::Settings, window, cx)),
                    ),
                ),
            )
            .child(
                div()
                    .flex_1()
                    .flex()
                    .flex_col()
                    .justify_center()
                    .items_center()
                    .gap(px(15.0))
                    .pt(px(if cfg!(target_os = "macos") { 38.0 } else { 0.0 }))
                    .child(self.file_area(snapshot, t, ready && !busy, cx))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_2()
                            .text_size(px(13.5))
                            .font_weight(FontWeight::BOLD)
                            .child(
                                div()
                                    .id("read-from-tray")
                                    .role(gpui::Role::Label)
                                    .aria_label(instruction.clone())
                                    .text_color(if broken.is_some() { t.alert } else { t.soft })
                                    .child(instruction),
                            )
                            .when(broken.is_some(), |line| {
                                line.child(
                                    t.quiet("change-shortcut", "Change the shortcut", "Change it")
                                        .text_color(t.teal)
                                        .on_press(cx.listener(|this, _, window, cx| {
                                            this.go(Page::Settings, window, cx)
                                        })),
                                )
                            }),
                    )
                    .when_some(
                        snapshot.and_then(|s| s.failure.as_ref()),
                        |area, failure| {
                            area.child(t.error(failure.message.clone()))
                                .when_some(failure.permission, |area, permission| {
                                    area.child(open_settings(permission, t))
                                })
                        },
                    ),
            )
            .child(
                t.button("voice-card", voice_label, true)
                    .relative()
                    .w_full()
                    .mt(px(66.0))
                    .mb(px(14.0))
                    .rounded(px(22.0))
                    .p(px(22.0))
                    .bg(t.card)
                    .shadow(edge(t.edge, 6.0))
                    .active(move |style| style.shadow(edge(t.edge, 1.0)))
                    .justify_between()
                    .text_align(gpui::TextAlign::Left)
                    .on_press(cx.listener(|this, _, window, cx| this.go(Page::Voices, window, cx)))
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .min_w_0()
                            .child(
                                div()
                                    .text_size(px(24.0))
                                    .font_weight(FontWeight::EXTRA_BOLD)
                                    .child(if ready {
                                        title
                                    } else {
                                        "Choose a voice".into()
                                    }),
                            )
                            .when(ready, |card| {
                                card.child(
                                    div()
                                        .text_size(px(14.0))
                                        .font_weight(FontWeight::BOLD)
                                        .text_color(t.soft)
                                        .truncate()
                                        .child(voices::summary(current)),
                                )
                            }),
                    )
                    .child(div().text_size(px(18.0)).text_color(t.soft).child("›"))
                    .child(peeking_otter()),
            )
    }

    fn file_area(
        &self,
        snapshot: Option<&Snapshot>,
        t: Theme,
        enabled: bool,
        cx: &mut Context<Self>,
    ) -> gpui::Div {
        let error = snapshot.and_then(|s| s.file_error.clone()).or_else(|| {
            self.file_picker_error
                .then(|| "Berang couldn't open the file. Try dropping it in the window.".into())
        });
        let close = |id, label, cx: &Context<Self>| {
            t.quiet(id, label, "×")
                .on_press(cx.listener(|_, _, _, cx| send(Command::ClearStaged, cx)))
        };
        if let Some(file) = snapshot.and_then(|s| s.staged.as_ref()) {
            return t
                .card(22.0, 6.0)
                .w_full()
                .p_4()
                .flex()
                .flex_col()
                .gap_2()
                .child(
                    div()
                        .flex()
                        .justify_between()
                        .items_start()
                        .child(
                            div()
                                .font_weight(FontWeight::EXTRA_BOLD)
                                .text_size(px(19.0))
                                .line_clamp(2)
                                .child(file.title.clone()),
                        )
                        .child(close("close-file", "Close file", cx)),
                )
                .when(file.resumed, |card| {
                    card.child(div().text_color(t.teal).text_size(px(13.0)).child(format!(
                        "Resume at {}%",
                        file.start.saturating_mul(100) / file.total.max(1)
                    )))
                })
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_3()
                        .child(
                            t.chunky(
                                "read-file",
                                if file.resumed { "Resume" } else { "Read aloud" },
                                true,
                                enabled,
                            )
                            .when(enabled, |b| {
                                b.on_press(cx.listener(|_, _, _, cx| {
                                    send(Command::ReadStaged { from_start: false }, cx)
                                }))
                            }),
                        )
                        .when(file.resumed && enabled, |row| {
                            row.child(
                                t.quiet("start-over", "Start file over", "Start over")
                                    .on_press(cx.listener(|_, _, _, cx| {
                                        send(Command::ReadStaged { from_start: true }, cx)
                                    })),
                            )
                        }),
                );
        }
        if let Some(title) = snapshot.and_then(|s| s.staging_title.as_ref()) {
            return t
                .card(22.0, 6.0)
                .w_full()
                .p_4()
                .flex()
                .items_center()
                .justify_between()
                .child(div().truncate().child(format!("Opening {title}…")))
                .child(close("cancel-file", "Cancel opening file", cx));
        }
        div()
            .flex()
            .flex_col()
            .items_center()
            .gap_2()
            .child(
                t.chunky("choose-file", "Choose a File…", false, !self.file_picker)
                    .when(!self.file_picker, |button| {
                        button.on_press(
                            cx.listener(|this, _, window, cx| this.choose_file(window, cx)),
                        )
                    }),
            )
            .when_some(error, |area, error| area.child(t.error(error)))
    }
}

/// The shortcut that reads, and whether it works. Settings is where to change a shortcut that doesn't.
#[cfg(target_os = "macos")]
fn shortcut_broken(cx: &gpui::App) -> Option<()> {
    let shortcuts = &cx.global::<crate::Shell>().shortcuts;
    [Action::Page, Action::Area]
        .into_iter()
        .any(|action| !shortcuts.is_working(action))
        .then_some(())
}

/// Whether any shortcut doesn't work, which the Settings button flags.
fn needs_attention(cx: &gpui::App) -> bool {
    #[cfg(target_os = "macos")]
    return cx.global::<crate::Shell>().shortcuts.needs_attention();
    #[cfg(not(target_os = "macos"))]
    {
        let _ = cx;
        false
    }
}

#[cfg(not(target_os = "macos"))]
fn shortcut_broken(_cx: &gpui::App) -> Option<()> {
    None
}

fn read_instruction(cx: &gpui::App) -> String {
    #[cfg(target_os = "macos")]
    {
        let shortcuts = &cx.global::<crate::Shell>().shortcuts;
        if let Some(broken) = [Action::Page, Action::Area]
            .into_iter()
            .find(|action| !shortcuts.is_working(*action))
        {
            return format!("{} isn't working.", shortcuts.shown(broken));
        }
        format!(
            "Press {} in any app to hear it.",
            shortcuts.shown(Action::Page)
        )
    }
    #[cfg(not(target_os = "macos"))]
    {
        #[cfg(target_os = "linux")]
        if cx.has_global::<crate::platform::linux::RegisteredReadShortcut>() {
            return "Press Super+R in any app to hear it.".into();
        }
        let _ = cx;
        "Choose Read in the tray to hear the current app.".into()
    }
}

fn open_settings(permission: Permission, t: Theme) -> impl IntoElement {
    let label = match permission {
        Permission::Accessibility => "Open Accessibility Settings",
        Permission::ScreenRecording => "Open Screen Recording Settings",
    };
    t.button("open-settings", label, true)
        .h(px(30.0))
        .px_3()
        .rounded(px(9.0))
        .bg(t.mint)
        .text_color(t.teal)
        .text_size(px(13.0))
        .font_weight(FontWeight::BOLD)
        .child(label)
        .on_press(move |_, _, cx| crate::open_settings(permission, cx))
}
