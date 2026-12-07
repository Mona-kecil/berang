//! Accessibility API roles and subroles, in the page reader's words. See the table in `berang_text::page`.

use berang_text::page::{Purpose, Role};

pub fn role(ax: Option<&str>) -> Role {
    match ax {
        Some("AXWindow") => Role::Window,
        Some("AXWebArea") => Role::Document,
        Some("AXPage") => Role::Page,
        Some("AXGroup") => Role::Group,
        Some("AXStaticText") => Role::Text,
        Some("AXHeading") => Role::Heading,
        Some("AXList") => Role::List,
        Some("AXListMarker") => Role::ListMarker,
        Some("AXTable") => Role::Table,
        Some("AXTextArea") => Role::TextArea,
        Some("AXImage") => Role::Image,
        Some(
            "AXButton" | "AXPopUpButton" | "AXMenuButton" | "AXTextField" | "AXCheckBox"
            | "AXRadioButton" | "AXComboBox" | "AXMenu" | "AXMenuBar" | "AXToolbar" | "AXScrollBar"
            | "AXSlider" | "AXTabGroup",
        ) => Role::Control,
        _ => Role::Other,
    }
}

pub fn purpose(subrole: Option<&str>) -> Purpose {
    match subrole {
        Some("AXLandmarkMain") => Purpose::Main,
        Some("AXLandmarkNavigation") => Purpose::Navigation,
        Some("AXLandmarkBanner") => Purpose::Banner,
        Some("AXLandmarkContentInfo") => Purpose::ContentInfo,
        Some("AXLandmarkSearch") => Purpose::Search,
        Some("AXLandmarkForm") => Purpose::Form,
        Some("AXLandmarkComplementary") => Purpose::Complementary,
        Some("AXLandmarkRegion") => Purpose::Region,
        Some("AXApplicationDialog" | "AXApplicationAlertDialog") => Purpose::Dialog,
        Some("AXDocumentNote") => Purpose::Note,
        Some("AXDocumentArticle") => Purpose::Article,
        Some("AXPreformattedStyleGroup") => Purpose::Preformatted,
        Some("AXCodeStyleGroup") => Purpose::Code,
        Some("AXSharedDocumentContainer" | "AXPDFPluginSubrole") => Purpose::PdfPages,
        _ => Purpose::None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn maps_content_roles() {
        for (ax, want) in [
            ("AXWindow", Role::Window),
            ("AXWebArea", Role::Document),
            ("AXPage", Role::Page),
            ("AXGroup", Role::Group),
            ("AXStaticText", Role::Text),
            ("AXHeading", Role::Heading),
            ("AXList", Role::List),
            ("AXListMarker", Role::ListMarker),
            ("AXTable", Role::Table),
            ("AXTextArea", Role::TextArea),
            ("AXImage", Role::Image),
        ] {
            assert_eq!(role(Some(ax)), want, "{ax}");
        }
    }

    #[test]
    fn every_control_is_skipped_as_a_control() {
        for ax in [
            "AXButton",
            "AXPopUpButton",
            "AXMenuButton",
            "AXTextField",
            "AXCheckBox",
            "AXRadioButton",
            "AXComboBox",
            "AXMenu",
            "AXMenuBar",
            "AXToolbar",
            "AXScrollBar",
            "AXSlider",
            "AXTabGroup",
        ] {
            assert_eq!(role(Some(ax)), Role::Control, "{ax}");
        }
    }

    /// Links and inline containers keep their text in the paragraph that holds them.
    #[test]
    fn links_and_unknown_roles_are_other() {
        for ax in [
            Some("AXLink"),
            Some("AXScrollArea"),
            Some("AXSplitGroup"),
            None,
        ] {
            assert_eq!(role(ax), Role::Other, "{ax:?}");
        }
    }

    #[test]
    fn maps_landmarks_and_document_roles() {
        for (ax, want) in [
            ("AXLandmarkMain", Purpose::Main),
            ("AXLandmarkNavigation", Purpose::Navigation),
            ("AXLandmarkBanner", Purpose::Banner),
            ("AXLandmarkContentInfo", Purpose::ContentInfo),
            ("AXLandmarkSearch", Purpose::Search),
            ("AXLandmarkForm", Purpose::Form),
            ("AXLandmarkComplementary", Purpose::Complementary),
            ("AXLandmarkRegion", Purpose::Region),
            ("AXApplicationDialog", Purpose::Dialog),
            ("AXApplicationAlertDialog", Purpose::Dialog),
            ("AXDocumentNote", Purpose::Note),
            ("AXDocumentArticle", Purpose::Article),
            ("AXPreformattedStyleGroup", Purpose::Preformatted),
            ("AXCodeStyleGroup", Purpose::Code),
            ("AXSharedDocumentContainer", Purpose::PdfPages),
            ("AXPDFPluginSubrole", Purpose::PdfPages),
        ] {
            assert_eq!(purpose(Some(ax)), want, "{ax}");
        }
        assert_eq!(purpose(Some("AXStandardWindow")), Purpose::None);
        assert_eq!(purpose(None), Purpose::None);
    }
}
