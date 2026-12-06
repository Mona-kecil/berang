use super::blocks::{BlockBuilder, build_all, utf16_len};
use super::tree::Tree;
use super::{
    BlockKind, Document, DocumentKind, NodeId, PageBlock, Purpose, Reading, Role, ViewportKind,
    is_back_matter,
};

/// Deeper than any real page; only a tree that loops back on itself gets here.
const MAX_DEPTH: usize = 200;

const CHROME_PDF_VIEWER: &str = "chrome-extension://mhjfbmdgcfjbbpaeojofohoefgiehjai/";

pub fn read(tree: &Tree, window: NodeId, focused: Option<NodeId>) -> Reading {
    let mut reader = Reader::new(tree);
    let done = |reader: Reader, viewport, viewport_kind| Reading {
        blocks: reader.blocks,
        viewport,
        viewport_kind,
    };
    // A focused editor with text, such as a code editor in an Electron app, is what the user is reading.
    if let Some(focused) = focused
        && tree.role(focused) == Role::TextArea
        && tree.value(focused).is_some_and(|v| !v.is_empty())
    {
        reader.read_text_area(focused);
        return done(reader, focused, ViewportKind::TextArea);
    }
    let document = find_document(tree, window);
    if let Some(Document { node, kind }) = document {
        match kind {
            DocumentKind::PdfPages => {
                let pages: Vec<NodeId> = tree
                    .children(node)
                    .iter()
                    .copied()
                    .filter(|&c| tree.role(c) == Role::Page)
                    .collect();
                reader.read_pages(&pages, false);
                return done(reader, node, ViewportKind::Document);
            }
            DocumentKind::ChromePdf => {
                let pages = chrome_pdf_pages(tree, node).unwrap_or_default();
                reader.read_pages(&pages, true);
                return done(reader, node, ViewportKind::Document);
            }
            DocumentKind::Web => {
                // One article is the content (a post, a README). Several articles are a feed, read whole from main.
                let (mut main, mut articles) = (None, Vec::new());
                tree.visit(node, 40, &mut |n| {
                    match tree.purpose(n) {
                        Purpose::Main if main.is_none() => main = Some(n),
                        Purpose::Article => {
                            articles.push(n);
                            return false;
                        }
                        _ => {}
                    }
                    !tree.is_skipped(n)
                });
                reader.web = true;
                reader.layout_tables = main.is_none() && articles.is_empty();
                reader.walk(
                    if articles.len() == 1 {
                        articles[0]
                    } else {
                        main.unwrap_or(node)
                    },
                    0,
                );
                return done(reader, node, ViewportKind::Document);
            }
        }
    }
    if let Some(area) = largest_text_area(tree, window)
        && tree.value(area).is_some_and(|v| !v.is_empty())
    {
        reader.read_text_area(area);
        return done(reader, area, ViewportKind::TextArea);
    }
    reader.walk(window, 0);
    done(reader, window, ViewportKind::Window)
}

/// The web area, or the node holding a PDF's pages, whichever is shallowest, and what it holds.
pub fn find_document(tree: &Tree, window: NodeId) -> Option<Document> {
    let node = tree.first(window, 30, |n| {
        tree.role(n) == Role::Document || tree.purpose(n) == Purpose::PdfPages
    })?;
    let kind = if tree.role(node) != Role::Document {
        DocumentKind::PdfPages
    } else if chrome_pdf_pages(tree, node).is_some() {
        DocumentKind::ChromePdf
    } else {
        DocumentKind::Web
    };
    Some(Document { node, kind })
}

/// The pages of the PDF that Chrome's PDF viewer shows in this web area: each is a region of paragraphs.
fn chrome_pdf_pages(tree: &Tree, web: NodeId) -> Option<Vec<NodeId>> {
    if tree.role(web) != Role::Document {
        return None;
    }
    let viewer = tree.first(web, 6, |n| {
        tree.role(n) == Role::Document
            && tree
                .url(n)
                .is_some_and(|u| u.starts_with(CHROME_PDF_VIEWER))
    })?;
    let mut pages = Vec::new();
    tree.visit(viewer, 20, &mut |n| {
        if tree.purpose(n) == Purpose::Region {
            pages.push(n);
            return false;
        }
        true
    });
    Some(pages)
}

fn largest_text_area(tree: &Tree, window: NodeId) -> Option<NodeId> {
    let mut best: Option<(NodeId, u32)> = None;
    tree.visit(window, 30, &mut |n| {
        if tree.role(n) == Role::TextArea
            && let Some(v) = tree.value(n)
            && utf16_len(&v) > best.map_or(0, |(_, len)| len)
        {
            best = Some((n, utf16_len(&v)));
        }
        tree.role(n) != Role::TextArea
    });
    best.map(|(n, _)| n)
}

pub struct Reader<'t, 's> {
    pub tree: &'t Tree<'s>,
    pub blocks: Vec<PageBlock>,
    web: bool,
    /// Read header-less tables. Only pages without a main or article landmark still lay out text with tables.
    layout_tables: bool,
    /// Set at the first back-matter heading; nothing after it is read.
    pub done: bool,
}

/// Text gathered up to a list or heading, or the list or heading, which reads as blocks of its own.
enum Part {
    Text(BlockBuilder),
    Nested(NodeId),
}

impl<'t, 's> Reader<'t, 's> {
    pub fn new(tree: &'t Tree<'s>) -> Self {
        Self {
            tree,
            blocks: Vec::new(),
            web: false,
            layout_tables: false,
            done: false,
        }
    }

    /// A node that directly holds text is one block; everything under it joins that block.
    fn walk(&mut self, node: NodeId, depth: usize) {
        let tree = self.tree;
        if self.done
            || depth > MAX_DEPTH
            || tree.is_skipped(node) && !(self.layout_tables && tree.is_layout_table(node))
        {
            return;
        }
        let children = tree.children(node);
        let holds_text = children.iter().any(|&c| tree.role(c) == Role::Text);
        // Books shows each paragraph of a page as one text node of a web area that has no rendered text.
        if tree.role(node) == Role::Document && holds_text && tree.rendered(node).is_none() {
            for &child in children.iter() {
                if tree.role(child) == Role::Text
                    && let Some(text) = tree.value(child)
                {
                    let mut block = BlockBuilder::default();
                    block.append(&text, child, 0);
                    self.blocks.extend(block.build(BlockKind::Text, None));
                } else {
                    self.walk(child, depth + 1);
                }
            }
            return;
        }
        let is_heading = tree.role(node) == Role::Heading;
        if is_heading || holds_text {
            let mut parts = Vec::new();
            let mut block = BlockBuilder::default();
            self.collect(&mut block, node, &mut parts, 0);
            parts.push(Part::Text(block));
            let kind = if is_heading {
                BlockKind::Heading
            } else {
                BlockKind::Text
            };
            let builders: Vec<BlockBuilder> = parts
                .iter_mut()
                .filter_map(|p| {
                    if let Part::Text(b) = p {
                        Some(std::mem::take(b))
                    } else {
                        None
                    }
                })
                .collect();
            let rendered = if self.web { tree.rendered(node) } else { None };
            let mut built = build_all(kind, &builders, rendered.as_deref()).into_iter();
            for part in parts {
                if self.done {
                    return;
                }
                match part {
                    Part::Nested(n) => self.walk(n, depth + 1),
                    Part::Text(_) => {
                        for b in built.next().expect("a block list for each text part") {
                            if kind == BlockKind::Heading && is_back_matter(&b.text) {
                                self.done = true;
                                return;
                            }
                            self.blocks.push(b);
                        }
                    }
                }
            }
        } else {
            for &child in children.iter() {
                self.walk(child, depth + 1);
            }
        }
    }

    /// Gathers the text under `node`. A list or heading inside it closes the text gathered so far into `parts`, then
    /// follows it there, so it is read in its place on the page.
    fn collect(&self, block: &mut BlockBuilder, node: NodeId, parts: &mut Vec<Part>, depth: usize) {
        let tree = self.tree;
        if depth > MAX_DEPTH {
            return;
        }
        if tree.is_skipped(node) {
            if (matches!(tree.role(node), Role::Group | Role::Table)
                || tree.is_skipped_by_parent(node))
                && let Some(text) = tree.rendered(node)
            {
                block.skip(&text, node);
            }
            return;
        }
        if tree.role(node) == Role::Text
            && let Some(v) = tree.value(node)
        {
            block.append(&v, node, 0);
        }
        for &child in tree.children(node).iter() {
            if matches!(tree.role(child), Role::List | Role::Heading) {
                parts.push(Part::Text(std::mem::take(block)));
                parts.push(Part::Nested(child));
            } else {
                self.collect(block, child, parts, depth + 1);
            }
        }
    }

    fn read_text_area(&mut self, area: NodeId) {
        let value = self.tree.value(area).unwrap_or_default();
        let mut offset = 0;
        for line in value.split('\n') {
            let mut block = BlockBuilder::default();
            block.append(line, area, offset);
            self.blocks.extend(block.build(BlockKind::Text, None));
            offset += utf16_len(line) + 1;
        }
    }
}

impl Reader<'_, '_> {
    pub fn read_pages(&mut self, pages: &[NodeId], chrome: bool) {
        super::pdf_pages::read_pages(self, pages, chrome);
    }
}
