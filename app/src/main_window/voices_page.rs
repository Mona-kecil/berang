use super::theme::edge;
use super::{ButtonPress, MainWindow, Theme};
use crate::{send, voices};
use berang_session::{Command, Engine, Snapshot, Status, Voice, VoiceChoice};
use gpui::{
    App, Context, FontFeatures, FontWeight, InteractiveElement, IntoElement, ParentElement, Role,
    StatefulInteractiveElement, Styled, div, prelude::FluentBuilder as _, px,
};

const GROUPS: &[&str] = &[
    "On this device",
    "American",
    "British",
    "Scottish",
    "Canadian",
    "Characters",
    "More voices",
];

impl MainWindow {
    pub(super) fn has_engine(&self, engine: Engine) -> bool {
        self.installed
            .iter()
            .any(|(item, names)| *item == engine && !names.is_empty())
    }

    pub(super) fn matching_voices(&self, cx: &App) -> Vec<(&'static str, Vec<Voice>)> {
        let search = self.search.read(cx).text().to_lowercase();
        let mut groups: Vec<_> = GROUPS.iter().map(|group| (*group, Vec::new())).collect();
        for (engine, installed) in &self.installed {
            let names = installed.iter().map(String::as_str).collect::<Vec<_>>();
            let names = if names.is_empty() {
                voices::recorded(*engine).collect()
            } else {
                names
            };
            for name in names {
                let voice = Voice {
                    engine: *engine,
                    name: name.into(),
                };
                let group = if !installed.is_empty() {
                    "On this device"
                } else {
                    voices::profile(&voice)
                        .and_then(|profile| profile.group.as_deref())
                        .unwrap_or("More voices")
                };
                let accent = voices::profile(&voice)
                    .and_then(|profile| profile.group.as_deref())
                    .unwrap_or("");
                let haystack = format!(
                    "{name} {accent} {} {}",
                    voices::summary(&voice),
                    voices::engine_name(*engine)
                )
                .to_lowercase();
                if search
                    .split_whitespace()
                    .all(|word| haystack.contains(word))
                {
                    let index = GROUPS
                        .iter()
                        .position(|label| *label == group)
                        .unwrap_or(GROUPS.len() - 1);
                    groups[index].1.push(voice);
                }
            }
        }
        for (_, voices) in &mut groups {
            voices.sort_by_key(|voice| voice.name.to_lowercase());
        }
        groups
    }

    pub(super) fn voices(
        &self,
        current: &Voice,
        snapshot: Option<&Snapshot>,
        t: Theme,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let groups = self.matching_voices(cx);
        let no_match = groups.iter().all(|(_, voices)| voices.is_empty());
        let groups = groups
            .into_iter()
            .filter(|(_, voices)| !voices.is_empty())
            .map(|(group, voices)| {
                div()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .child(
                        div()
                            .id(group)
                            .role(Role::Heading)
                            .aria_level(2)
                            .aria_label(group)
                            .text_size(px(15.0))
                            .font_weight(FontWeight::EXTRA_BOLD)
                            .pt_3()
                            .pb_1()
                            .pl_1()
                            .child(group),
                    )
                    .children(
                        voices
                            .into_iter()
                            .map(|voice| {
                                self.voice_row(voice, current, snapshot, t, cx)
                                    .into_any_element()
                            })
                            .collect::<Vec<_>>(),
                    )
            })
            .collect::<Vec<_>>();
        let show_clear = !self.search.read(cx).text().is_empty();
        div()
            .flex()
            .flex_col()
            .gap_3()
            .size_full()
            .child(self.header("Voices", t, cx))
            .child(
                t.card(12.0, 3.0)
                    .flex()
                    .items_center()
                    .child(div().flex_1().min_w_0().child(self.search.clone()))
                    .when(show_clear, |card| {
                        card.child(
                            t.quiet("clear-search", "Clear search", "×")
                                .mr_1()
                                .on_press(cx.listener(|this, _, window, cx| {
                                    this.search.update(cx, |search, cx| {
                                        search.clear(window, cx);
                                        window.focus(&search.focus, cx);
                                    });
                                })),
                        )
                    }),
            )
            .child(
                div()
                    .id("voice-list")
                    .overflow_y_scroll()
                    .min_h_0()
                    .flex_1()
                    .pb_2()
                    .px_1()
                    .when(no_match, |list| {
                        list.child(
                            div()
                                .pt_5()
                                .text_center()
                                .text_color(t.soft)
                                .child("No voice matches"),
                        )
                    })
                    .children(groups),
            )
    }

    fn voice_row(
        &self,
        voice: Voice,
        current: &Voice,
        snapshot: Option<&Snapshot>,
        t: Theme,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let key = format!("{:?}/{}", voice.engine, voice.name);
        let clip = voices::clip(&voice);
        let name = voices::title(&voice.name);
        let summary = voices::summary(&voice);
        let installed = self.has_engine(voice.engine);
        let chosen = installed && voice == *current;
        let hearing = snapshot.and_then(|s| s.previewing.as_ref()) == Some(&voice);
        let downloading = snapshot.is_some_and(|s| {
            s.downloading == Some(voice.engine)
                && s.downloading_voice.as_deref().unwrap_or(&current.name) == voice.name
        });
        let selected = self.considered.as_ref() == Some(&voice)
            || downloading
            || (self.considered.is_none() && chosen);
        let preview = {
            let voice = voice.clone();
            let clip = clip.clone();
            t.button(
                format!("hear-{key}"),
                if hearing {
                    format!("Stop preview of {name}")
                } else {
                    format!("Hear {name}")
                },
                clip.is_some(),
            )
            .size(px(26.0))
            .rounded_full()
            .text_size(px(10.0))
            .font_weight(FontWeight::EXTRA_BOLD)
            .bg(if hearing {
                t.orange
            } else if selected {
                t.mint
            } else {
                t.card
            })
            .shadow(edge(if hearing { t.orange_edge } else { t.edge }, 2.0))
            .text_color(if hearing {
                gpui::white()
            } else {
                t.teal.into()
            })
            .child(if hearing { "■" } else { "▶" })
            .when(clip.is_some(), |button| {
                button.on_press(move |_, _, cx| {
                    if hearing {
                        send(Command::StopPreview, cx);
                    } else if let Some(clip) = clip.clone() {
                        send(
                            Command::Preview {
                                voice: voice.clone(),
                                clip,
                            },
                            cx,
                        );
                    }
                })
            })
        };
        let select = {
            let voice = voice.clone();
            t.button(
                format!("select-{key}"),
                format!(
                    "{name}, {summary}{}",
                    if chosen { ", your voice" } else { "" }
                ),
                true,
            )
            .aria_selected(selected)
            .min_w_0()
            .flex_1()
            .gap_2()
            .justify_start()
            .rounded(px(8.0))
            .py_1()
            .px_1()
            .hover(move |style| style.text_color(t.teal))
            .on_press(cx.listener(move |this, _, _, cx| {
                if installed {
                    this.considered = None;
                    send(Command::SelectVoice(voice.clone()), cx);
                } else {
                    this.considered = Some(voice.clone());
                }
                cx.notify();
            }))
            .child(
                div()
                    .flex_shrink_0()
                    .text_size(px(14.0))
                    .font_weight(FontWeight::EXTRA_BOLD)
                    .child(name),
            )
            .child(
                div()
                    .flex_1()
                    .truncate()
                    .text_size(px(12.5))
                    .font_weight(FontWeight::BOLD)
                    .text_color(t.soft)
                    .child(summary),
            )
            .when(chosen, |button| {
                button.child(div().text_color(t.teal).child("✓"))
            })
        };
        div()
            .rounded(px(14.0))
            .when(selected, |row| {
                row.bg(t.card).shadow(edge(t.edge, 3.0)).my_1()
            })
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(9.0))
                    .px(px(5.0))
                    .py_1()
                    .child(preview)
                    .child(select),
            )
            .when(!installed && selected, |row| {
                row.child(self.download(voice, downloading, snapshot, t, cx))
            })
    }

    fn download(
        &self,
        voice: Voice,
        downloading: bool,
        snapshot: Option<&Snapshot>,
        t: Theme,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let failure = snapshot
            .and_then(|s| s.download_error.as_ref())
            .filter(|e| e.engine == voice.engine);
        let paths = &cx.global::<crate::Shell>().data.paths;
        let mb = paths.download_size(voice.engine) / 1_000_000;
        let controls = if downloading {
            let percent = snapshot
                .and_then(|s| s.download)
                .unwrap_or_default()
                .clamp(0.0, 1.0)
                * 100.0;
            div()
                .id("download-progress")
                .role(Role::ProgressIndicator)
                .aria_label("Voice download")
                .aria_numeric_value(percent)
                .aria_min_numeric_value(0.0)
                .aria_max_numeric_value(100.0)
                .flex()
                .items_center()
                .gap_2()
                .text_color(t.orange)
                .child(
                    div()
                        .h(px(4.0))
                        .w(px(68.0))
                        .rounded_full()
                        .bg(t.mint)
                        .child(
                            div()
                                .size_full()
                                .w(px(68.0 * percent as f32 / 100.0))
                                .rounded_full()
                                .bg(t.orange),
                        ),
                )
                .child(
                    div()
                        .font_features(FontFeatures(std::sync::Arc::new(vec![("tnum".into(), 1)])))
                        .child(format!("{percent:.0}%")),
                )
                .into_any_element()
        } else {
            let idle = snapshot.is_none_or(|s| matches!(s.status, Status::Idle | Status::Failed));
            t.chunky(
                "download",
                if failure.is_some() {
                    "Retry"
                } else {
                    "Download"
                },
                true,
                idle,
            )
            .when(idle, |button| {
                button.on_press(cx.listener(move |_, _, _, cx| {
                    send(
                        Command::Download {
                            engine: voice.engine,
                            then: Some(VoiceChoice::Silent(voice.clone())),
                        },
                        cx,
                    );
                }))
            })
            .into_any_element()
        };
        div()
            .pl(px(40.0))
            .pr_3()
            .pb_3()
            .flex()
            .flex_col()
            .gap_2()
            .child(
                div()
                    .flex()
                    .justify_between()
                    .items_center()
                    .child(
                        div()
                            .text_color(t.soft)
                            .text_size(px(12.5))
                            .font_weight(FontWeight::BOLD)
                            .child(format!("{mb} MB")),
                    )
                    .child(controls),
            )
            .when_some(failure, |area, failure| {
                area.child(t.error(failure.message.clone()))
            })
    }
}
