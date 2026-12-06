use super::{BlockKind, NodeId, PageBlock, PageRun};

const NEWLINE: u16 = b'\n' as u16;
const SPACE: u16 = b' ' as u16;

struct Piece {
    node: NodeId,
    text: String,
    offset: u32,
    /// A skipped piece is text the browser shows but the listener should not hear, such as a caption.
    skipped: bool,
}

/// The pieces of text that make up one or more blocks, each from a node.
#[derive(Default)]
pub struct BlockBuilder {
    pieces: Vec<Piece>,
}

struct Aligned {
    blocks: Vec<PageBlock>,
    found: usize,
    missing: usize,
}

impl BlockBuilder {
    pub fn append(&mut self, text: &str, node: NodeId, offset: u32) {
        self.pieces.push(Piece {
            node,
            text: text.to_string(),
            offset,
            skipped: false,
        });
    }

    /// Marks where skipped text sits in the rendered text, so a later piece that repeats it, like a
    /// paragraph that starts with its figure's caption, is not matched there.
    pub fn skip(&mut self, text: &str, node: NodeId) {
        self.pieces.push(Piece {
            node,
            text: text.to_string(),
            offset: 0,
            skipped: true,
        });
    }

    /// `rendered` is the browser's own text for the node. Safari trims the text pieces, so joining them loses the
    /// spaces around links, and neither browser puts line breaks in the pieces.
    pub fn build(&self, kind: BlockKind, rendered: Option<&str>) -> Vec<PageBlock> {
        build_all(kind, std::slice::from_ref(self), rendered).remove(0)
    }

    /// Finds each piece in `source`, in order, then makes one block per line of `source`. Each block spans its first
    /// piece to its last, which drops list markers and nested blocks. A piece the browser does not show, like a
    /// media player's "Elapsed: 0 seconds", is left out. The search starts at `start` and moves it past the last
    /// piece found. `found` and `missing` count the UTF-16 units of the pieces.
    fn align(&self, kind: BlockKind, source: &str, start: &mut usize) -> Aligned {
        let hay: Vec<u16> = squash(source, true).encode_utf16().collect();
        let count = |range: &[u16]| range.iter().filter(|&&u| u == NEWLINE).count() as i64;
        // `before_skip` is where the search stood before skipped text moved it on. The browser can put skipped
        // text, like a floated caption, after the next piece, so that piece is searched for from there too.
        let mut cursor = *start;
        let mut lines: Vec<Vec<PageRun>> = Vec::new();
        let (mut line, mut newlines) = (-1i64, 0i64);
        let (mut before_skip, mut found, mut missing) = (None, 0, 0);
        for p in &self.pieces {
            let raw = p.text.replace('\u{FFFC}', "");
            let piece = squash(&raw, false);
            if piece.is_empty() {
                continue;
            }
            let needle: Vec<u16> = piece.encode_utf16().collect();
            if p.skipped {
                if let Some(at) = find(&needle, &hay, cursor) {
                    before_skip = before_skip.or(Some(cursor));
                    newlines += count(&hay[cursor..at + needle.len()]);
                    cursor = at + needle.len();
                }
                continue;
            }
            if let Some(from) = before_skip
                && find(&needle, &hay, cursor).is_none()
            {
                newlines -= count(&hay[from..cursor]);
                cursor = from;
            }
            before_skip = None;
            let Some(at) = find(&needle, &hay, cursor) else {
                missing += needle.len();
                continue;
            };
            found += needle.len();
            let lead = utf16_len(&raw) - utf16_len(raw.trim_start_matches(char::is_whitespace));
            let run = PageRun {
                node: p.node,
                start: at as u32,
                end: (at + needle.len()) as u32,
                offset: p.offset + lead,
            };
            newlines += count(&hay[cursor..at]);
            if newlines == line {
                lines.last_mut().expect("a line").push(run);
            } else {
                lines.push(vec![run]);
                line = newlines;
            }
            cursor = at + needle.len();
        }
        *start = cursor;
        let blocks = lines
            .into_iter()
            .map(|runs| {
                let (from, to) = (runs[0].start as usize, runs[runs.len() - 1].end as usize);
                let text: Vec<u16> = hay[from..to]
                    .iter()
                    .map(|&u| if u == NEWLINE { SPACE } else { u })
                    .collect();
                PageBlock {
                    kind,
                    text: String::from_utf16_lossy(&text),
                    runs: runs
                        .into_iter()
                        .map(|r| PageRun {
                            start: r.start - from as u32,
                            end: r.end - from as u32,
                            ..r
                        })
                        .collect(),
                }
            })
            .collect();
        Aligned {
            blocks,
            found,
            missing,
        }
    }
}

/// The blocks of each builder, from the parts of one node in order. Each is looked for in `rendered` after the one
/// before it. When most of the pieces are missing from `rendered`, each builder joins its own.
pub fn build_all(
    kind: BlockKind,
    builders: &[BlockBuilder],
    rendered: Option<&str>,
) -> Vec<Vec<PageBlock>> {
    let mut start = 0;
    let aligned: Option<Vec<Aligned>> = rendered.map(|r| {
        builders
            .iter()
            .map(|b| b.align(kind, r, &mut start))
            .collect()
    });
    let blocks: Vec<Vec<PageBlock>> = match aligned {
        Some(aligned)
            if aligned.iter().map(|a| a.found).sum::<usize>()
                >= aligned.iter().map(|a| a.missing).sum::<usize>() =>
        {
            aligned.into_iter().map(|a| a.blocks).collect()
        }
        _ => builders
            .iter()
            .map(|b| {
                let joined: String = b
                    .pieces
                    .iter()
                    .filter(|p| !p.skipped)
                    .map(|p| p.text.as_str())
                    .collect();
                let aligned = b.align(kind, &joined, &mut 0);
                if aligned.found >= aligned.missing {
                    aligned.blocks
                } else {
                    Vec::new()
                }
            })
            .collect(),
    };
    blocks
        .into_iter()
        .map(|mut bs| {
            bs.retain(|b| b.text.chars().any(|c| c.is_alphanumeric()));
            bs
        })
        .collect()
}

pub fn utf16_len(s: &str) -> u32 {
    s.encode_utf16().count() as u32
}

fn is_newline(c: char) -> bool {
    matches!(c, '\u{A}'..='\u{D}' | '\u{85}' | '\u{2028}' | '\u{2029}')
}

/// Collapses each whitespace run to one space (or one newline, if it holds one and `keep_lines`) and trims.
fn squash(s: &str, keep_lines: bool) -> String {
    let mut out = String::new();
    let mut gap: Option<char> = None;
    for c in s.chars().filter(|&c| c != '\u{FFFC}') {
        if c.is_whitespace() {
            if keep_lines && is_newline(c) {
                gap = Some('\n');
            } else if gap.is_none() {
                gap = Some(' ');
            }
        } else {
            if let Some(g) = gap
                && !out.is_empty()
            {
                out.push(g);
            }
            gap = None;
            out.push(c);
        }
    }
    out
}

/// Index of `needle` in `hay` at or after `start`, where a newline in `hay` matches a space.
fn find(needle: &[u16], hay: &[u16], start: usize) -> Option<usize> {
    if start > hay.len() || needle.len() > hay.len() - start {
        return None;
    }
    (start..=hay.len() - needle.len()).find(|&i| {
        needle
            .iter()
            .enumerate()
            .all(|(j, &c)| hay[i + j] == c || (c == SPACE && hay[i + j] == NEWLINE))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn build(pieces: &[&str], rendered: Option<&str>) -> Vec<PageBlock> {
        let mut b = BlockBuilder::default();
        for p in pieces {
            b.append(p, 0, 0);
        }
        b.build(BlockKind::Text, rendered)
    }

    fn texts(blocks: &[PageBlock]) -> Vec<&str> {
        blocks.iter().map(|b| b.text.as_str()).collect()
    }

    fn ranges(block: &PageBlock) -> Vec<(u32, u32)> {
        block.runs.iter().map(|r| (r.start, r.end)).collect()
    }

    #[test]
    fn restores_spaces_safari_trims_around_links() {
        let blocks = build(
            &["Otters are in the", "subfamily", "Lutrinae."],
            Some("Otters are in the subfamily Lutrinae."),
        );
        assert_eq!(texts(&blocks), ["Otters are in the subfamily Lutrinae."]);
        assert_eq!(ranges(&blocks[0]), [(0, 17), (18, 27), (28, 37)]);
    }

    #[test]
    fn joins_pieces_when_rendered_text_is_missing() {
        assert_eq!(
            texts(&build(&["Otters are ", "webbed", " feet."], None)),
            ["Otters are webbed feet."]
        );
    }

    #[test]
    fn falls_back_when_rendered_text_disagrees() {
        assert_eq!(
            texts(&build(&["Hello ", "world"], Some("Something else"))),
            ["Hello world"]
        );
    }

    #[test]
    fn leaves_out_a_piece_the_browser_does_not_show() {
        let blocks = build(
            &[
                "First",
                "paragraph.",
                "Elapsed: 0 seconds",
                "Second",
                "paragraph.",
            ],
            Some("First paragraph.\nSecond paragraph."),
        );
        assert_eq!(texts(&blocks), ["First paragraph.", "Second paragraph."]);
    }

    #[test]
    fn splits_at_line_breaks() {
        let blocks = build(
            &["July 2023", "If you collected lists.", "Partly my goal."],
            Some("July 2023\n\nIf you collected lists.\n\nPartly my goal."),
        );
        assert_eq!(
            texts(&blocks),
            ["July 2023", "If you collected lists.", "Partly my goal."]
        );
        assert_eq!(ranges(&blocks[1]), [(0, 23)]);
    }

    #[test]
    fn drops_list_markers_and_nested_text_outside_the_pieces() {
        let blocks = build(
            &["Genus ", "Lutra"],
            Some("• Genus Lutra\n• †Lutra euxena – Malta"),
        );
        assert_eq!(texts(&blocks), ["Genus Lutra"]);
    }

    #[test]
    fn keeps_offset_into_node_past_leading_space() {
        let blocks = build(&["a", "  b"], None);
        assert_eq!(blocks[0].text, "a b");
        assert_eq!(blocks[0].runs[1].offset, 2);
    }

    #[test]
    fn skipped_text_does_not_catch_a_repeat() {
        let mut b = BlockBuilder::default();
        b.skip("KAI Commuter", 0);
        b.append("KAI Commuter", 0, 0);
        b.append(" connects the city.", 0, 0);
        let blocks = b.build(
            BlockKind::Text,
            Some("KAI Commuter\nKAI Commuter connects the city."),
        );
        assert_eq!(texts(&blocks), ["KAI Commuter connects the city."]);
    }

    #[test]
    fn splits_at_line_breaks_inside_skipped_text() {
        let mut b = BlockBuilder::default();
        b.append("Before.", 0, 0);
        b.skip("Caption\nline two", 0);
        b.append("After.", 0, 0);
        let blocks = b.build(BlockKind::Text, Some("Before.\nCaption\nline two\nAfter."));
        assert_eq!(texts(&blocks), ["Before.", "After."]);
    }

    #[test]
    fn finds_a_piece_the_browser_put_before_skipped_text() {
        let mut b = BlockBuilder::default();
        b.append("Intro.", 0, 0);
        b.skip("Floated caption", 0);
        b.append("Next.", 0, 0);
        b.append("Last.", 0, 0);
        let blocks = b.build(
            BlockKind::Text,
            Some("Intro.\nNext.\nFloated caption\nLast."),
        );
        assert_eq!(texts(&blocks), ["Intro.", "Next.", "Last."]);
    }

    #[test]
    fn drops_blocks_without_words() {
        assert!(build(&["\u{FFFC}", " | "], None).is_empty());
    }
}
