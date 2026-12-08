use anyhow::Result;
use berang_text::page::start::{Rect, StartPoint, TextRange};
use berang_text::page::{self, Purpose, Role, ViewportKind};
use berang_voice::audio::Gate;

use super::roles::{self, Control, Landmark};
use super::source::{CachedNode, Properties, Source};

#[derive(Clone, Default)]
struct Node {
    props: Properties,
    children: Vec<Node>,
    editor_text: Option<&'static str>,
    visible: Option<TextRange>,
}

impl CachedNode for Node {
    fn properties(&self) -> Properties {
        self.props.clone()
    }

    fn children(&self) -> Result<Vec<Self>> {
        Ok(self.children.clone())
    }

    fn editor_text(&self) -> Option<String> {
        self.editor_text.map(str::to_owned)
    }

    fn editor_ranges(&self) -> (Option<TextRange>, Option<TextRange>) {
        (self.visible, None)
    }
}

fn node(control: Control, children: Vec<Node>) -> Node {
    Node {
        props: Properties {
            control,
            ..Properties::default()
        },
        children,
        ..Node::default()
    }
}

fn paragraph(name: &str, y: Option<f64>) -> Node {
    let mut text = node(Control::Text, vec![]);
    text.props.name = name.to_string();
    text.props.bounds = y.map(|y| Rect {
        x: 0.0,
        y,
        width: 400.0,
        height: 40.0,
    });
    text.props.offscreen = y.is_none();
    node(Control::Group, vec![text])
}

#[test]
fn maps_uia_roles_and_landmarks() {
    for (control, aria, heading, password, editor, expected) in [
        (
            Control::Document,
            "document",
            false,
            false,
            false,
            Role::Document,
        ),
        (Control::Text, "", true, false, false, Role::Heading),
        (
            Control::Group,
            "heading",
            false,
            false,
            false,
            Role::Heading,
        ),
        (Control::Edit, "textbox", false, false, true, Role::TextArea),
        (Control::Edit, "textbox", false, true, true, Role::Control),
        (Control::Edit, "textbox", false, false, false, Role::Control),
        (Control::Link, "link", false, false, false, Role::Other),
        (Control::List, "list", false, false, false, Role::List),
        (Control::Table, "table", false, false, false, Role::Table),
        (Control::Image, "img", false, false, false, Role::Image),
        (
            Control::Other,
            "listmarker",
            false,
            false,
            false,
            Role::ListMarker,
        ),
    ] {
        assert_eq!(
            roles::role(control, aria, heading, password, editor),
            expected
        );
    }
    assert_eq!(roles::purpose("", Landmark::Main, false), Purpose::Main);
    assert_eq!(roles::purpose("", Landmark::Search, false), Purpose::Search);
    assert_eq!(roles::purpose("", Landmark::Form, false), Purpose::Form);
    assert_eq!(
        roles::purpose("banner", Landmark::Other, false),
        Purpose::Banner
    );
    assert_eq!(
        roles::purpose("article", Landmark::Other, false),
        Purpose::Article
    );
    assert_eq!(roles::purpose("", Landmark::Other, true), Purpose::Dialog);
}

#[test]
fn reads_the_visible_browser_paragraph_and_skips_chrome() {
    let mut nav = node(
        Control::Group,
        vec![paragraph("Article navigation", Some(100.0))],
    );
    nav.props.landmark = Landmark::Navigation;
    let mut heading = node(Control::Text, vec![]);
    heading.props.heading = true;
    heading.props.name = "Otters".into();
    let mut doc = node(
        Control::Document,
        vec![
            heading,
            nav,
            paragraph("Earlier paragraph", None),
            paragraph("Visible article paragraph", Some(105.0)),
            paragraph("Later paragraph", None),
        ],
    );
    doc.props.bounds = Some(Rect {
        x: 0.0,
        y: 100.0,
        width: 400.0,
        height: 200.0,
    });
    let root = node(
        Control::Window,
        vec![
            node(
                Control::Widget,
                vec![paragraph("Browser toolbar", Some(0.0))],
            ),
            doc,
        ],
    );
    let source = Source::new(root, &Gate::default()).unwrap();
    let live = page::read(&source, 0, source.focused);
    assert_eq!(live.viewport_kind, ViewportKind::Document);
    let expected =
        "# Otters\n\nEarlier paragraph\n\nVisible article paragraph\n\nLater paragraph\n";
    assert_eq!(page::markdown(&live.blocks), expected);
    assert_eq!(source.start(&live).block, 2);
    assert_eq!(source.start(&live).point, StartPoint::Screen);
    let saved = page::snapshot(&source, 0, source.focused);
    assert_eq!(
        page::markdown(&page::read_saved(&saved).unwrap().blocks),
        expected
    );
}

#[test]
fn starts_at_the_visible_editor_line_using_utf16_offsets() {
    let mut editor = node(Control::Edit, vec![]);
    editor.props.editor = true;
    editor.props.focused = true;
    editor.editor_text = Some("🦦 Otters\r\n\r\nVisible line\r\nLast line");
    editor.visible = Some(TextRange {
        location: 13,
        length: 12,
    });
    let mut password = node(Control::Edit, vec![]);
    password.props.editor = true;
    password.props.password = true;
    password.editor_text = Some("Private text");
    let root = node(Control::Window, vec![password, editor]);
    let source = Source::new(root, &Gate::default()).unwrap();
    let reading = page::read(&source, 0, source.focused);
    assert_eq!(reading.viewport_kind, ViewportKind::TextArea);
    assert_eq!(reading.blocks[1].text, "Visible line");
    assert_eq!(source.start(&reading).block, 1);
    assert!(!page::snapshot(&source, 0, source.focused).contains("Private text"));
}

#[test]
fn a_heading_made_into_text_is_shown_by_its_own_element() {
    let mut heading = node(Control::Text, vec![]);
    heading.props.heading = true;
    heading.props.name = "Otters".into();
    let root = node(
        Control::Window,
        vec![node(
            Control::Document,
            vec![heading, paragraph("Body", Some(1.0))],
        )],
    );
    let source = Source::new(root, &Gate::default()).unwrap();
    let reading = page::read(&source, 0, source.focused);
    assert_eq!(reading.blocks[0].text, "Otters");
    let run = &reading.blocks[0].runs[0];
    assert_eq!(source.element(run.node).unwrap().props.name, "Otters");
    assert!(source.element(reading.viewport).is_some());
}
