//! The page reader for Swift: the app describes a window's accessibility tree through `PageSource`, and gets blocks back.

use std::fmt;
use std::sync::Arc;

use berang_text::page::start::{self, Rect, Selection, Start, StartPoint, TextRange};
use berang_text::page::{
    self as text, BlockKind, Details, Document, DocumentKind, NodeInfo, PageBlock, PageRun,
    Purpose, Reading, Role, ViewportKind,
};

#[uniffi::remote(Enum)]
pub enum Role {
    Window,
    Document,
    Page,
    Group,
    Text,
    Heading,
    List,
    ListMarker,
    Table,
    TextArea,
    Image,
    Control,
    Other,
}

#[uniffi::remote(Enum)]
pub enum Purpose {
    None,
    Main,
    Navigation,
    Banner,
    ContentInfo,
    Search,
    Form,
    Complementary,
    Region,
    Dialog,
    Note,
    Article,
    Preformatted,
    Code,
    PdfPages,
}

#[uniffi::remote(Record)]
pub struct NodeInfo {
    pub role: Role,
    pub purpose: Purpose,
    pub value: Option<String>,
    pub children: Vec<u32>,
}

#[uniffi::remote(Record)]
pub struct Details {
    pub is_figure: bool,
    pub classes: Vec<String>,
}

#[uniffi::remote(Enum)]
pub enum BlockKind {
    Heading,
    Text,
}

#[uniffi::remote(Record)]
pub struct PageRun {
    pub node: u32,
    pub start: u32,
    pub end: u32,
    pub offset: u32,
}

#[uniffi::remote(Record)]
pub struct PageBlock {
    pub kind: BlockKind,
    pub text: String,
    pub runs: Vec<PageRun>,
}

#[uniffi::remote(Enum)]
pub enum ViewportKind {
    Window,
    Document,
    TextArea,
}

#[uniffi::remote(Record)]
pub struct Reading {
    pub blocks: Vec<PageBlock>,
    pub viewport: u32,
    pub viewport_kind: ViewportKind,
}

#[uniffi::remote(Enum)]
pub enum DocumentKind {
    Web,
    ChromePdf,
    PdfPages,
}

#[uniffi::remote(Record)]
pub struct Document {
    pub node: u32,
    pub kind: DocumentKind,
}

#[uniffi::remote(Enum)]
pub enum Selection {
    Range { block: u32 },
    Caret { block: u32 },
}

#[uniffi::remote(Enum)]
pub enum StartPoint {
    Selection,
    Click,
    Screen,
}

#[uniffi::remote(Record)]
pub struct Start {
    pub block: u32,
    pub point: StartPoint,
}

#[uniffi::remote(Record)]
pub struct Rect {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

#[uniffi::remote(Record)]
pub struct TextRange {
    pub location: u32,
    pub length: u32,
}

/// A window's accessibility tree, as the app sees it. The app names each node with a number of its own.
#[uniffi::export(with_foreign)]
pub trait PageSource: Send + Sync {
    fn node(&self, id: u32) -> NodeInfo;
    fn details(&self, id: u32) -> Details;
    fn rendered(&self, id: u32) -> Option<String>;
    fn column_headers(&self, id: u32) -> u32;
    fn url(&self, id: u32) -> Option<String>;
}

struct Foreign(Arc<dyn PageSource>);

impl text::PageSource for Foreign {
    fn node(&self, id: u32) -> NodeInfo {
        self.0.node(id)
    }

    fn details(&self, id: u32) -> Details {
        self.0.details(id)
    }

    fn rendered(&self, id: u32) -> Option<String> {
        self.0.rendered(id)
    }

    fn column_headers(&self, id: u32) -> u32 {
        self.0.column_headers(id)
    }

    fn url(&self, id: u32) -> Option<String> {
        self.0.url(id)
    }
}

/// Reads `root`, a window, the way the user would read it. `focused` is the node with the keyboard focus, if any.
#[uniffi::export]
pub fn read_page(source: Arc<dyn PageSource>, root: u32, focused: Option<u32>) -> Reading {
    text::read(&Foreign(source), root, focused)
}

/// The shallowest document under `root`.
#[uniffi::export]
pub fn find_page_document(source: Arc<dyn PageSource>, root: u32) -> Option<Document> {
    text::find_document(&Foreign(source), root)
}

/// A copy of `root` and what is under it, as JSON for `read_saved_page`.
#[uniffi::export]
pub fn snapshot_page(source: Arc<dyn PageSource>, root: u32, focused: Option<u32>) -> String {
    text::snapshot(&Foreign(source), root, focused)
}

#[derive(Debug, uniffi::Error)]
pub enum PageError {
    NotSaved { message: String },
}

impl fmt::Display for PageError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let Self::NotSaved { message } = self;
        f.write_str(message)
    }
}

impl std::error::Error for PageError {}

/// Reads a saved window the way a live one is read.
#[uniffi::export]
pub fn read_saved_page(json: String) -> Result<Reading, PageError> {
    text::read_saved(&json).map_err(|e| PageError::NotSaved {
        message: e.to_string(),
    })
}

#[uniffi::export]
pub fn is_back_matter(heading: String) -> bool {
    text::is_back_matter(&heading)
}

#[uniffi::export]
pub fn is_table_row(text: String) -> bool {
    text::is_table_row(&text)
}

#[derive(uniffi::Record)]
pub struct LineAt {
    pub page: u32,
    pub index: u32,
}

/// The paragraphs, by page and index, that are running headers, footers, or page numbers.
#[uniffi::export]
pub fn running_lines(pages: Vec<Vec<String>>) -> Vec<LineAt> {
    text::running_lines(&pages)
        .into_iter()
        .map(|(page, index)| LineAt {
            page: page as u32,
            index: index as u32,
        })
        .collect()
}

/// Where the blocks of a page are on screen.
#[uniffi::export(with_foreign)]
pub trait BlockExtents: Send + Sync {
    fn extent(&self, block: u32) -> Option<Rect>;
}

struct ForeignExtents(Arc<dyn BlockExtents>);

impl start::BlockExtents for ForeignExtents {
    fn extent(&self, block: u32) -> Option<Rect> {
        self.0.extent(block)
    }
}

/// Where to start reading `count` blocks of a web page or a PDF, shown on `screen`.
#[uniffi::export]
pub fn web_start(
    count: u32,
    screen: Rect,
    selection: Option<Selection>,
    extents: Arc<dyn BlockExtents>,
) -> Start {
    start::web_start(count, screen, selection, &ForeignExtents(extents))
}

/// Where to start reading a text area, whose lines are its blocks. `line_offsets` has where each line starts.
#[uniffi::export]
pub fn text_area_start(
    line_offsets: Vec<u32>,
    visible: Option<TextRange>,
    selected: Option<TextRange>,
) -> Start {
    start::text_area_start(&line_offsets, visible, selected)
}

/// The line of a text area that holds `location`.
#[uniffi::export]
pub fn text_area_line(line_offsets: Vec<u32>, location: u32) -> u32 {
    start::text_area_line(&line_offsets, location)
}
