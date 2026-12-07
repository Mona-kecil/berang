//! The address of a window's document, which names the page for Berang's saved positions.

/// The address without its `#fragment`, so every section of a page shares one address.
pub fn without_fragment(url: &str) -> String {
    url.split_once('#')
        .map_or(url, |(address, _)| address)
        .to_owned()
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
