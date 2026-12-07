use gpui::App;

pub fn text(cx: &App) -> Option<String> {
    cx.read_from_clipboard().and_then(|item| item.text())
}
