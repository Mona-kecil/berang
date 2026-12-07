//! The saved Mac pages, read through the AX source the way a live window is.
//!
//! `Fake` stands in for an application's accessibility tree: a page saved by the Swift app, whose nodes carry AX's
//! own role and subrole names. Reading it through `Source` checks the AX mapping and the snapshot format together.

use std::fs;
use std::io::Cursor;
use std::path::PathBuf;
use std::rc::Rc;

use berang_text::page::{self, DocumentKind, NodeId, PageSource, Purpose, Role};
use berang_voice::audio::Gate;
use serde_json::Value;

use super::source::{Attributes, Description, Element, Source};

struct Node {
    role: Option<String>,
    subrole: Option<String>,
    value: Option<String>,
    role_description: String,
    classes: Vec<String>,
    rendered: Option<String>,
    headers: u32,
    url: Option<String>,
    focused: bool,
    children: Vec<Fake>,
}

#[derive(Clone)]
struct Fake(Rc<Node>);

impl Fake {
    fn from_saved(json: &Value) -> Self {
        let text = |key: &str| json.get(key).and_then(Value::as_str).map(str::to_owned);
        Self(Rc::new(Node {
            role: text("r"),
            subrole: text("s"),
            value: text("v"),
            role_description: text("d").unwrap_or_default(),
            classes: json
                .get("k")
                .and_then(Value::as_array)
                .map(|classes| {
                    classes
                        .iter()
                        .filter_map(|class| class.as_str().map(str::to_owned))
                        .collect()
                })
                .unwrap_or_default(),
            rendered: text("t"),
            headers: json.get("h").and_then(Value::as_u64).unwrap_or(0) as u32,
            url: text("u"),
            focused: json.get("f").and_then(Value::as_bool).unwrap_or(false),
            children: json
                .get("c")
                .and_then(Value::as_array)
                .map(|children| children.iter().map(Fake::from_saved).collect())
                .unwrap_or_default(),
        }))
    }

    /// The first focused node in reading order, as the saved copy marks it.
    fn focused(&self) -> Option<Fake> {
        if self.0.focused {
            return Some(self.clone());
        }
        self.0.children.iter().find_map(Fake::focused)
    }
}

impl Element for Fake {
    fn attributes(&self) -> Attributes<Self> {
        Attributes {
            role: self.0.role.clone(),
            subrole: self.0.subrole.clone(),
            value: self.0.value.clone(),
            children: self.0.children.clone(),
        }
    }

    fn description(&self) -> Description {
        Description {
            role_description: self.0.role_description.clone(),
            classes: self.0.classes.clone(),
        }
    }

    fn rendered(&self) -> Option<String> {
        self.0.rendered.clone()
    }

    fn column_headers(&self) -> u32 {
        self.0.headers
    }

    fn url(&self) -> Option<String> {
        self.0.url.clone()
    }

    fn hash_code(&self) -> u64 {
        Rc::as_ptr(&self.0) as usize as u64
    }

    fn same(&self, other: &Self) -> bool {
        Rc::ptr_eq(&self.0, &other.0)
    }
}

fn folder() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../mac/Tests/TextGrabTests/Pages")
}

fn unpack(name: &str) -> String {
    let packed = fs::read(folder().join(format!("{name}.json.lzma"))).expect("a saved page");
    let mut json = Vec::new();
    lzma_rs::xz_decompress(&mut Cursor::new(packed), &mut json).expect("an xz file");
    String::from_utf8(json).expect("UTF-8")
}

/// The pages saved from a window's tree, not from a PDF's lines.
fn tree_pages() -> Vec<String> {
    let tsv = fs::read_to_string(folder().join("pages.tsv")).expect("pages.tsv");
    tsv.lines()
        .skip(1)
        .map(|line| line.split('\t').collect::<Vec<_>>())
        .filter(|fields| fields[1] != "pdf")
        .map(|fields| fields[0].to_owned())
        .collect()
}

fn source(root: &Fake) -> Source<Fake> {
    let source = Source::new(vec!["figure".to_owned()], Gate::default());
    assert_eq!(source.id_of(root), 0, "the first element named is the root");
    source
}

fn markdown_of(json: &str) -> (String, String) {
    let saved: Value = serde_json::from_str(json).expect("saved page");
    let root = Fake::from_saved(&saved);
    let source = source(&root);
    let focused = root.focused().map(|node| source.id_of(&node));
    let reading = page::read(&source, 0, focused);
    let live = page::markdown(&reading.blocks);
    let resaved = page::snapshot(&source, 0, focused);
    assert!(
        !resaved.contains("\"AX"),
        "the snapshot keeps the reader's words, not AX's"
    );
    (
        live,
        page::markdown(&page::read_saved(&resaved).unwrap().blocks),
    )
}

#[test]
fn every_saved_mac_page_reads_through_the_ax_source() {
    let pages = tree_pages();
    assert_eq!(pages.len(), 28);
    let mut failures = Vec::new();
    for name in &pages {
        let want = fs::read_to_string(folder().join(format!("{name}.md"))).expect("the page's .md");
        let (live, resaved) = markdown_of(&unpack(name));
        if live != want {
            failures.push(format!("{name}: the AX source reads it differently"));
        }
        if resaved != want {
            failures.push(format!("{name}: its snapshot reads differently"));
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

fn node(role: &str, children: Vec<serde_json::Value>) -> serde_json::Value {
    serde_json::json!({"r": role, "c": children})
}

#[test]
fn a_web_page_in_ax_words_is_a_document_of_blocks() {
    let page = serde_json::json!({
        "r": "AXWindow", "c": [{"r": "AXWebArea", "u": "https://example.test/a", "c": [
            {"r": "AXGroup", "s": "AXLandmarkNavigation", "c": [
                node("AXStaticText", vec![]),
            ]},
            {"r": "AXGroup", "s": "AXLandmarkMain", "c": [
                {"r": "AXHeading", "c": [{"r": "AXStaticText", "v": "Otters"}]},
                {"r": "AXGroup", "c": [{"r": "AXStaticText", "v": "Otters swim."}]},
                {"r": "AXButton", "v": "Subscribe"}
            ]}
        ]}]
    });
    let root = Fake::from_saved(&page);
    let source = source(&root);
    let reading = page::read(&source, 0, None);
    assert_eq!(
        page::markdown(&reading.blocks),
        "# Otters\n\nOtters swim.\n"
    );
    assert_eq!(reading.viewport_kind, page::ViewportKind::Document);
    let document = page::find_document(&source, 0).unwrap();
    assert_eq!(document.kind, DocumentKind::Web);
}

#[test]
fn the_source_describes_nodes_in_the_readers_words() {
    let page = serde_json::json!({
        "r": "AXGroup", "s": "AXLandmarkNavigation", "d": "figure", "k": ["ad", "other"], "c": [
            {"r": "AXStaticText", "v": "Menu"}
        ]
    });
    let root = Fake::from_saved(&page);
    let source = source(&root);
    let info = source.node(0);
    assert_eq!(info.role, Role::Group);
    assert_eq!(info.purpose, Purpose::Navigation);
    assert_eq!(info.children, [1]);
    let details = source.details(0);
    assert!(details.is_figure);
    assert_eq!(details.classes, ["ad", "other"]);
    assert_eq!(source.node(1).value.as_deref(), Some("Menu"));
}

#[test]
fn an_element_met_twice_is_one_node() {
    let page =
        serde_json::json!({"r": "AXWindow", "c": [{"r": "AXStaticText", "v": "A", "f": true}]});
    let root = Fake::from_saved(&page);
    let source = source(&root);
    let first = source.node(0).children[0];
    let focused = root.focused().unwrap();
    assert_eq!(
        focused.0.children.len(),
        0,
        "the focused node is the text, not the window"
    );
    assert_eq!(source.id_of(&focused), first);
    assert_eq!(source.find(&focused), Some(first));
    let stranger = Fake::from_saved(&serde_json::json!({"r": "AXStaticText"}));
    assert_eq!(source.find(&stranger), None);
}

#[test]
fn a_cancelled_read_sees_an_empty_tree() {
    let gate = Gate::default();
    let source = Source::new(Vec::new(), gate.clone());
    let root = Fake::from_saved(&node("AXWindow", vec![node("AXGroup", vec![])]));
    source.id_of(&root);
    gate.stop();
    assert!(source.cancelled());
    assert!(source.node(0).children.is_empty());
}

#[test]
fn names_an_unread_node_only_once() {
    let root = Fake::from_saved(&node("AXWindow", vec![node("AXGroup", vec![])]));
    let source = source(&root);
    let ids: Vec<NodeId> = source.node(0).children;
    assert_eq!(ids, [1]);
    assert_eq!(source.node(0).children, ids);
}
