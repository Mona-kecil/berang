//! Editable GPUI text fields, using the same input-handler interface as GPUI's input example.

use std::ops::Range;

use gpui::{
    App, Bounds, ClipboardItem, Context, CursorStyle, Element, ElementId, ElementInputHandler,
    Entity, EntityInputHandler, FocusHandle, GlobalElementId, Hsla, InteractiveElement,
    IntoElement, KeyDownEvent, LayoutId, MouseButton, ParentElement, Pixels, Point, Render,
    StatefulInteractiveElement, Style, Styled, TextRun, UTF16Selection, UnderlineStyle, Window,
    WrappedLine, div, fill, point, px, relative, size,
};
use unicode_segmentation::UnicodeSegmentation as _;

use super::theme::Theme;

pub struct Input {
    pub focus: FocusHandle,
    text: String,
    label: &'static str,
    placeholder: &'static str,
    multiline: bool,
    anchor: usize,
    caret: usize,
    marked: Option<Range<usize>>,
    selecting: bool,
    layout: Option<Layout>,
    scroll: Pixels,
    follow_caret: bool,
}

pub struct Edited;
impl gpui::EventEmitter<Edited> for Input {}

impl Input {
    pub fn new(
        label: &'static str,
        placeholder: &'static str,
        multiline: bool,
        cx: &mut Context<Self>,
    ) -> Self {
        Self {
            focus: cx.focus_handle().tab_stop(true),
            text: String::new(),
            label,
            placeholder,
            multiline,
            anchor: 0,
            caret: 0,
            marked: None,
            selecting: false,
            layout: None,
            scroll: px(0.0),
            follow_caret: false,
        }
    }

    pub fn text(&self) -> &str {
        &self.text
    }

    pub fn clear(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.replace_text_in_range(Some(0..self.text.encode_utf16().count()), "", window, cx);
    }

    fn selection(&self) -> Range<usize> {
        self.anchor.min(self.caret)..self.anchor.max(self.caret)
    }

    fn as_utf16(&self, range: Range<usize>) -> Range<usize> {
        self.text[..range.start].encode_utf16().count()
            ..self.text[..range.end].encode_utf16().count()
    }

    fn as_bytes(&self, range: Range<usize>) -> Range<usize> {
        let end = byte_offset(&self.text, range.end);
        byte_offset(&self.text, range.start).min(end)..end
    }

    fn move_caret(&mut self, to: usize, extend: bool, window: &Window, cx: &mut Context<Self>) {
        self.caret = to;
        if !extend {
            self.anchor = to;
        }
        self.follow_caret = true;
        window.notify_text_selection_changed(&self.focus);
        cx.notify();
    }

    fn before(&self, byte: usize) -> usize {
        self.text[..byte]
            .grapheme_indices(true)
            .next_back()
            .map_or(0, |(i, _)| i)
    }

    fn after(&self, byte: usize) -> usize {
        self.text[byte..]
            .graphemes(true)
            .next()
            .map_or(byte, |s| byte + s.len())
    }

    fn mouse_index(&self, at: Point<Pixels>) -> usize {
        self.layout.as_ref().map_or(0, |layout| {
            let index = layout.index(at - layout.origin, self.text.len());
            self.text.floor_char_boundary(index)
        })
    }

    fn key_down(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        if !self.focus.is_focused(window) {
            return;
        }
        let key = event.keystroke.key.as_str();
        let mods = event.keystroke.modifiers;
        let selection = self.selection();
        let shortcut = if cfg!(target_os = "macos") {
            mods.platform
        } else {
            mods.control
        };
        if shortcut && !mods.alt {
            match key {
                "a" => {
                    self.anchor = 0;
                    self.move_caret(self.text.len(), true, window, cx);
                }
                "c" | "x" => {
                    if !selection.is_empty() {
                        cx.write_to_clipboard(ClipboardItem::new_string(
                            self.text[selection].to_owned(),
                        ));
                        if key == "x" {
                            self.replace_text_in_range(None, "", window, cx);
                        }
                    }
                }
                "v" => {
                    if let Some(text) = cx.read_from_clipboard().and_then(|item| item.text()) {
                        self.replace_text_in_range(None, &text, window, cx);
                    }
                }
                _ => return,
            }
            cx.stop_propagation();
            return;
        }
        if mods.alt || mods.control || mods.platform || self.marked.is_some() {
            return;
        }

        let new_caret = match key {
            "left" if !mods.shift && !selection.is_empty() => selection.start,
            "right" if !mods.shift && !selection.is_empty() => selection.end,
            "left" => self.before(self.caret),
            "right" => self.after(self.caret),
            "up" | "down" if self.multiline => {
                let Some(layout) = self.layout.as_ref() else {
                    return;
                };
                let caret = layout.position(self.caret);
                let y = if key == "up" {
                    -layout.height
                } else {
                    layout.height
                };
                layout.index(caret + point(px(0.0), y), self.text.len())
            }
            "home" => self.text[..self.caret].rfind('\n').map_or(0, |i| i + 1),
            "end" => self.text[self.caret..]
                .find('\n')
                .map_or(self.text.len(), |i| self.caret + i),
            "backspace" | "delete" => {
                let selection = if selection.is_empty() {
                    if key == "backspace" {
                        self.before(self.caret)..self.caret
                    } else {
                        self.caret..self.after(self.caret)
                    }
                } else {
                    selection
                };
                self.replace_text_in_range(Some(self.as_utf16(selection)), "", window, cx);
                cx.stop_propagation();
                return;
            }
            "enter" if self.multiline => {
                self.replace_text_in_range(None, "\n", window, cx);
                cx.stop_propagation();
                return;
            }
            _ => return,
        };
        self.move_caret(new_caret, mods.shift, window, cx);
        cx.stop_propagation();
    }

    fn replace(&mut self, range: Option<Range<usize>>, new: &str) -> Range<usize> {
        let selected = range
            .map(|range| self.as_bytes(range))
            .or(self.marked.take())
            .unwrap_or_else(|| self.selection());
        let new = new.replace("\r\n", "\n").replace('\r', "\n");
        let new = if self.multiline {
            new
        } else {
            new.replace('\n', " ")
        };
        let start = selected.start;
        self.text.replace_range(selected, &new);
        self.caret = start + new.len();
        self.anchor = self.caret;
        self.marked = None;
        self.follow_caret = true;
        start..self.caret
    }
}

fn byte_offset(text: &str, mut utf16: usize) -> usize {
    for (index, c) in text.char_indices() {
        if utf16 < c.len_utf16() {
            return index;
        }
        utf16 -= c.len_utf16();
    }
    text.len()
}

impl EntityInputHandler for Input {
    fn text_for_range(
        &mut self,
        range: Range<usize>,
        actual: &mut Option<Range<usize>>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<String> {
        let range = self.as_bytes(range);
        *actual = Some(self.as_utf16(range.clone()));
        Some(self.text[range].to_owned())
    }

    fn selected_text_range(
        &mut self,
        _: bool,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<UTF16Selection> {
        Some(UTF16Selection {
            range: self.as_utf16(self.selection()),
            reversed: self.caret < self.anchor,
        })
    }

    fn set_selected_text_range(
        &mut self,
        range: Range<usize>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let range = self.as_bytes(range);
        self.anchor = range.start;
        self.move_caret(range.end, true, window, cx);
    }

    fn text_length_utf16(&mut self, _: &mut Window, _: &mut Context<Self>) -> Option<usize> {
        Some(self.text.encode_utf16().count())
    }

    fn marked_text_range(&self, _: &mut Window, _: &mut Context<Self>) -> Option<Range<usize>> {
        self.marked.clone().map(|range| self.as_utf16(range))
    }

    fn unmark_text(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.marked = None;
        window.notify_text_input_changed(&self.focus);
        cx.notify();
    }

    fn replace_text_in_range(
        &mut self,
        range: Option<Range<usize>>,
        new: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.replace(range, new);
        window.notify_text_input_changed(&self.focus);
        cx.emit(Edited);
        cx.notify();
    }

    fn replace_and_mark_text_in_range(
        &mut self,
        range: Option<Range<usize>>,
        new: &str,
        selected: Option<Range<usize>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let inserted = self.replace(range, new);
        if let Some(selected) = selected {
            let added = &self.text[inserted.clone()];
            self.anchor = inserted.start + byte_offset(added, selected.start);
            self.caret = inserted.start + byte_offset(added, selected.end);
        }
        self.marked = (!inserted.is_empty()).then_some(inserted);
        window.notify_text_input_changed(&self.focus);
        cx.emit(Edited);
        cx.notify();
    }

    fn bounds_for_range(
        &mut self,
        range: Range<usize>,
        _: Bounds<Pixels>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<Bounds<Pixels>> {
        let layout = self.layout.as_ref()?;
        let range = self.as_bytes(range);
        let start = layout.position(range.start);
        let end = layout.position(range.end);
        let width = if end.y == start.y {
            (end.x - start.x).abs()
        } else {
            px(1.0)
        };
        Some(Bounds::new(
            layout.origin + start,
            size(width.max(px(1.0)), layout.height),
        ))
    }

    fn character_index_for_point(
        &mut self,
        at: Point<Pixels>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<usize> {
        self.layout.as_ref()?;
        Some(self.text[..self.mouse_index(at)].encode_utf16().count())
    }
}

struct Layout {
    // Each logical line retains GPUI's visual wraps and glyph positions.
    lines: Vec<(usize, Pixels, WrappedLine)>,
    height: Pixels,
    origin: Point<Pixels>,
    content_height: Pixels,
    viewport: Bounds<Pixels>,
}

impl Layout {
    fn index(&self, at: Point<Pixels>, len: usize) -> usize {
        if at.y < px(0.0) {
            return 0;
        }
        if at.y >= self.content_height {
            return len;
        }
        let (start, y, line) = self
            .lines
            .iter()
            .rev()
            .find(|(_, y, _)| *y <= at.y)
            .unwrap();
        let local = point(at.x, at.y - *y);
        let byte = line
            .closest_index_for_position(local, self.height)
            .unwrap_or_else(|boundary| boundary);
        (*start + byte).min(len)
    }

    fn position(&self, index: usize) -> Point<Pixels> {
        self.lines
            .iter()
            .rev()
            .find(|(start, _, _)| *start <= index)
            .and_then(|(start, y, line)| {
                line.position_for_index(index - *start, self.height)
                    .map(|at| at + point(px(0.0), *y))
            })
            .unwrap_or_default()
    }

    fn max_scroll(&self) -> Pixels {
        (self.content_height - self.viewport.size.height).max(px(0.0))
    }
}

struct TextSurface(Entity<Input>);

impl Element for TextSurface {
    type RequestLayoutState = ();
    type PrepaintState = (Layout, Pixels);

    fn id(&self) -> Option<ElementId> {
        None
    }
    fn source_location(&self) -> Option<&'static std::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&gpui::InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, ()) {
        let style = Style {
            size: size(relative(1.0).into(), relative(1.0).into()),
            ..Style::default()
        };
        (window.request_layout(style, [], cx), ())
    }

    fn prepaint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&gpui::InspectorElementId>,
        viewport: Bounds<Pixels>,
        _: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) -> Self::PrepaintState {
        let input = self.0.read(cx);
        let theme = Theme::for_window(window);
        let style = window.text_style();
        let font_size = style.font_size.to_pixels(window.rem_size());
        let text: gpui::SharedString = if input.text.is_empty() {
            input.placeholder.into()
        } else {
            input.text.clone().into()
        };
        let selection = input.selection();
        let marked = input.marked.clone().unwrap_or_default();
        let mut edges = [
            0,
            selection.start,
            selection.end,
            marked.start,
            marked.end,
            text.len(),
        ];
        edges.sort_unstable();
        let runs: Vec<TextRun> = edges
            .windows(2)
            .filter(|e| e[0] < e[1])
            .map(|e| TextRun {
                len: e[1] - e[0],
                font: style.font(),
                color: if input.text.is_empty() {
                    theme.soft.into()
                } else {
                    style.color
                },
                background_color: (!selection.is_empty() && selection.contains(&e[0])).then(|| {
                    Hsla {
                        a: 0.24,
                        ..theme.teal.into()
                    }
                }),
                underline: marked.contains(&e[0]).then_some(UnderlineStyle {
                    color: Some(style.color),
                    thickness: px(1.0),
                    wavy: false,
                }),
                strikethrough: None,
            })
            .collect();
        let height = window.line_height();
        let width = input.multiline.then_some(viewport.size.width);
        let mut index = 0;
        let mut y = px(0.0);
        let lines: Vec<_> = window
            .text_system()
            .shape_text(text, font_size, &runs, width, None)
            .unwrap_or_default()
            .into_iter()
            .map(|line| {
                let start = index;
                let top = y;
                index += line.len() + 1;
                y += line.size(height).height;
                (start, top, line)
            })
            .collect();
        let mut layout = Layout {
            lines,
            height,
            origin: viewport.origin,
            content_height: y,
            viewport,
        };
        let caret = layout.position(input.caret);
        let mut scroll = input.scroll;
        if input.follow_caret {
            scroll = scroll
                .min(caret.y)
                .max(caret.y + height - viewport.size.height);
        }
        scroll = scroll.clamp(px(0.0), layout.max_scroll());
        layout.origin.y -= scroll;
        if !input.multiline {
            layout.origin.x -= (caret.x + px(2.0) - viewport.size.width).max(px(0.0));
        }
        (layout, scroll)
    }

    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&gpui::InspectorElementId>,
        bounds: Bounds<Pixels>,
        _: &mut (),
        state: &mut Self::PrepaintState,
        window: &mut Window,
        cx: &mut App,
    ) {
        let (layout, scroll) = state;
        let input = self.0.read(cx);
        let focus = input.focus.clone();
        let caret = layout.position(input.caret);
        let empty_selection = input.selection().is_empty();
        window.handle_input(&focus, ElementInputHandler::new(bounds, self.0.clone()), cx);
        window.with_content_mask(Some(gpui::ContentMask { bounds }), |window| {
            for (_, y, line) in &layout.lines {
                let origin = layout.origin + point(px(0.0), *y);
                if origin.y + line.size(layout.height).height < bounds.top()
                    || origin.y >= bounds.bottom()
                {
                    continue;
                }
                let _ = line.paint_background(
                    origin,
                    layout.height,
                    gpui::TextAlign::Left,
                    None,
                    window,
                    cx,
                );
                let _ = line.paint(
                    origin,
                    layout.height,
                    gpui::TextAlign::Left,
                    None,
                    window,
                    cx,
                );
            }
            if empty_selection && focus.is_focused(window) {
                let tint = Theme::for_window(window).teal;
                window.paint_quad(fill(
                    Bounds::new(layout.origin + caret, size(px(1.5), layout.height)),
                    tint,
                ));
            }
        });
        self.0.update(cx, |input, _| {
            input.scroll = *scroll;
            input.follow_caret = false;
            input.layout = Some(Layout {
                lines: std::mem::take(&mut layout.lines),
                ..*layout
            });
        });
    }
}

impl Render for Input {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = Theme::for_window(window);
        div()
            .id(self.label)
            .w_full()
            .h(px(if self.multiline { 148.0 } else { 34.0 }))
            .role(if self.multiline {
                gpui::Role::MultilineTextInput
            } else {
                gpui::Role::TextInput
            })
            .aria_label(self.label)
            .aria_value(self.text.clone())
            .aria_placeholder(self.placeholder)
            .track_focus(&self.focus)
            .tab_stop(true)
            .cursor(CursorStyle::IBeam)
            .line_height(px(19.0))
            .text_size(px(14.0))
            .px(px(13.0))
            .py(px(6.0))
            .border_1()
            .border_color(theme.card)
            .rounded(px(12.0))
            .focus_visible(move |style| style.border_color(theme.teal))
            .on_key_down(cx.listener(Self::key_down))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|input, event: &gpui::MouseDownEvent, window, cx| {
                    window.focus(&input.focus, cx);
                    input.selecting = true;
                    input.move_caret(
                        input.mouse_index(event.position),
                        event.modifiers.shift,
                        window,
                        cx,
                    );
                }),
            )
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|input, _, _, _| input.selecting = false),
            )
            .on_mouse_up_out(
                MouseButton::Left,
                cx.listener(|input, _, _, _| input.selecting = false),
            )
            .on_mouse_move(
                cx.listener(|input, event: &gpui::MouseMoveEvent, window, cx| {
                    if input.selecting {
                        input.move_caret(input.mouse_index(event.position), true, window, cx);
                    }
                }),
            )
            .on_scroll(cx.listener(|input, event: &gpui::ScrollEvent, _, cx| {
                if input.multiline
                    && let Some(layout) = &input.layout
                {
                    input.follow_caret = false;
                    input.scroll = (input.scroll - event.delta.pixel_delta(layout.height).y)
                        .clamp(px(0.0), layout.max_scroll());
                    cx.notify();
                }
            }))
            .child(TextSurface(cx.entity()))
    }
}
