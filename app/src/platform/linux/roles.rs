use atspi::{Role as Atspi, State, StateSet};
use berang_text::page::{Purpose, Role};

pub fn role(role: Atspi, states: StateSet) -> Role {
    match role {
        Atspi::Frame | Atspi::Window | Atspi::InternalFrame => Role::Window,
        Atspi::DocumentWeb
        | Atspi::DocumentFrame
        | Atspi::DocumentText
        | Atspi::DocumentEmail
        | Atspi::DocumentPresentation => Role::Document,
        Atspi::Page => Role::Page,
        Atspi::Text | Atspi::Entry if states.contains(State::MultiLine) => Role::TextArea,
        Atspi::Text | Atspi::Static | Atspi::Label => Role::Text,
        Atspi::Heading => Role::Heading,
        Atspi::List | Atspi::DescriptionList => Role::List,
        Atspi::Table | Atspi::TreeTable => Role::Table,
        Atspi::Image | Atspi::Icon | Atspi::ImageMap => Role::Image,
        Atspi::Button
        | Atspi::PushButtonMenu
        | Atspi::ToggleButton
        | Atspi::RadioButton
        | Atspi::CheckBox
        | Atspi::Menu
        | Atspi::MenuBar
        | Atspi::MenuItem
        | Atspi::CheckMenuItem
        | Atspi::RadioMenuItem
        | Atspi::PopupMenu
        | Atspi::ToolBar
        | Atspi::ToolTip
        | Atspi::PageTab
        | Atspi::PageTabList
        | Atspi::ScrollBar
        | Atspi::Slider
        | Atspi::SpinButton
        | Atspi::ComboBox
        | Atspi::Entry
        | Atspi::PasswordText
        | Atspi::StatusBar
        | Atspi::ProgressBar
        | Atspi::Separator => Role::Control,
        Atspi::Panel
        | Atspi::Section
        | Atspi::Grouping
        | Atspi::Paragraph
        | Atspi::Landmark
        | Atspi::Article
        | Atspi::BlockQuote
        | Atspi::Filler
        | Atspi::ScrollPane
        | Atspi::Viewport
        | Atspi::RootPane
        | Atspi::SplitPane => Role::Group,
        _ => Role::Other,
    }
}

pub fn purpose(role: Atspi, xml_roles: &str, tag: &str) -> Purpose {
    for name in xml_roles.split_whitespace() {
        let purpose = match name {
            "main" => Purpose::Main,
            "navigation" => Purpose::Navigation,
            "banner" => Purpose::Banner,
            "contentinfo" => Purpose::ContentInfo,
            "search" => Purpose::Search,
            "form" => Purpose::Form,
            "complementary" => Purpose::Complementary,
            "region" => Purpose::Region,
            "dialog" | "alertdialog" | "alert" => Purpose::Dialog,
            "note" => Purpose::Note,
            "article" => Purpose::Article,
            "code" => Purpose::Code,
            _ => continue,
        };
        return purpose;
    }
    match (role, tag) {
        (_, "pre") => Purpose::Preformatted,
        (_, "code") => Purpose::Code,
        (Atspi::Article, _) => Purpose::Article,
        (Atspi::Form, _) => Purpose::Form,
        (Atspi::Dialog | Atspi::Alert, _) => Purpose::Dialog,
        (Atspi::Footnote | Atspi::Comment, _) => Purpose::Note,
        _ => Purpose::None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn editable_content_and_chrome_have_distinct_roles() {
        assert_eq!(
            role(Atspi::Text, StateSet::new(State::MultiLine)),
            Role::TextArea
        );
        assert_eq!(role(Atspi::Entry, StateSet::empty()), Role::Control);
        assert_eq!(
            role(Atspi::PasswordText, StateSet::new(State::MultiLine)),
            Role::Control
        );
        assert_eq!(role(Atspi::Link, StateSet::empty()), Role::Other);
        assert_eq!(role(Atspi::Paragraph, StateSet::empty()), Role::Group);
    }

    #[test]
    fn landmarks_and_code_use_nonlocalized_attributes() {
        assert_eq!(
            purpose(Atspi::Landmark, "navigation", "nav"),
            Purpose::Navigation
        );
        assert_eq!(purpose(Atspi::Section, "", "pre"), Purpose::Preformatted);
        assert_eq!(purpose(Atspi::Article, "", ""), Purpose::Article);
    }
}
