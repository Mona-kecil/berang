//! A saved copy of a window's tree: what the reader asked of each node, so tests run without the app.

use std::fmt;

use serde::{Deserialize, Serialize};

use super::tree::Tree;
use super::{Details, NodeId, NodeInfo, PageSource, Purpose, Reading, Role, read};

const COPY_DEPTH: usize = 80;
const FOCUS_DEPTH: usize = 80;

#[derive(Debug)]
pub struct SavedError(serde_json::Error);

impl fmt::Display for SavedError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "not a saved page: {}", self.0)
    }
}

impl std::error::Error for SavedError {}

#[derive(Default, Serialize, Deserialize)]
struct Saved {
    #[serde(rename = "r", default, skip_serializing_if = "Option::is_none")]
    role: Option<String>,
    #[serde(rename = "s", default, skip_serializing_if = "Option::is_none")]
    purpose: Option<String>,
    #[serde(rename = "v", default, skip_serializing_if = "Option::is_none")]
    value: Option<String>,
    /// "figure" when the system calls the group a figure.
    #[serde(rename = "d", default, skip_serializing_if = "Option::is_none")]
    description: Option<String>,
    #[serde(rename = "k", default, skip_serializing_if = "Option::is_none")]
    classes: Option<Vec<String>>,
    #[serde(rename = "t", default, skip_serializing_if = "Option::is_none")]
    rendered: Option<String>,
    #[serde(rename = "h", default, skip_serializing_if = "Option::is_none")]
    headers: Option<u32>,
    #[serde(rename = "u", default, skip_serializing_if = "Option::is_none")]
    url: Option<String>,
    #[serde(rename = "f", default, skip_serializing_if = "Option::is_none")]
    focused: Option<bool>,
    #[serde(rename = "c", default, skip_serializing_if = "Option::is_none")]
    children: Option<Vec<Saved>>,
}

const ROLES: &[(Role, &str)] = &[
    (Role::Window, "window"),
    (Role::Document, "document"),
    (Role::Page, "page"),
    (Role::Group, "group"),
    (Role::Text, "text"),
    (Role::Heading, "heading"),
    (Role::List, "list"),
    (Role::ListMarker, "list-marker"),
    (Role::Table, "table"),
    (Role::TextArea, "text-area"),
    (Role::Image, "image"),
    (Role::Control, "control"),
];

const PURPOSES: &[(Purpose, &str)] = &[
    (Purpose::Main, "main"),
    (Purpose::Navigation, "navigation"),
    (Purpose::Banner, "banner"),
    (Purpose::ContentInfo, "content-info"),
    (Purpose::Search, "search"),
    (Purpose::Form, "form"),
    (Purpose::Complementary, "complementary"),
    (Purpose::Region, "region"),
    (Purpose::Dialog, "dialog"),
    (Purpose::Note, "note"),
    (Purpose::Article, "article"),
    (Purpose::Preformatted, "preformatted"),
    (Purpose::Code, "code"),
    (Purpose::PdfPages, "pdf-pages"),
];

const AX_ROLES: &[(&str, Role)] = &[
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
    ("AXButton", Role::Control),
    ("AXPopUpButton", Role::Control),
    ("AXMenuButton", Role::Control),
    ("AXTextField", Role::Control),
    ("AXCheckBox", Role::Control),
    ("AXRadioButton", Role::Control),
    ("AXComboBox", Role::Control),
    ("AXMenu", Role::Control),
    ("AXMenuBar", Role::Control),
    ("AXToolbar", Role::Control),
    ("AXScrollBar", Role::Control),
    ("AXSlider", Role::Control),
    ("AXTabGroup", Role::Control),
];

const AX_PURPOSES: &[(&str, Purpose)] = &[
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
];

fn role_named(name: &str) -> Role {
    ROLES
        .iter()
        .find(|(_, n)| *n == name)
        .map(|(r, _)| *r)
        .or_else(|| AX_ROLES.iter().find(|(n, _)| *n == name).map(|(_, r)| *r))
        .unwrap_or_default()
}

fn purpose_named(name: &str) -> Purpose {
    PURPOSES
        .iter()
        .find(|(_, n)| *n == name)
        .map(|(p, _)| *p)
        .or_else(|| match name {
            "AXSharedDocumentContainer" | "AXPDFPluginSubrole" => Some(Purpose::PdfPages),
            _ => AX_PURPOSES
                .iter()
                .find(|(n, _)| *n == name)
                .map(|(_, p)| *p),
        })
        .unwrap_or_default()
}

fn name_of_role(role: Role) -> Option<String> {
    ROLES
        .iter()
        .find(|(r, _)| *r == role)
        .map(|(_, n)| n.to_string())
}

fn name_of_purpose(purpose: Purpose) -> Option<String> {
    PURPOSES
        .iter()
        .find(|(p, _)| *p == purpose)
        .map(|(_, n)| n.to_string())
}

/// A saved copy as a tree the reader can walk. A node's id is its place in a walk from the root.
struct SavedSource<'a> {
    nodes: Vec<&'a Saved>,
    children: Vec<Vec<NodeId>>,
}

impl<'a> SavedSource<'a> {
    fn new(root: &'a Saved) -> Self {
        let mut source = Self {
            nodes: Vec::new(),
            children: Vec::new(),
        };
        source.add(root);
        source
    }

    fn add(&mut self, node: &'a Saved) -> NodeId {
        let id = self.nodes.len() as NodeId;
        self.nodes.push(node);
        self.children.push(Vec::new());
        let ids = node
            .children
            .iter()
            .flatten()
            .map(|c| self.add(c))
            .collect();
        self.children[id as usize] = ids;
        id
    }

    /// The first node, in reading order, that was focused when the copy was made.
    fn focused(&self) -> Option<NodeId> {
        let mut found = None;
        let mut visit = |id: NodeId, depth: usize| -> bool {
            if self.nodes[id as usize].focused == Some(true) && found.is_none() {
                found = Some(id);
            }
            found.is_none() && depth < FOCUS_DEPTH
        };
        fn walk(
            source: &SavedSource,
            id: NodeId,
            depth: usize,
            visit: &mut impl FnMut(NodeId, usize) -> bool,
        ) {
            if visit(id, depth) {
                for &c in &source.children[id as usize] {
                    walk(source, c, depth + 1, visit);
                }
            }
        }
        walk(self, 0, 0, &mut visit);
        found
    }
}

impl PageSource for SavedSource<'_> {
    fn node(&self, id: NodeId) -> NodeInfo {
        let n = self.nodes[id as usize];
        NodeInfo {
            role: n.role.as_deref().map(role_named).unwrap_or_default(),
            purpose: n.purpose.as_deref().map(purpose_named).unwrap_or_default(),
            value: n.value.clone(),
            children: self.children[id as usize].clone(),
        }
    }

    fn details(&self, id: NodeId) -> Details {
        let n = self.nodes[id as usize];
        Details {
            is_figure: n.description.as_deref() == Some("figure"),
            classes: n.classes.clone().unwrap_or_default(),
        }
    }

    fn rendered(&self, id: NodeId) -> Option<String> {
        self.nodes[id as usize].rendered.clone()
    }

    fn column_headers(&self, id: NodeId) -> u32 {
        self.nodes[id as usize].headers.unwrap_or(0)
    }

    fn url(&self, id: NodeId) -> Option<String> {
        self.nodes[id as usize].url.clone()
    }
}

/// Reads a saved window the way a live one is read.
pub fn read_saved(json: &str) -> Result<Reading, SavedError> {
    let root: Saved = serde_json::from_str(json).map_err(SavedError)?;
    let source = SavedSource::new(&root);
    Ok(read(&source, 0, source.focused()))
}

/// Copies `root` and what is under it, with what the reader asks of each node, as JSON for [`read_saved`].
pub fn snapshot(source: &dyn PageSource, root: NodeId, focused: Option<NodeId>) -> String {
    let tree = Tree::new(source);
    let saved = copy(&tree, root, focused, COPY_DEPTH);
    serde_json::to_string(&saved).expect("a saved page is JSON")
}

fn copy(tree: &Tree, id: NodeId, focused: Option<NodeId>, depth: usize) -> Saved {
    let info = tree.info(id);
    let details = tree.details_of(id);
    let skipped_group = tree.is_skipped(id) && matches!(info.role, Role::Group | Role::Table);
    let children = tree.children(id);
    Saved {
        role: name_of_role(info.role),
        purpose: name_of_purpose(info.purpose),
        value: info.value.clone(),
        description: details
            .as_ref()
            .filter(|d| d.is_figure)
            .map(|_| "figure".to_string()),
        classes: details
            .as_ref()
            .filter(|d| !d.classes.is_empty())
            .map(|d| d.classes.clone()),
        rendered: if tree.starts_block(id) || skipped_group {
            tree.rendered(id).map(|r| r.to_string())
        } else {
            None
        },
        headers: (info.role == Role::Table).then(|| tree.column_headers(id)),
        url: tree.url(id),
        focused: (focused == Some(id)).then_some(true),
        children: (depth > 0 && !children.is_empty()).then(|| {
            children
                .iter()
                .map(|&c| copy(tree, c, focused, depth - 1))
                .collect()
        }),
    }
}

#[cfg(test)]
mod tests {
    use std::io::Cursor;

    use super::*;
    use crate::page::markdown;

    fn unpack(name: &str) -> String {
        let path = format!(
            "{}/../../mac/Tests/TextGrabTests/Pages/{name}.json.lzma",
            env!("CARGO_MANIFEST_DIR")
        );
        let mut json = Vec::new();
        lzma_rs::xz_decompress(
            &mut Cursor::new(std::fs::read(path).expect("a saved page")),
            &mut json,
        )
        .expect("xz");
        String::from_utf8(json).expect("UTF-8")
    }

    #[test]
    fn a_resaved_page_reads_the_same() {
        for name in [
            "wikipedia-otter",
            "chrome-wikipedia-otter",
            "preview-pdf",
            "vscode-editor",
            "chrome-skips",
            "skips",
        ] {
            let mac = unpack(name);
            let root: Saved = serde_json::from_str(&mac).expect("saved page");
            let source = SavedSource::new(&root);
            let resaved = snapshot(&source, 0, source.focused());
            assert!(
                !resaved.contains("\"AX"),
                "{name} was saved with the Mac app's names"
            );
            let (want, got) = (
                read_saved(&mac).expect("mac"),
                read_saved(&resaved).expect("resaved"),
            );
            assert_eq!(markdown(&got.blocks), markdown(&want.blocks), "{name}");
        }
    }
}
