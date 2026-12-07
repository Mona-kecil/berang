//! The page reader, on the pages the Mac app saved with `mac/Tests/TextGrabTests/Pages/record.sh` and on small trees.

use std::fs;
use std::io::Cursor;
use std::path::PathBuf;

use berang_text::page::{PageBlock, markdown, read_saved};

fn folder() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../mac/Tests/TextGrabTests/Pages")
}

struct SavedPage {
    name: String,
    /// A PDF saves its lines, not a tree.
    is_pdf: bool,
}

fn saved_pages() -> Vec<SavedPage> {
    let tsv = fs::read_to_string(folder().join("pages.tsv")).expect("pages.tsv");
    tsv.lines()
        .skip(1)
        .map(|line| {
            let fields: Vec<&str> = line.split('\t').collect();
            SavedPage {
                name: fields[0].to_string(),
                is_pdf: fields[1] == "pdf",
            }
        })
        .collect()
}

fn unpack(name: &str) -> String {
    let packed = fs::read(folder().join(format!("{name}.json.lzma"))).expect("a saved page");
    let mut json = Vec::new();
    lzma_rs::xz_decompress(&mut Cursor::new(packed), &mut json).expect("an xz file");
    String::from_utf8(json).expect("UTF-8")
}

fn read_text(json: &str) -> String {
    markdown(&read_saved(json).expect("a saved page").blocks)
}

fn texts(blocks: &[PageBlock]) -> Vec<&str> {
    blocks.iter().map(|b| b.text.as_str()).collect()
}

fn first_difference(got: &str, want: &str) -> String {
    let (g, w): (Vec<&str>, Vec<&str>) = (got.split('\n').collect(), want.split('\n').collect());
    let line = g
        .iter()
        .zip(&w)
        .position(|(a, b)| a != b)
        .unwrap_or(g.len().min(w.len()));
    format!(
        "differs at line {}\n  want: {:?}\n  got:  {:?}",
        line + 1,
        w.get(line),
        g.get(line)
    )
}

#[test]
fn reads_every_saved_page() {
    let pages: Vec<SavedPage> = saved_pages().into_iter().filter(|p| !p.is_pdf).collect();
    assert_eq!(pages.len(), 28);
    let failures: Vec<String> = pages
        .iter()
        .filter_map(|page| {
            let json = unpack(&page.name);
            let home = std::env::var("HOME").unwrap_or_default();
            assert!(
                !json.contains(&home) || home.is_empty(),
                "{} holds a home folder path",
                page.name
            );
            let want = fs::read_to_string(folder().join(format!("{}.md", page.name)))
                .expect("the page's .md");
            let got = read_text(&json);
            (got != want).then(|| format!("{} {}", page.name, first_difference(&got, &want)))
        })
        .collect();
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

#[test]
fn reads_linux_saved_pages() {
    let folder = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/pages");
    let mut count = 0;
    for entry in fs::read_dir(&folder).expect("Linux pages") {
        let path = entry.expect("page").path();
        if path.extension().is_none_or(|ext| ext != "json") {
            continue;
        }
        count += 1;
        let json = fs::read_to_string(&path).expect("saved AT-SPI tree");
        let home = std::env::var("HOME").unwrap_or_default();
        assert!(
            home.is_empty() || !json.contains(&home),
            "private home path in {}",
            path.display()
        );
        let want = fs::read_to_string(path.with_extension("md")).expect("expected reading");
        let got = read_text(&json);
        assert_eq!(
            got,
            want,
            "{} {}",
            path.display(),
            first_difference(&got, &want)
        );
        assert!(!got.contains("Editor menu must never be spoken"));
    }
    assert!(count >= 2, "Chromium and a GTK text view are recorded");
}

/// A MediaWiki site that wraps the article in a div whose only class is mw-parser-output, as some wikis do, is read.
/// On Wikipedia that wrapper alone holds a page indicator, such as the coordinates, which is skipped.
#[test]
fn reads_an_article_wrapped_in_parser_output_alone() {
    let json = r#"
    {"r": "window", "c": [{"r": "document", "c": [{"r": "group", "s": "main", "c": [
        {"r": "group", "k": ["mw-parser-output"], "c": [
            {"r": "text", "v": "Coordinates: 6°11′S 106°50′E"}
        ]},
        {"r": "group", "k": ["mw-parser-output"], "c": [
            {"r": "heading", "c": [{"r": "text", "v": "History"}]},
            {"r": "group", "c": [{"r": "text", "v": "The town grew around its harbour."}]}
        ]}
    ]}]}]}"#;
    assert_eq!(
        texts(&read_saved(json).unwrap().blocks),
        ["History", "The town grew around its harbour."]
    );
}

/// Books shows a page as a web area holding one text node per paragraph, with no rendered text.
#[test]
fn reads_each_books_paragraph_as_a_block() {
    let json = r#"
    {"r": "window", "c": [{"r": "group", "s": "iOSContentGroup", "c": [
        {"r": "control", "v": "Page 9"},
        {"r": "document", "c": [
            {"r": "text", "v": "• Why folk remedies persist"},
            {"r": "text", "v": "A few years ago, he started teaching."},
            {"r": "text", "v": "We wanted to take apart sticky ideas"}
        ]}
    ]}]}"#;
    assert_eq!(
        texts(&read_saved(json).unwrap().blocks),
        [
            "• Why folk remedies persist",
            "A few years ago, he started teaching.",
            "We wanted to take apart sticky ideas"
        ]
    );
}

/// A Chrome PDF page: lines end in "\r\n", and a link splits the second line.
#[test]
fn reads_chromes_pdf_pages_by_line() {
    let json = r#"
    {"r": "window", "c": [{"r": "document", "c": [{"r": "document", "u": "chrome-extension://mhjfbmdgcfjbbpaeojofohoefgiehjai/index.html", "c": [
      {"r": "group", "s": "region", "c": [
        {"r": "text", "v": "Life in the Water\r\nOtters have long webbed feet that help them swim (see\r\nthe work of "},
        {"r": "other", "c": [{"r": "text", "v": "Kruuk"}]},
        {"r": "text", "v": "). They need a high metab-\r\nolic rate.\r\n"}
      ]}
    ]}]}]}"#;
    assert_eq!(
        texts(&read_saved(json).unwrap().blocks),
        [
            "Life in the Water",
            "Otters have long webbed feet that help them swim (see the work of Kruuk ). They need a high metabolic rate."
        ]
    );
}

#[test]
fn knows_page_numbers() {
    use berang_text::page::is_page_number;
    for text in [
        "12",
        " 7 ",
        "xiv",
        "- 12 -",
        "Page 3",
        "page 3 of 10",
        "3 / 10",
    ] {
        assert!(is_page_number(text), "{text}");
    }
    for text in ["12 otters", "Introduction", "Chapter 3"] {
        assert!(!is_page_number(text), "{text}");
    }
}

#[test]
fn drops_headers_and_footers_that_repeat() {
    use berang_text::page::running_lines;
    let pages: Vec<Vec<String>> = [
        vec!["Field Notes · 1", "Otters swim.", "Otters eat.", "1"],
        vec!["Field Notes · 2", "Otters sleep.", "2"],
    ]
    .iter()
    .map(|p| p.iter().map(|s| s.to_string()).collect())
    .collect();
    let mut got: Vec<_> = running_lines(&pages).into_iter().collect();
    got.sort();
    assert_eq!(got, [(0, 0), (0, 3), (1, 0), (1, 2)]);
}

#[test]
fn a_table_row_has_numbers() {
    use berang_text::page::is_table_row;
    assert!(is_table_row("LLaMA 7B 67.0% 3.3 12.5"));
    assert!(!is_table_row("Otters have 4 webbed feet."));
}
