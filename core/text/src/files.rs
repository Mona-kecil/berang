//! Text files and typed text, which become one block per paragraph or line.

use crate::page::{BlockKind, PageBlock};

/// The blocks of a plain-text file: paragraphs separated by a blank line.
pub fn plain_text_blocks(text: &str) -> Vec<PageBlock> {
    blocks(text.split("\n\n"))
}

/// The blocks of text typed or pasted to listen to, one per line.
pub fn typed_text_blocks(text: &str) -> Vec<PageBlock> {
    blocks(text.split(|c| matches!(c, '\n'..='\r' | '\u{85}' | '\u{2028}' | '\u{2029}')))
}

fn blocks<'a>(parts: impl Iterator<Item = &'a str>) -> Vec<PageBlock> {
    parts
        .filter_map(|p| {
            let text = p.split_whitespace().collect::<Vec<_>>().join(" ");
            (!text.is_empty()).then_some(PageBlock {
                kind: BlockKind::Text,
                text,
                runs: Vec::new(),
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn texts(blocks: &[PageBlock]) -> Vec<&str> {
        blocks.iter().map(|b| b.text.as_str()).collect()
    }

    #[test]
    fn typed_text_reads_each_line_as_a_paragraph() {
        let got =
            typed_text_blocks("Dr. Rivera's flight leaves at 7:45.\n\n  Gate   B12,  she said.\n");
        assert_eq!(
            texts(&got),
            ["Dr. Rivera's flight leaves at 7:45.", "Gate B12, she said."]
        );
    }

    #[test]
    fn a_text_file_reads_blank_line_separated_paragraphs() {
        let got = plain_text_blocks("One\nline.\n\n\n  Two.\n\nThree.");
        assert_eq!(texts(&got), ["One line.", "Two.", "Three."]);
    }
}
