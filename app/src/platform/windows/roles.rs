use berang_text::page::{Purpose, Role};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Control {
    Window,
    Document,
    Group,
    Text,
    Link,
    List,
    Table,
    Edit,
    Image,
    Widget,
    #[default]
    Other,
}

#[derive(Clone, Copy, Debug, Default)]
pub enum Landmark {
    Main,
    Navigation,
    Search,
    Form,
    #[default]
    Other,
}

pub fn role(control: Control, aria: &str, heading: bool, password: bool, editor: bool) -> Role {
    if password || control == Control::Widget {
        return Role::Control;
    }
    if editor {
        return Role::TextArea;
    }
    if heading || aria == "heading" {
        return Role::Heading;
    }
    match (control, aria) {
        (_, "listmarker") => Role::ListMarker,
        (Control::Window, _) => Role::Window,
        (Control::Document, _) => Role::Document,
        (Control::Group, _) | (_, "paragraph" | "listitem") => Role::Group,
        (Control::Text, _) => Role::Text,
        (Control::List, _) => Role::List,
        (Control::Table, _) => Role::Table,
        (Control::Edit, _) => Role::Control,
        (Control::Image, _) => Role::Image,
        (Control::Link | Control::Other, _) => Role::Other,
        // Widgets were handled before applying heading or editor roles.
        (Control::Widget, _) => Role::Control,
    }
}

pub fn purpose(aria: &str, landmark: Landmark, dialog: bool) -> Purpose {
    if dialog {
        return Purpose::Dialog;
    }
    match aria {
        "main" => Purpose::Main,
        "navigation" => Purpose::Navigation,
        "banner" => Purpose::Banner,
        "contentinfo" => Purpose::ContentInfo,
        "search" => Purpose::Search,
        "form" => Purpose::Form,
        "complementary" => Purpose::Complementary,
        "region" => Purpose::Region,
        "dialog" | "alertdialog" => Purpose::Dialog,
        "note" => Purpose::Note,
        "article" => Purpose::Article,
        "code" => Purpose::Code,
        _ => match landmark {
            Landmark::Main => Purpose::Main,
            Landmark::Navigation => Purpose::Navigation,
            Landmark::Search => Purpose::Search,
            Landmark::Form => Purpose::Form,
            Landmark::Other => Purpose::None,
        },
    }
}
