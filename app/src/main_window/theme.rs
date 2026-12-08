use std::rc::Rc;

#[cfg(any(target_os = "macos", target_os = "windows"))]
use gpui::Toggled;
use gpui::prelude::FluentBuilder as _;
use gpui::{
    AccessibleAction, App, BoxShadow, Div, ElementId, FontWeight, InteractiveElement, IntoElement,
    ParentElement, Rgba, Role, SharedString, Stateful, StatefulInteractiveElement, Styled, Window,
    WindowAppearance, div, point, px, rgb, rgba,
};

#[derive(Clone, Copy)]
pub struct Theme {
    pub mint: Rgba,
    pub card: Rgba,
    pub edge: Rgba,
    pub ink: Rgba,
    pub soft: Rgba,
    pub teal: Rgba,
    pub alert: Rgba,
    pub orange: Rgba,
    pub orange_edge: Rgba,
    pub glass: Rgba,
    pub hair: Rgba,
    pub floating_shadow: Rgba,
}

impl Theme {
    pub fn for_window(window: &Window) -> Self {
        let dark = matches!(
            window.appearance(),
            WindowAppearance::Dark | WindowAppearance::VibrantDark
        );
        let color = |light, night| rgb(if dark { night } else { light });
        Self {
            mint: color(0xDFF3EF, 0x0F2B2A),
            card: color(0xFFFFFF, 0x173B3A),
            edge: color(0xB7DCD6, 0x0A1F1E),
            ink: color(0x123B3A, 0xE4F3F0),
            soft: color(0x4D7C79, 0x9CC4BF),
            teal: color(0x0F7D7A, 0x3FB8B2),
            alert: color(0xB42318, 0xFF8A80),
            orange: rgb(0xE0661F),
            orange_edge: rgb(0xA74B16),
            glass: rgba(if dark { 0x5F5F5FFA } else { 0xF6F6F4F5 }),
            hair: rgba(if dark { 0xFFFFFF1F } else { 0x123B3A1F }),
            floating_shadow: rgba(if dark { 0x00000066 } else { 0x123B3A2E }),
        }
    }

    pub fn card(self, radius: f32, depth: f32) -> Div {
        div()
            .rounded(px(radius))
            .bg(self.card)
            .shadow(edge(self.edge, depth))
    }

    pub fn button(
        self,
        id: impl Into<ElementId>,
        label: impl Into<SharedString>,
        enabled: bool,
    ) -> Stateful<Div> {
        div()
            .id(id)
            .role(Role::Button)
            .aria_label(label)
            .flex()
            .items_center()
            .justify_center()
            .border_1()
            .border_color(gpui::transparent_black())
            .focus_visible(move |style| style.border_color(self.teal))
            .when(enabled, |button| {
                button.focusable().tab_stop(true).cursor_pointer()
            })
            .when(!enabled, |button| button.opacity(0.4))
    }

    /// A switch, which reads as on or off to assistive technology.
    #[cfg(any(target_os = "macos", target_os = "windows"))]
    pub fn switch(
        self,
        id: impl Into<ElementId>,
        label: impl Into<SharedString>,
        on: bool,
    ) -> Stateful<Div> {
        self.button(id, label, true)
            .role(Role::Switch)
            .aria_toggled(if on { Toggled::True } else { Toggled::False })
            .flex_none()
            .w(px(42.0))
            .h(px(24.0))
            .p(px(2.0))
            .rounded(px(12.0))
            .bg(if on { self.teal } else { self.edge })
            .when(on, |track| track.justify_end())
            .when(!on, |track| track.justify_start())
            .child(div().size(px(18.0)).rounded(px(9.0)).bg(gpui::white()))
    }

    pub fn quiet(
        self,
        id: &'static str,
        label: &'static str,
        content: &'static str,
    ) -> Stateful<Div> {
        self.button(id, label, true)
            .rounded(px(6.0))
            .px_2()
            .py_1()
            .font_weight(FontWeight::BOLD)
            .text_size(px(14.0))
            .text_color(self.soft)
            .hover(move |style| style.text_color(self.ink))
            .active(|style| style.opacity(0.7))
            .child(content)
    }

    pub fn chunky(
        self,
        id: &'static str,
        label: &'static str,
        compact: bool,
        enabled: bool,
    ) -> Stateful<Div> {
        self.button(id, label, enabled)
            .rounded(px(if compact { 9.0 } else { 11.0 }))
            .px(px(if compact { 13.0 } else { 18.0 }))
            .py(px(if compact { 6.0 } else { 10.0 }))
            .font_weight(FontWeight::EXTRA_BOLD)
            .text_size(px(if compact { 13.0 } else { 15.0 }))
            .text_color(gpui::white())
            .bg(self.orange)
            .shadow(edge(self.orange_edge, 3.0))
            .when(enabled, |button| {
                button.active(move |style| style.shadow(edge(self.orange_edge, 1.0)))
            })
            .child(label)
    }

    pub fn error(self, message: impl Into<SharedString>) -> impl IntoElement {
        let message = message.into();
        div()
            .id("error")
            .role(Role::Alert)
            .aria_label(message.clone())
            .text_size(px(12.0))
            .text_color(self.alert)
            .child(message)
    }
}

pub fn edge(color: Rgba, depth: f32) -> Vec<BoxShadow> {
    vec![BoxShadow {
        color: color.into(),
        offset: point(px(0.0), px(depth)),
        blur_radius: px(0.0),
        inset: false,
        spread_radius: px(0.0),
    }]
}

pub trait ButtonPress {
    fn on_press(self, action: impl Fn(&(), &mut Window, &mut App) + 'static) -> Self;
}

impl ButtonPress for Stateful<Div> {
    fn on_press(self, action: impl Fn(&(), &mut Window, &mut App) + 'static) -> Self {
        let action = Rc::new(action);
        let access_action = action.clone();
        self.on_click(move |_, window, cx| action(&(), window, cx))
            .on_a11y_action(AccessibleAction::Click, move |_, window, cx| {
                access_action(&(), window, cx)
            })
    }
}
