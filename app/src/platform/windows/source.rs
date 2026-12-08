use anyhow::{Result, ensure};
use berang_text::page::start::{Rect, Start, StartPoint, TextRange, text_area_start};
use berang_text::page::{Details, NodeId, NodeInfo, PageSource, Reading, Role, ViewportKind};
use berang_voice::audio::Gate;

use super::roles::{self, Control, Landmark};

const MAX_NODES: usize = 30_000;
const MAX_DEPTH: usize = 100;

#[derive(Clone, Default)]
pub struct Properties {
    pub control: Control,
    pub aria: String,
    pub landmark: Landmark,
    pub name: String,
    pub classes: String,
    pub bounds: Option<Rect>,
    pub offscreen: bool,
    pub focused: bool,
    pub password: bool,
    pub heading: bool,
    pub dialog: bool,
    pub editor: bool,
}

/// A node in a UIA cache. Only text ranges and table patterns need more than the cache.
pub trait CachedNode: Sized {
    fn properties(&self) -> Properties;
    fn children(&self) -> Result<Vec<Self>>;
    fn editor_text(&self) -> Option<String>;
    fn editor_ranges(&self) -> (Option<TextRange>, Option<TextRange>);
    fn browser_start(&self, _: &[(u32, &Self)], _: Option<u32>) -> Option<Start> {
        None
    }
    fn column_headers(&self) -> u32 {
        0
    }
}

struct Entry<N> {
    node: Option<N>,
    info: NodeInfo,
    details: Details,
    bounds: Option<Rect>,
    offscreen: bool,
    /// The heading or link whose name this text was made from, which has the element that shows it.
    owner: Option<NodeId>,
}

pub struct Source<N> {
    entries: Vec<Entry<N>>,
    pub focused: Option<NodeId>,
}

impl<N: CachedNode> Source<N> {
    pub fn new(node: N, gate: &Gate) -> Result<Self> {
        let mut source = Self {
            entries: Vec::new(),
            focused: None,
        };
        source.add(node, gate, 0)?;
        Ok(source)
    }

    fn add(&mut self, node: N, gate: &Gate, depth: usize) -> Result<NodeId> {
        ensure!(!gate.stopped(), "Read was cancelled");
        ensure!(
            self.entries.len() < MAX_NODES && depth < MAX_DEPTH,
            "UI Automation tree is too large"
        );
        let props = node.properties();
        let mut role = roles::role(
            props.control,
            &props.aria,
            props.heading,
            props.password,
            props.editor,
        );
        let mut value = match role {
            Role::Text => Some(props.name.clone()),
            Role::TextArea => node.editor_text(),
            _ => None,
        };
        if role == Role::TextArea && value.as_ref().is_none_or(|text| text.trim().is_empty()) {
            role = Role::Control;
            value = None;
        }
        let children = match role {
            Role::Text | Role::TextArea | Role::Control | Role::Image | Role::ListMarker => {
                Vec::new()
            }
            _ => node.children()?,
        };
        let id = self.entries.len() as NodeId;
        let details = Details {
            is_figure: props.aria == "figure",
            classes: if role == Role::Group {
                props
                    .classes
                    .split_ascii_whitespace()
                    .map(str::to_owned)
                    .collect()
            } else {
                Default::default()
            },
        };
        self.entries.push(Entry {
            node: Some(node),
            info: NodeInfo {
                role,
                purpose: roles::purpose(&props.aria, props.landmark, props.dialog),
                value,
                children: Vec::new(),
            },
            details,
            bounds: props.bounds,
            offscreen: props.offscreen,
            owner: None,
        });
        if props.focused && !props.offscreen {
            self.focused = Some(id);
        }
        let mut children = children
            .into_iter()
            .map(|child| self.add(child, gate, depth + 1))
            .collect::<Result<Vec<_>>>()?;
        if children.is_empty()
            && (role == Role::Heading || props.control == Control::Link)
            && !props.name.is_empty()
        {
            ensure!(
                self.entries.len() < MAX_NODES,
                "UI Automation tree is too large"
            );
            children.push(self.entries.len() as NodeId);
            self.entries.push(Entry {
                node: None,
                info: NodeInfo {
                    role: Role::Text,
                    value: Some(props.name),
                    ..NodeInfo::default()
                },
                details: Details::default(),
                bounds: props.bounds,
                offscreen: props.offscreen,
                owner: Some(id),
            });
        }
        self.entries[id as usize].info.children = children;
        Ok(id)
    }

    /// The element that shows `id`'s text: its own, or its owner's when it is a name made into text.
    pub fn element(&self, id: NodeId) -> Option<&N> {
        let entry = &self.entries[id as usize];
        entry.node.as_ref().or_else(|| {
            let owner = entry.owner?;
            self.entries[owner as usize].node.as_ref()
        })
    }

    pub fn start(&self, reading: &Reading) -> Start {
        let viewport = &self.entries[reading.viewport as usize];
        if reading.viewport_kind == ViewportKind::TextArea
            && let Some(node) = &viewport.node
        {
            let (visible, selected) = node.editor_ranges();
            let offsets: Vec<u32> = reading
                .blocks
                .iter()
                .map(|block| block.runs[0].offset)
                .collect();
            return text_area_start(&offsets, visible, selected);
        }
        let screen = viewport.bounds.or(self.entries[0].bounds);
        let visible = |index: usize| {
            reading.blocks[index].runs.iter().any(|run| {
                let entry = &self.entries[run.node as usize];
                !entry.offscreen
                    && entry.bounds.is_some_and(|bounds| {
                        screen.is_none_or(|screen| {
                            bounds.x < screen.x + screen.width
                                && screen.x < bounds.x + bounds.width
                                && bounds.y < screen.y + screen.height
                                && bounds.y + bounds.height
                                    > screen.y + (bounds.height / 2.0).min(24.0)
                        })
                    })
            })
        };
        // UIA can omit bounds both above and below the viewport.
        let visible = (0..reading.blocks.len())
            .find(|&index| visible(index))
            .map(|index| index as u32);
        if reading.viewport_kind == ViewportKind::Document
            && let Some(node) = &viewport.node
        {
            let anchors: Vec<_> = reading
                .blocks
                .iter()
                .enumerate()
                .filter_map(|(index, block)| {
                    block.runs.iter().find_map(|run| {
                        self.entries[run.node as usize]
                            .node
                            .as_ref()
                            .map(|node| (index as u32, node))
                    })
                })
                .collect();
            if let Some(start) = node.browser_start(&anchors, visible) {
                return start;
            }
        }
        Start {
            block: visible.unwrap_or(0),
            point: StartPoint::Screen,
        }
    }
}

impl<N: CachedNode> PageSource for Source<N> {
    fn node(&self, id: NodeId) -> NodeInfo {
        self.entries[id as usize].info.clone()
    }

    fn details(&self, id: NodeId) -> Details {
        self.entries[id as usize].details.clone()
    }

    fn rendered(&self, _: NodeId) -> Option<String> {
        None
    }

    fn column_headers(&self, id: NodeId) -> u32 {
        self.entries[id as usize]
            .node
            .as_ref()
            .map_or(0, CachedNode::column_headers)
    }

    fn url(&self, _: NodeId) -> Option<String> {
        None
    }
}
