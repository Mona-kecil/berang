//! Where the user is on a web page: the text they selected, or a caret left by a click.
//!
//! Chromium reports a selection or caret on every node that holds it, from the document down to the text
//! leaf. Reading starts at the first block under that leaf and continues to the end of the page.

use berang_text::page::start::Selection;
use berang_text::page::{NodeId, PageBlock};

/// What a node reports about the selection inside it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mark {
    Range,
    Caret,
}

const MAX_DEPTH: usize = 60;

/// The nodes from `root` down to the first leaf that holds the selection or caret, and whether it is a range.
/// `mark` says whether a node holds either.
pub fn path(
    root: NodeId,
    children: impl Fn(NodeId) -> Vec<NodeId>,
    mark: impl Fn(NodeId) -> Option<Mark>,
) -> Option<(Vec<NodeId>, Mark)> {
    let found = mark(root)?;
    let mut path = vec![root];
    while path.len() < MAX_DEPTH {
        let node = *path.last()?;
        match children(node)
            .into_iter()
            .find(|&child| mark(child).is_some())
        {
            Some(child) => path.push(child),
            None => break,
        }
    }
    Some((path, found))
}

/// The selection as the block that holds it. The deepest node in `path` that shows text in a block decides.
pub fn selection(path: &[NodeId], mark: Mark, blocks: &[PageBlock]) -> Option<Selection> {
    let block = path.iter().rev().find_map(|&node| {
        blocks
            .iter()
            .position(|block| block.runs.iter().any(|run| run.node == node))
    })? as u32;
    Some(match mark {
        Mark::Range => Selection::Range { block },
        Mark::Caret => Selection::Caret { block },
    })
}

#[cfg(test)]
mod tests {
    use berang_text::page::{BlockKind, PageRun};

    use super::*;

    /// 0 is the document, 1 a landmark, 2..=4 paragraphs, 5..=7 their text.
    fn children(node: NodeId) -> Vec<NodeId> {
        match node {
            0 => vec![1],
            1 => vec![2, 3, 4],
            2 => vec![5],
            3 => vec![6],
            4 => vec![7],
            _ => vec![],
        }
    }

    fn block(node: NodeId) -> PageBlock {
        PageBlock {
            kind: BlockKind::Text,
            text: "Otters swim.".into(),
            runs: vec![PageRun {
                node,
                start: 0,
                end: 12,
                offset: 0,
            }],
        }
    }

    fn blocks() -> Vec<PageBlock> {
        vec![block(5), block(6), block(7)]
    }

    #[test]
    fn a_page_without_a_selection_has_no_path() {
        assert_eq!(path(0, children, |_| None), None);
    }

    #[test]
    fn the_path_follows_the_first_node_that_holds_the_selection() {
        let marked = |node| matches!(node, 0 | 1 | 3 | 4 | 6 | 7).then_some(Mark::Range);
        assert_eq!(
            path(0, children, marked),
            Some((vec![0, 1, 3, 6], Mark::Range))
        );
    }

    #[test]
    fn reading_starts_at_the_block_that_holds_the_selection() {
        let path = [0, 1, 3, 6];
        assert_eq!(
            selection(&path, Mark::Range, &blocks()),
            Some(Selection::Range { block: 1 })
        );
        assert_eq!(
            selection(&path, Mark::Caret, &blocks()),
            Some(Selection::Caret { block: 1 })
        );
    }

    #[test]
    fn a_leaf_outside_every_block_falls_back_to_the_nearest_ancestor_in_one() {
        let mut blocks = blocks();
        blocks[1].runs[0].node = 3;
        assert_eq!(
            selection(&[0, 1, 3, 6], Mark::Range, &blocks),
            Some(Selection::Range { block: 1 })
        );
        assert_eq!(selection(&[0, 1, 9], Mark::Range, &blocks), None);
    }

    #[test]
    fn a_looping_tree_ends() {
        let (path, _) = path(0, |_| vec![0], |_| Some(Mark::Caret)).unwrap();
        assert_eq!(path.len(), MAX_DEPTH);
    }
}
