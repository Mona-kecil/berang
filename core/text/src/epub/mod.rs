//! An EPUB is a zip of XHTML chapters. Its package file lists them in reading order (the spine).

mod chapter;
mod zip;

use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::Path;

use crate::page::PageBlock;

pub use chapter::chapter_blocks;
pub use zip::Zip;

/// The blocks of a book, and the block its main text starts at.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Book {
    pub blocks: Vec<PageBlock>,
    pub start: usize,
}

/// Guide types of front matter, which reading skips when the book does not say where its text starts.
const FRONT_MATTER: [&str; 9] = [
    "cover",
    "toc",
    "title-page",
    "copyright-page",
    "dedication",
    "epigraph",
    "loi",
    "lot",
    "colophon",
];

/// The book at `path`, a zip or, as Books keeps them, a folder. None when it is not an EPUB.
pub fn read_epub(path: &Path) -> Option<Book> {
    if path.is_dir() {
        read_book(|name| fs::read(path.join(name)).ok())
    } else {
        let data = fs::read(path).ok()?;
        let zip = Zip::new(&data)?;
        read_book(|name| zip.file(name))
    }
}

/// The book whose files `file` returns by path.
pub fn read_book(file: impl Fn(&str) -> Option<Vec<u8>>) -> Option<Book> {
    let container = chapter::elements(&file("META-INF/container.xml")?);
    let package = container
        .iter()
        .find(|(name, _)| name == "rootfile")?
        .1
        .get("full-path")?
        .clone();
    let items = chapter::elements(&file(&package)?);
    let folder = parent(&package);
    let resolve = |href: &str| {
        let href = href.split('#').next().unwrap_or("");
        let path = standardize(&join(folder, href));
        percent_decode(&path).unwrap_or_else(|| href.to_string())
    };

    let mut hrefs: HashMap<&str, String> = HashMap::new();
    let mut nav: Option<String> = None;
    for (name, attributes) in &items {
        if name != "item" {
            continue;
        }
        let (Some(id), Some(href)) = (attributes.get("id"), attributes.get("href")) else {
            continue;
        };
        hrefs.insert(id, resolve(href));
        if attributes
            .get("properties")
            .is_some_and(|p| p.split(' ').any(|p| p == "nav"))
        {
            nav = Some(resolve(href));
        }
    }

    // Where the main text starts, and the front matter before it, from the EPUB 2 guide or the EPUB 3 landmarks.
    let mut body: Option<String> = None;
    let mut front: HashSet<String> = HashSet::new();
    for (name, attributes) in &items {
        if name != "reference" {
            continue;
        }
        let (Some(kind), Some(href)) = (attributes.get("type"), attributes.get("href")) else {
            continue;
        };
        let kind = kind.to_lowercase();
        if kind == "text" || kind == "bodymatter" {
            body.get_or_insert_with(|| resolve(href));
        }
        if FRONT_MATTER.contains(&kind.as_str()) {
            front.insert(resolve(href));
        }
    }
    if let Some(nav) = &nav
        && let Some(doc) = file(nav)
    {
        let nav_folder = parent(nav);
        for (name, attributes) in chapter::elements(&doc) {
            if name == "a"
                && attributes
                    .get("epub:type")
                    .is_some_and(|t| t.split(' ').any(|t| t == "bodymatter"))
                && let Some(href) = attributes.get("href")
                && body.is_none()
            {
                let href = href.split('#').next().unwrap_or("");
                body = percent_decode(&standardize(&join(nav_folder, href)));
            }
        }
    }

    let mut blocks: Vec<PageBlock> = Vec::new();
    let mut start: Option<usize> = None;
    for (name, attributes) in &items {
        if name != "itemref" || attributes.get("linear").is_some_and(|l| l == "no") {
            continue;
        }
        let Some(path) = attributes
            .get("idref")
            .and_then(|id| hrefs.get(id.as_str()))
        else {
            continue;
        };
        if nav.as_ref() == Some(path) {
            continue;
        }
        let Some(chapter) = file(path) else { continue };
        let chapter = chapter_blocks(&chapter);
        let starts_here = match &body {
            None => start.is_none() && !front.contains(path) && !chapter.is_empty(),
            Some(body) => path == body,
        };
        if starts_here {
            start.get_or_insert(blocks.len());
        }
        blocks.extend(chapter);
    }
    Some(Book {
        blocks,
        start: start.unwrap_or(0),
    })
}

fn parent(path: &str) -> &str {
    path.rfind('/').map_or("", |i| &path[..i])
}

fn join(folder: &str, href: &str) -> String {
    if folder.is_empty() {
        href.to_string()
    } else {
        format!("{folder}/{href}")
    }
}

/// The path without "." and empty parts, and with ".." applied.
fn standardize(path: &str) -> String {
    let mut parts: Vec<&str> = Vec::new();
    for part in path.split('/') {
        match part {
            "" | "." => {}
            ".." if parts.last().is_some_and(|p| *p != "..") => {
                parts.pop();
            }
            part => parts.push(part),
        }
    }
    let joined = parts.join("/");
    if path.starts_with('/') {
        format!("/{joined}")
    } else {
        joined
    }
}

/// `%20` as a space. None when the escapes do not make UTF-8.
fn percent_decode(text: &str) -> Option<String> {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' {
            let hex = text.get(i + 1..i + 3)?;
            out.push(u8::from_str_radix(hex, 16).ok()?);
            i += 3;
        } else {
            out.push(bytes[i]);
            i += 1;
        }
    }
    String::from_utf8(out).ok()
}
