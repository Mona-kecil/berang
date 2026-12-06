use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::ops::Deref;
use std::rc::Rc;

use super::{Details, NodeId, NodeInfo, PageSource, Purpose, Role};

const AD_CLASSES: [&str; 10] = [
    "ad",
    "ads",
    "advert",
    "advertisement",
    "adsbygoogle",
    "ad-slot",
    "ad-container",
    "ad-wrapper",
    "ad-unit",
    "sponsored",
];

/// The class MediaWiki gives what a page leaves out of print: the tagline under the title, and the portal and
/// sister project boxes.
const UNPRINTED_CLASS: &str = "noprint";

/// The classes of the div that MediaWiki puts each page indicator in, such as a page's coordinates or its quality
/// badge. Wikipedia's article wrapper has more classes, but some wikis wrap the article in this one alone, so a
/// div that holds headings or paragraphs is read.
const PAGE_INDICATOR_CLASSES: [&str; 1] = ["mw-parser-output"];

/// The class of the group that MediaWiki puts a section heading in, along with the heading's "edit" links.
const SECTION_HEADING_CLASS: &str = "mw-heading";

/// The class of the icon cell that comes before the text of a notice box on French Wikipedia.
const NOTICE_ICON_CLASS: &str = "bandeau-icone";

pub struct Children(Rc<NodeInfo>);

impl Deref for Children {
    type Target = [NodeId];

    fn deref(&self) -> &[NodeId] {
        &self.0.children
    }
}

/// A [`PageSource`] that asks each question once.
pub struct Tree<'s> {
    source: &'s dyn PageSource,
    nodes: RefCell<HashMap<NodeId, Rc<NodeInfo>>>,
    details: RefCell<HashMap<NodeId, Option<Rc<Details>>>>,
    rendered: RefCell<HashMap<NodeId, Option<Rc<str>>>>,
    headers: RefCell<HashMap<NodeId, u32>>,
    children_scanned: RefCell<HashSet<NodeId>>,
    /// Nodes that the parent, not the node, shows are not part of the page: an "edit" link beside a heading, or the
    /// text of a notice box. Filled when the parent's children are first asked for.
    skipped_by_parent: RefCell<HashSet<NodeId>>,
}

impl<'s> Tree<'s> {
    pub fn new(source: &'s dyn PageSource) -> Self {
        Self {
            source,
            nodes: RefCell::default(),
            details: RefCell::default(),
            rendered: RefCell::default(),
            headers: RefCell::default(),
            children_scanned: RefCell::default(),
            skipped_by_parent: RefCell::default(),
        }
    }

    pub fn info(&self, id: NodeId) -> Rc<NodeInfo> {
        if let Some(info) = self.nodes.borrow().get(&id) {
            return info.clone();
        }
        let info = Rc::new(self.source.node(id));
        self.nodes.borrow_mut().insert(id, info.clone());
        info
    }

    pub fn role(&self, id: NodeId) -> Role {
        self.info(id).role
    }

    pub fn purpose(&self, id: NodeId) -> Purpose {
        self.info(id).purpose
    }

    pub fn value(&self, id: NodeId) -> Option<String> {
        self.info(id).value.clone()
    }

    pub fn children(&self, id: NodeId) -> Children {
        let info = self.info(id);
        if self.children_scanned.borrow_mut().insert(id) {
            let mut skipped = self.skipped_by_parent.borrow_mut();
            if self.has_class(id, SECTION_HEADING_CLASS) {
                for &child in &info.children {
                    if self.role(child) != Role::Heading {
                        skipped.insert(child);
                    }
                }
            }
            for pair in info.children.windows(2) {
                if self.has_class(pair[0], NOTICE_ICON_CLASS) {
                    skipped.insert(pair[1]);
                }
            }
        }
        Children(info)
    }

    /// A group's details, which mark figures, ad slots, and text a page leaves out of print. A group that holds
    /// text is asked too, because a tagline or a notice is one group of text.
    pub fn details_of(&self, id: NodeId) -> Option<Rc<Details>> {
        if let Some(details) = self.details.borrow().get(&id) {
            return details.clone();
        }
        let details = (self.role(id) == Role::Group).then(|| Rc::new(self.source.details(id)));
        self.details.borrow_mut().insert(id, details.clone());
        details
    }

    fn has_class(&self, id: NodeId, class: &str) -> bool {
        self.details_of(id)
            .is_some_and(|g| g.classes.iter().any(|c| c == class))
    }

    /// The browser's rendered text, which only blocks in a web area ask for.
    pub fn rendered(&self, id: NodeId) -> Option<Rc<str>> {
        if let Some(text) = self.rendered.borrow().get(&id) {
            return text.clone();
        }
        let text = self.source.rendered(id).map(Rc::from);
        self.rendered.borrow_mut().insert(id, text.clone());
        text
    }

    pub fn column_headers(&self, id: NodeId) -> u32 {
        if let Some(&n) = self.headers.borrow().get(&id) {
            return n;
        }
        let n = self.source.column_headers(id);
        self.headers.borrow_mut().insert(id, n);
        n
    }

    pub fn url(&self, id: NodeId) -> Option<String> {
        (self.role(id) == Role::Document)
            .then(|| self.source.url(id))
            .flatten()
    }

    pub fn is_skipped_by_parent(&self, id: NodeId) -> bool {
        self.skipped_by_parent.borrow().contains(&id)
    }

    /// Whether the node is a subtree a listener never wants read: site chrome, controls, images, and tables.
    pub fn is_skipped(&self, id: NodeId) -> bool {
        let info = self.info(id);
        matches!(
            info.role,
            Role::ListMarker | Role::Control | Role::TextArea | Role::Image | Role::Table
        ) || matches!(
            info.purpose,
            Purpose::Navigation
                | Purpose::Banner
                | Purpose::ContentInfo
                | Purpose::Search
                | Purpose::Form
                | Purpose::Complementary
                | Purpose::Dialog
                | Purpose::Note
        ) || self.is_code_block(id)
            || self.details_of(id).is_some_and(|g| g.is_figure)
            || self.is_ad(id)
            || self.has_class(id, UNPRINTED_CLASS)
            || self.is_page_indicator(id)
            || self.is_skipped_by_parent(id)
    }

    /// WebKit marks a `<pre>` as preformatted. Chrome shows it as a group holding only code.
    fn is_code_block(&self, id: NodeId) -> bool {
        let info = self.info(id);
        info.purpose == Purpose::Preformatted
            || info.role == Role::Group
                && !info.children.is_empty()
                && self
                    .children(id)
                    .iter()
                    .all(|&c| self.purpose(c) == Purpose::Code)
    }

    fn is_ad(&self, id: NodeId) -> bool {
        self.details_of(id).is_some_and(|g| {
            g.classes
                .iter()
                .any(|c| AD_CLASSES.contains(&c.to_lowercase().as_str()))
        })
    }

    fn is_page_indicator(&self, id: NodeId) -> bool {
        self.details_of(id)
            .is_some_and(|g| g.classes == PAGE_INDICATOR_CLASSES)
            && !self
                .children(id)
                .iter()
                .any(|&c| matches!(self.role(c), Role::Heading | Role::Group))
    }

    /// A table without column headers, used to lay out a page rather than to hold data.
    pub fn is_layout_table(&self, id: NodeId) -> bool {
        self.role(id) == Role::Table && self.column_headers(id) == 0
    }

    /// Whether the reader would make a block here and so ask for its rendered text.
    pub fn starts_block(&self, id: NodeId) -> bool {
        self.role(id) == Role::Heading
            || self
                .children(id)
                .iter()
                .any(|&c| self.role(c) == Role::Text)
    }

    /// Breadth-first search, so the shallowest match wins.
    pub fn first(
        &self,
        root: NodeId,
        depth: usize,
        matches: impl Fn(NodeId) -> bool,
    ) -> Option<NodeId> {
        let mut level = vec![root];
        for _ in 0..=depth {
            if level.is_empty() {
                break;
            }
            if let Some(&hit) = level.iter().find(|&&id| matches(id)) {
                return Some(hit);
            }
            level = level
                .iter()
                .flat_map(|&id| self.children(id).to_vec())
                .collect();
        }
        None
    }

    /// Depth-first visit; `body` returns whether to descend into the node.
    pub fn visit(&self, id: NodeId, depth: i64, body: &mut impl FnMut(NodeId) -> bool) {
        if depth < 0 || !body(id) {
            return;
        }
        for child in self.children(id).to_vec() {
            self.visit(child, depth - 1, body);
        }
    }

    /// The non-empty texts under the node, in order.
    pub fn texts(&self, id: NodeId) -> Vec<NodeId> {
        let mut out = Vec::new();
        self.visit(id, 20, &mut |n| {
            if self.role(n) != Role::Text {
                return true;
            }
            if self.value(n).is_some_and(|v| !v.is_empty()) {
                out.push(n);
            }
            false
        });
        out
    }
}
