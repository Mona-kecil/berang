//! EPUBs and PDFs, on the fixtures and saved pages the Mac app's tests used.

use std::fs;
use std::io::Cursor;
use std::path::PathBuf;

use berang_text::epub::{Zip, read_epub};
use berang_text::page::{BlockKind, PageBlock, markdown};
use berang_text::pdf::read_saved_pdf;

fn folder() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../mac/Tests/TextGrabTests/Pages")
}

/// otters.epub comes from fixtures/otters-epub.sh.
fn book() -> PathBuf {
    folder().join("fixtures/otters.epub")
}

fn shown(blocks: &[PageBlock]) -> Vec<String> {
    blocks
        .iter()
        .map(|b| match b.kind {
            BlockKind::Heading => format!("# {}", b.text),
            BlockKind::Text => b.text.clone(),
        })
        .collect()
}

const EXPECTED: [&str; 9] = [
    "Field Notes on Otters",
    "Copyright 2026",
    "# Life in the Water",
    "Otters are distinguished by their long, slim bodies, powerful webbed feet for swimming, and their dense fur, which keeps them warm and buoyant.",
    "Some species are adapted to cold waters and need a high metabolic rate to stay warm.",
    "# How Otters Hunt",
    "Otters find prey with their whiskers, which sense movement in murky water.",
    "Sea otters use stones as tools.",
    "River otters hunt at night.",
];

#[test]
fn reads_an_epub_in_spine_order_from_where_its_text_starts() {
    let epub = read_epub(&book()).expect("an EPUB");
    assert_eq!(shown(&epub.blocks), EXPECTED);
    assert_eq!(epub.start, 2);
}

/// Books keeps an EPUB unzipped, as a folder.
#[test]
fn reads_an_unzipped_epub() {
    let data = fs::read(book()).unwrap();
    let zip = Zip::new(&data).expect("a zip");
    let dir = std::env::temp_dir().join(format!("berang-otters-{}.epub", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    for name in zip.names().iter().filter(|n| !n.ends_with('/')) {
        let path = dir.join(name);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, zip.file(name).expect("a file")).unwrap();
    }
    let epub = read_epub(&dir);
    let _ = fs::remove_dir_all(&dir);
    let epub = epub.expect("an EPUB");
    assert_eq!(epub.blocks.len(), EXPECTED.len());
    assert_eq!(epub.start, 2);
}

#[test]
fn a_file_that_is_not_an_epub_is_refused() {
    assert!(read_epub(&folder().join("pages.tsv")).is_none());
    assert!(read_epub(&folder().join("missing.epub")).is_none());
}

fn unpack(name: &str) -> String {
    let packed = fs::read(folder().join(format!("{name}.json.lzma"))).expect("a saved PDF");
    let mut json = Vec::new();
    lzma_rs::xz_decompress(&mut Cursor::new(packed), &mut json).expect("an xz file");
    String::from_utf8(json).expect("UTF-8")
}

#[test]
fn reads_every_saved_pdf() {
    let tsv = fs::read_to_string(folder().join("pages.tsv")).expect("pages.tsv");
    let names: Vec<&str> = tsv
        .lines()
        .skip(1)
        .map(|l| l.split('\t').collect::<Vec<_>>())
        .filter(|f| f[1] == "pdf")
        .map(|f| f[0])
        .collect();
    assert_eq!(names.len(), 2);
    for name in names {
        let want = fs::read_to_string(folder().join(format!("{name}.md"))).expect("the .md");
        let got = markdown(&read_saved_pdf(&unpack(name)).expect("a saved PDF"));
        assert!(got == want, "{name} differs from its .md");
    }
}
