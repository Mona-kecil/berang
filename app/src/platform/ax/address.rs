//! The address of a window's document, which names the page for Berang's saved positions.

use std::path::PathBuf;

/// The address without its `#fragment`, so every section of a page shares one address.
pub fn without_fragment(url: &str) -> String {
    url.split_once('#')
        .map_or(url, |(address, _)| address)
        .to_owned()
}

/// The file an address names, for a `file:` address on this computer.
pub fn file_path(url: &str) -> Option<PathBuf> {
    let rest = url.strip_prefix("file://")?;
    let path = rest.strip_prefix("localhost").unwrap_or(rest);
    if !path.starts_with('/') {
        return None;
    }
    let path = path.split(['?', '#']).next().unwrap_or(path);
    let mut bytes = Vec::with_capacity(path.len());
    let mut rest = path.bytes();
    while let Some(byte) = rest.next() {
        if byte != b'%' {
            bytes.push(byte);
            continue;
        }
        let hex = [rest.next()?, rest.next()?];
        bytes.push(u8::from_str_radix(std::str::from_utf8(&hex).ok()?, 16).ok()?);
    }
    String::from_utf8(bytes).ok().map(PathBuf::from)
}

/// The host and the path of an address with a scheme, such as `https://docs.google.com/document/d/1`.
fn host_and_path(url: &str) -> Option<(&str, &str)> {
    let (_, rest) = url.split_once("://")?;
    let end = rest.find(['?', '#']).unwrap_or(rest.len());
    let rest = &rest[..end];
    Some(match rest.find('/') {
        Some(slash) => (&rest[..slash], &rest[slash..]),
        None => (rest, ""),
    })
}

pub fn is_google_doc(url: &str) -> bool {
    host_and_path(url)
        .is_some_and(|(host, path)| host == "docs.google.com" && path.starts_with("/document/"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_section_of_a_page_shares_one_address() {
        assert_eq!(
            without_fragment("https://en.wikipedia.org/wiki/Otter#Diet"),
            "https://en.wikipedia.org/wiki/Otter"
        );
        assert_eq!(
            without_fragment("https://example.test/a?b=1"),
            "https://example.test/a?b=1"
        );
        assert_eq!(without_fragment("file:///tmp/a.txt"), "file:///tmp/a.txt");
    }

    #[test]
    fn a_file_address_names_a_path() {
        assert_eq!(
            file_path("file:///Users/me/My%20Books/%C3%89t%C3%A9.pdf"),
            Some(PathBuf::from("/Users/me/My Books/Été.pdf"))
        );
        assert_eq!(
            file_path("file://localhost/tmp/a.pdf"),
            Some(PathBuf::from("/tmp/a.pdf"))
        );
        assert_eq!(file_path("https://example.test/a.pdf"), None);
        assert_eq!(file_path("file://other-host/a.pdf"), None);
        assert_eq!(file_path("file:///tmp/%zz.pdf"), None);
        assert_eq!(file_path("file:///tmp/%2"), None);
    }

    #[test]
    fn recognizes_a_google_doc() {
        assert!(is_google_doc("https://docs.google.com/document/d/abc/edit"));
        assert!(is_google_doc(
            "https://docs.google.com/document/d/abc/edit?tab=t.0#heading=h.1"
        ));
        assert!(!is_google_doc("https://docs.google.com/spreadsheets/d/abc"));
        assert!(!is_google_doc("https://docs.google.com"));
        assert!(!is_google_doc("https://example.test/document/d/abc"));
        assert!(!is_google_doc("not an address"));
    }
}
