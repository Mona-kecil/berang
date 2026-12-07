//! Reads the main text of a window from its accessibility tree.
//!
//! Each system's adapter describes its tree through [`PageSource`], in the neutral vocabulary below, and gets back
//! blocks of text with the nodes each piece came from.
//!
//! | Role | AX | UI Automation | AT-SPI |
//! |---|---|---|---|
//! | `Window` | AXWindow | Window | frame, window |
//! | `Document` | AXWebArea | Document | document web, document frame, document text, document email, document presentation |
//! | `Page` | AXPage | the pane of a page | page |
//! | `Group` | AXGroup | Group, Pane | section, panel, grouping, paragraph, landmark, article, block quote, scroll pane, viewport |
//! | `Text` | AXStaticText | Text | static, label |
//! | `Heading` | AXHeading | Text with a heading level | heading |
//! | `List` | AXList | List | list |
//! | `ListMarker` | AXListMarker | none | none |
//! | `Table` | AXTable | Table | table |
//! | `TextArea` | AXTextArea | Edit that holds many lines | text, entry that holds many lines |
//! | `Image` | AXImage | Image | image, icon, image map |
//! | `Control` | AXButton, AXMenu, AXToolbar, AXTextField, and the like | Button, Menu, ToolBar, Edit, and the like | push button, menu, tool bar, and the like |
//!
//! AT-SPI links and inline containers use `Other`, so their text remains in the paragraph. `xml-roles` and `tag`
//! attributes map landmarks, dialogs, notes, articles, and code to [`Purpose`]. Password fields are always controls.

mod blocks;
mod pdf_pages;
mod reader;
mod saved;
pub mod start;
mod tree;

pub use pdf_pages::{is_page_number, is_table_row, running_lines};
pub use saved::{SavedError, read_saved, snapshot};

/// Names a node for one [`PageSource`]. The source chooses them, and the core only passes them back.
pub type NodeId = u32;

/// What a node is, by the part it plays on a page.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Role {
    Window,
    /// The content of a web page or another document.
    Document,
    /// One page of a paged document, such as a PDF.
    Page,
    /// A container of other nodes.
    Group,
    /// Text the user cannot edit.
    Text,
    Heading,
    List,
    /// The bullet or number before a list item.
    ListMarker,
    Table,
    /// A text box that holds many lines the user can edit.
    TextArea,
    Image,
    /// A control that is not content: a button, menu, tab group, check box, slider, scroll bar, toolbar, or
    /// single-line text field.
    Control,
    #[default]
    Other,
}

/// What a node is for, beyond its role. These are ARIA's landmark and document roles.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Purpose {
    #[default]
    None,
    Main,
    Navigation,
    Banner,
    ContentInfo,
    Search,
    Form,
    Complementary,
    /// A landmark region. Chrome's PDF viewer puts each page in one.
    Region,
    /// A dialog or an alert.
    Dialog,
    /// A note, such as the hatnote that points to another article.
    Note,
    Article,
    /// A block of preformatted text.
    Preformatted,
    /// Code set inside a line. Chrome shows a preformatted block as a group of nothing else.
    Code,
    /// A document viewer's container of the pages of a PDF.
    PdfPages,
}

/// What a source knows about a node without being asked for more.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct NodeInfo {
    pub role: Role,
    pub purpose: Purpose,
    pub value: Option<String>,
    pub children: Vec<NodeId>,
}

/// What marks a group as something the reader leaves out. Only groups are asked, and only when needed.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Details {
    /// Whether the system calls the group a figure. The word is localized, so the adapter decides.
    pub is_figure: bool,
    /// The group's class names, as a web page gave them.
    pub classes: Vec<String>,
}

/// A tree of nodes that the reader walks, asked for only what the reading needs. Calls come one at a time.
pub trait PageSource {
    fn node(&self, id: NodeId) -> NodeInfo;
    /// The details of a group.
    fn details(&self, id: NodeId) -> Details;
    /// The text the browser shows for the node, with its line breaks.
    fn rendered(&self, id: NodeId) -> Option<String>;
    /// How many columns of a table have a header.
    fn column_headers(&self, id: NodeId) -> u32;
    /// The address of a document.
    fn url(&self, id: NodeId) -> Option<String>;
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum BlockKind {
    Heading,
    Text,
}

/// `start..end` (UTF-16 offsets in the block's text) shows the text of `node`, from `offset` in that node's own text.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct PageRun {
    pub node: NodeId,
    pub start: u32,
    pub end: u32,
    pub offset: u32,
}

/// A paragraph, heading, or list item.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct PageBlock {
    pub kind: BlockKind,
    pub text: String,
    /// Where each piece of `text` came from, so a spoken word can be located on screen later.
    pub runs: Vec<PageRun>,
}

/// What shows the text, which says how to find where the user is on the page.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ViewportKind {
    /// No document was found, so the window itself is read.
    Window,
    /// A web area, or a viewer's container of PDF pages.
    Document,
    TextArea,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Reading {
    pub blocks: Vec<PageBlock>,
    pub viewport: NodeId,
    pub viewport_kind: ViewportKind,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum DocumentKind {
    Web,
    /// A web area that holds Chrome's PDF viewer.
    ChromePdf,
    /// A viewer's container of PDF pages.
    PdfPages,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Document {
    pub node: NodeId,
    pub kind: DocumentKind,
}

/// Reads `root`, a window, the way the user would read it. `focused` is the node with the keyboard focus, if any.
pub fn read(source: &dyn PageSource, root: NodeId, focused: Option<NodeId>) -> Reading {
    reader::read(&tree::Tree::new(source), root, focused)
}

/// The shallowest document under `root`.
pub fn find_document(source: &dyn PageSource, root: NodeId) -> Option<Document> {
    reader::find_document(&tree::Tree::new(source), root)
}

/// Blocks as Markdown: headings start with "# ", and a blank line separates blocks.
pub fn markdown(blocks: &[PageBlock]) -> String {
    let parts: Vec<String> = blocks
        .iter()
        .map(|b| match b.kind {
            BlockKind::Heading => format!("# {}", b.text),
            BlockKind::Text => b.text.clone(),
        })
        .collect();
    parts.join("\n\n") + "\n"
}

/// Section headings that end the readable part of an article.
const BACK_MATTER: [&str; 9] = [
    "references",
    "notes",
    "citations",
    "sources",
    "bibliography",
    "footnotes",
    "external links",
    "further reading",
    "see also",
];

pub fn is_back_matter(heading: &str) -> bool {
    BACK_MATTER.contains(&heading.to_lowercase().as_str())
}
