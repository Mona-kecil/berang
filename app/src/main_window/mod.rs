use gpui::prelude::FluentBuilder as _;
mod home;
mod input;
mod settings;
#[cfg(target_os = "macos")]
mod shortcuts;
mod system_settings;
#[cfg(test)]
mod tests;
mod theme;
mod voices_page;

use std::path::PathBuf;
use std::time::Instant;

use berang_session::{Command, Engine, Voice};
use gpui::{
    App, AppContext as _, Bounds, Context, Entity, ExternalPaths, FocusHandle, FontWeight,
    InteractiveElement, IntoElement, KeyBinding, ParentElement, PathPromptOptions, Render, Role,
    StatefulInteractiveElement, Styled, Subscription, TitlebarOptions, Window, WindowBounds,
    WindowOptions, actions, div, px, size,
};

use crate::{Shell, files, log, send, voices};
use input::{Edited, Input};
pub use theme::ButtonPress;
pub(crate) use theme::Theme;

actions!(main_window, [Tab, BackTab, Back, Settings]);

pub fn bind_keys(cx: &mut App) {
    let (back, settings) = if cfg!(target_os = "macos") {
        ("cmd-[", "cmd-,")
    } else {
        ("alt-left", "ctrl-,")
    };
    cx.bind_keys([
        KeyBinding::new("tab", Tab, Some("BerangWindow")),
        KeyBinding::new("shift-tab", BackTab, Some("BerangWindow")),
        KeyBinding::new(back, Back, Some("BerangWindow")),
        KeyBinding::new(settings, Settings, Some("BerangWindow")),
    ]);
}

fn options(cx: &App) -> WindowOptions {
    // The Swift window measures 672 pt tall on the Mac, title bar included.
    let dimensions = size(
        px(380.0),
        px(if cfg!(target_os = "macos") {
            672.0
        } else {
            640.0
        }),
    );
    WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(Bounds::centered(
            None, dimensions, cx,
        ))),
        titlebar: Some(TitlebarOptions {
            title: Some("Berang".into()),
            appears_transparent: cfg!(target_os = "macos"),
            traffic_light_position: None,
        }),
        is_resizable: false,
        app_id: Some("berang".into()),
        ..Default::default()
    }
}

/// MainWindow.tla, SingleWindow. Reserve the slot before asking GPUI to create the window.
pub fn show(cx: &mut App) {
    let slot = &cx.global::<Shell>().main;
    if slot.opening {
        return;
    }
    if let Some(handle) = slot.handle
        && handle
            .update(cx, |_, window, cx| {
                cx.activate(true);
                window.activate_window();
            })
            .is_ok()
    {
        return;
    }
    let started = Instant::now();
    cx.global_mut::<Shell>().main.opening = true;
    let opened = cx.open_window(options(cx), |window, cx| {
        cx.new(|cx| MainWindow::new(window, cx))
    });
    cx.spawn(async move |cx| {
        let result = opened.await;
        cx.update(|cx| {
            let slot = &mut cx.global_mut::<Shell>().main;
            slot.opening = false;
            match result {
                Ok(handle) => {
                    slot.handle = Some(handle.into());
                    // GPUI draws the first frame before completing open_window.
                    log(&format!(
                        "main window open {:.2} ms",
                        started.elapsed().as_secs_f64() * 1000.0
                    ));
                    cx.activate(true);
                    let _ = handle.update(cx, |_, window, _| window.activate_window());
                }
                Err(error) => log(&format!("main window failed: {error:#}")),
            }
        });
    })
    .detach();
}

/// Stages `path`, which is `value` as text, for the card on Home to offer.
fn stage_path(path: &std::path::Path, value: &str, cx: &mut App) {
    #[cfg(target_os = "macos")]
    let image = crate::platform::macos::ocr::supports(path);
    #[cfg(target_os = "linux")]
    let image = berang_ocr::supports(path);
    #[cfg(target_os = "windows")]
    let image = crate::platform::windows::ocr::supports(path);
    #[cfg(any(target_os = "linux", target_os = "macos", target_os = "windows"))]
    if image {
        crate::learn_tip(crate::tips::Tip::Image, cx);
    }
    send(
        Command::Stage {
            path: value.to_owned(),
            title: files::title(path),
        },
        cx,
    );
}

/// A file opened with Berang from Finder: Home shows it, as if it had been chosen there. Mirrors `Opener` in
/// `main.swift`.
#[cfg(target_os = "macos")]
pub fn open_file(path: &std::path::Path, cx: &mut App) {
    let Some(value) = path.to_str() else {
        return;
    };
    stage_path(path, value, cx);
    show(cx);
    if let Some(handle) = cx
        .global::<Shell>()
        .main
        .handle
        .and_then(|handle| handle.downcast::<MainWindow>())
    {
        let _ = handle.update(cx, |this, window, cx| {
            this.file_picker_error = false;
            this.go(Page::Home, window, cx);
        });
    }
}

pub fn refresh(cx: &mut App) {
    if let Some(handle) = cx.global::<Shell>().main.handle {
        let _ = handle.update(cx, |_, window, _| window.refresh());
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Page {
    Home,
    Voices,
    Settings,
}

struct MainWindow {
    page: Page,
    focus: FocusHandle,
    search: Entity<Input>,
    installed: Vec<(Engine, Vec<String>)>,
    considered: Option<Voice>,
    keep_picker: bool,
    /// What macOS last said of Open at login, and the reason it couldn't change it.
    #[cfg(target_os = "macos")]
    login: crate::platform::macos::login::Login,
    #[cfg(target_os = "macos")]
    login_error: Option<String>,
    file_picker: bool,
    file_picker_error: bool,
    downloading: Option<Engine>,
    _search_subscription: Subscription,
}

impl MainWindow {
    fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let search = cx.new(|cx| Input::new("Search voices", "Search voices", false, cx));
        let _search_subscription = cx.subscribe(&search, |_, _, _: &Edited, cx| cx.notify());
        let focus = cx.focus_handle();
        window.focus(&focus, cx);
        window
            .observe_window_appearance(|window, _| window.refresh())
            .detach();
        window.on_window_should_close(cx, |_, cx| {
            send(Command::StopPreview, cx);
            #[cfg(target_os = "macos")]
            crate::platform::macos::shortcuts::cancel_recording(cx);
            true
        });
        let installed = read_installed(cx);
        Self {
            page: Page::Home,
            focus,
            search,
            installed,
            considered: None,
            keep_picker: false,
            #[cfg(target_os = "macos")]
            login: Default::default(),
            #[cfg(target_os = "macos")]
            login_error: None,
            file_picker: false,
            file_picker_error: false,
            downloading: None,
            _search_subscription,
        }
    }

    /// MainWindow.tla, PreviewInVoices.
    fn go(&mut self, page: Page, window: &mut Window, cx: &mut Context<Self>) {
        if self.page == page {
            return;
        }
        if self.page == Page::Voices {
            send(Command::StopPreview, cx);
            self.considered = None;
        }
        #[cfg(target_os = "macos")]
        if self.page == Page::Settings {
            crate::platform::macos::shortcuts::cancel_recording(cx);
        }
        self.installed = read_installed(cx);
        self.page = page;
        self.keep_picker = false;
        #[cfg(target_os = "macos")]
        if page == Page::Settings {
            self.refresh_login(cx);
        }
        window.focus(&self.focus, cx);
        cx.notify();
    }

    fn stage(&mut self, path: PathBuf, window: &mut Window, cx: &mut Context<Self>) {
        self.file_picker_error = false;
        let Some(value) = path.to_str() else {
            self.file_picker_error = true;
            cx.notify();
            return;
        };
        self.go(Page::Home, window, cx);
        stage_path(&path, value, cx);
        cx.notify();
    }

    fn choose_file(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.file_picker {
            return;
        }
        let answer = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: None,
        });
        self.file_picker = true;
        self.file_picker_error = false;
        cx.spawn_in(window, async move |this, cx| {
            let result = answer.await;
            let _ = this.update_in(cx, |this, window, cx| {
                this.file_picker = false;
                match result {
                    Ok(Ok(Some(paths))) => {
                        if let Some(path) = paths.into_iter().next() {
                            this.stage(path, window, cx);
                        }
                    }
                    Ok(Ok(None)) => {}
                    _ => this.file_picker_error = true,
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn header(&self, title: &'static str, t: Theme, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .flex()
            .flex_col()
            .items_start()
            .gap(px(2.0))
            .child(
                t.quiet("back", "Back to Home", "‹  Berang")
                    .on_press(cx.listener(|this, _, window, cx| this.go(Page::Home, window, cx))),
            )
            .child(
                div()
                    .id("title")
                    .role(Role::Heading)
                    .aria_level(1)
                    .aria_label(title)
                    .text_size(px(34.0))
                    .font_weight(FontWeight::EXTRA_BOLD)
                    .child(title),
            )
    }
}

fn read_installed(cx: &App) -> Vec<(Engine, Vec<String>)> {
    let paths = &cx.global::<Shell>().data.paths;
    voices::ENGINES
        .into_iter()
        .map(|engine| (engine, voices::installed(paths, engine)))
        .collect()
}

impl Render for MainWindow {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t = Theme::for_window(window);
        let snapshot = cx.global::<Shell>().snapshot.clone();
        let downloading = snapshot.as_ref().and_then(|s| s.downloading);
        if self.downloading.is_some() && downloading.is_none() {
            self.installed = read_installed(cx);
        }
        self.downloading = downloading;
        if self
            .considered
            .as_ref()
            .is_some_and(|voice| self.has_engine(voice.engine))
        {
            self.considered = None;
        }
        let current = snapshot
            .as_ref()
            .map(|s| s.voice.clone())
            .unwrap_or_else(|| cx.global::<Shell>().data.voice());
        let keep = snapshot.as_ref().map_or_else(
            || cx.global::<Shell>().data.preferences.keep_seconds,
            |s| s.keep_seconds,
        );
        let content = match self.page {
            Page::Home => self
                .home(&current, snapshot.as_ref(), t, cx)
                .into_any_element(),
            Page::Voices => self
                .voices(&current, snapshot.as_ref(), t, cx)
                .into_any_element(),
            Page::Settings => self.settings(keep, t, cx).into_any_element(),
        };
        div()
            .id("main-window")
            .key_context("BerangWindow")
            .track_focus(&self.focus)
            .size_full()
            .overflow_hidden()
            .px(px(20.0))
            .pb(px(16.0))
            .pt(px(match (cfg!(target_os = "macos"), self.page) {
                (true, Page::Home) => 0.0,
                (true, _) => 38.0,
                _ => 16.0,
            }))
            .bg(t.mint)
            .text_color(t.ink)
            .font_weight(FontWeight::SEMIBOLD)
            .when(cfg!(target_os = "macos"), |root| {
                root.font_family(".AppleSystemUIFontRounded")
            })
            .text_size(px(14.0))
            .line_height(px(19.0))
            .when(cfg!(target_os = "macos"), |root| {
                #[cfg(target_os = "macos")]
                let root =
                    root.on_key_down(cx.listener(|this, event: &gpui::KeyDownEvent, _, cx| {
                        this.record(event, cx)
                    }));
                root
            })
            .on_action(cx.listener(|_, _: &Tab, window, cx| window.focus_next(cx)))
            .on_action(cx.listener(|_, _: &BackTab, window, cx| window.focus_prev(cx)))
            .on_action(cx.listener(|this, _: &Back, window, cx| this.go(Page::Home, window, cx)))
            .on_action(
                cx.listener(|this, _: &Settings, window, cx| this.go(Page::Settings, window, cx)),
            )
            .drag_over::<ExternalPaths>(move |style, _, _, _| style.bg(t.edge))
            .on_drag_move::<ExternalPaths>(|drag, window, cx| {
                // GPUI translates file drags after checking input modality.
                if window.last_input_was_keyboard() {
                    let event = drag.event.clone();
                    window.defer(cx, move |window, cx| {
                        window.dispatch_event(gpui::PlatformInput::MouseMove(event), cx);
                    });
                }
            })
            .on_drop(cx.listener(|this, paths: &ExternalPaths, window, cx| {
                if let Some(path) = paths.paths().first() {
                    this.stage(path.clone(), window, cx);
                }
            }))
            .child(content)
    }
}
