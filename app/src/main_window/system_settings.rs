//! The Settings rows the Mac has beyond the keep-ready time: Open at login, Check for updates daily, and the version
//! with Check now. Mirrors `SettingsPage` in BerangWindow.swift. Windows has the update rows. Linux has none of them,
//! since pacman and the AUR helpers update it.

#[cfg(not(any(target_os = "macos", target_os = "windows")))]
use super::{MainWindow, Theme};
#[cfg(not(any(target_os = "macos", target_os = "windows")))]
use gpui::{AnyElement, Context};

#[cfg(any(target_os = "macos", target_os = "windows"))]
mod updates {
    use gpui::{
        AnyElement, Context, FontWeight, InteractiveElement as _, IntoElement, ParentElement, Role,
        StatefulInteractiveElement as _, Styled, div, px,
    };

    use crate::main_window::settings::{row, row_label};
    use crate::main_window::{ButtonPress, MainWindow, Theme};
    use crate::platform::updater;
    use crate::{Command, run};

    fn version_label(version: &str) -> impl IntoElement {
        let text = format!("Version {version}");
        row_label(text.clone())
            .id("version")
            .role(Role::Label)
            .aria_label(text)
    }

    /// The version a daily check found. Only the Mac's menu bar keeps one waiting; Windows opens its update window.
    #[cfg(target_os = "macos")]
    fn waiting(cx: &gpui::App) -> Option<String> {
        crate::tray::update_waiting(cx)
    }

    #[cfg(target_os = "windows")]
    fn waiting(_: &gpui::App) -> Option<String> {
        None
    }

    impl MainWindow {
        pub(in crate::main_window) fn update_rows(
            &self,
            t: Theme,
            cx: &mut Context<Self>,
        ) -> Option<AnyElement> {
            let daily = updater::checks_daily(cx);
            let action = waiting(cx).map_or_else(
                || "Check now".to_owned(),
                |version| format!("Update to {version}"),
            );
            Some(
                div()
                    .flex()
                    .flex_col()
                    .child(
                        row(row_label("Check for updates daily")).child(
                            t.switch("check-daily", "Check for updates daily", daily)
                                .on_press(cx.listener(move |_, _, _, cx| {
                                    updater::set_checks_daily(!daily, cx);
                                    cx.notify();
                                })),
                        ),
                    )
                    .child(
                        row(version_label(&updater::app_version())).child(
                            t.button("check-now", action.clone(), true)
                                .rounded(px(6.0))
                                .px_2()
                                .py_1()
                                .font_weight(FontWeight::BOLD)
                                .text_size(px(14.0))
                                .text_color(t.teal)
                                .on_press(|_, _, cx| run(Command::Update, cx))
                                .child(action),
                        ),
                    )
                    .into_any_element(),
            )
        }
    }
}

#[cfg(target_os = "macos")]
mod mac {
    use gpui::{
        AnyElement, Context, IntoElement as _, ParentElement, Styled, div,
        prelude::FluentBuilder as _, px,
    };

    use crate::main_window::settings::{row, row_label};
    use crate::main_window::{ButtonPress, MainWindow, Theme};
    use crate::platform::macos::login::{self, Login};

    impl MainWindow {
        pub(in crate::main_window) fn login_row(
            &self,
            t: Theme,
            cx: &mut Context<Self>,
        ) -> Option<AnyElement> {
            let on = self.login == Login::On;
            let note = self.login_error.clone().or_else(|| {
                (self.login == Login::NeedsApproval)
                    .then(|| "Allow Berang in Login Items.".to_owned())
            });
            Some(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(4.0))
                    .child(
                        row(row_label("Open at login")).child(
                            t.switch("open-at-login", "Open at login", on).on_press(
                                cx.listener(move |this, _, _, cx| this.set_login(!on, cx)),
                            ),
                        ),
                    )
                    .when_some(note, |column, note| column.child(t.error(note)))
                    .into_any_element(),
            )
        }

        /// Asks macOS whether Berang opens at login, off the main thread.
        pub(in crate::main_window) fn refresh_login(&mut self, cx: &mut Context<Self>) {
            cx.spawn(async move |this, cx| {
                let status = cx
                    .background_executor()
                    .spawn(async { login::status() })
                    .await;
                let _ = this.update(cx, |this, cx| {
                    this.login = status;
                    cx.notify();
                });
            })
            .detach();
        }

        /// Shows the switch at once, then registers or removes the login item, and shows what macOS says.
        fn set_login(&mut self, enabled: bool, cx: &mut Context<Self>) {
            self.login_error = None;
            self.login = if enabled { Login::On } else { Login::Off };
            cx.notify();
            cx.spawn(async move |this, cx| {
                let (error, status) = cx
                    .background_executor()
                    .spawn(async move { (login::set(enabled).err(), login::status()) })
                    .await;
                let _ = this.update(cx, |this, cx| {
                    this.login_error = error;
                    this.login = status;
                    cx.notify();
                });
                if status == Login::NeedsApproval {
                    login::open_system_settings();
                }
            })
            .detach();
        }
    }
}

#[cfg(not(target_os = "macos"))]
impl super::MainWindow {
    pub(super) fn login_row(
        &self,
        _: super::Theme,
        _: &mut gpui::Context<Self>,
    ) -> Option<gpui::AnyElement> {
        None
    }
}

#[cfg(not(any(target_os = "macos", target_os = "windows")))]
impl MainWindow {
    pub(super) fn update_rows(&self, _: Theme, _: &mut Context<Self>) -> Option<AnyElement> {
        None
    }
}
