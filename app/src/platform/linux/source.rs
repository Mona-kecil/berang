use std::cell::RefCell;
use std::collections::HashMap;
use std::time::{Duration, Instant};

use anyhow::{Context, Result, anyhow, ensure};
use atspi::{CoordType, ObjectRefOwned, State, StateSet};
use berang_text::page::start::{BlockExtents, Rect};
use berang_text::page::{Details, NodeId, NodeInfo, PageSource, Role};
use berang_voice::audio::Gate;
use futures_lite::future::block_on;
use futures_util::future::join_all;
use std::rc::Rc;
use zbus::blocking::{Connection, Proxy};
use zbus::proxy::CacheProperties;

use super::fetch::{self, Attributes};

struct Node {
    object: ObjectRefOwned,
    siblings: Rc<Vec<NodeId>>,
    states: Option<StateSet>,
    info: Option<NodeInfo>,
    attributes: Option<Attributes>,
}

/// A per-Read tree. Nothing from another application's tree survives into the next request.
pub struct Source<'a> {
    bus: &'a Connection,
    gate: &'a Gate,
    deadline: Instant,
    nodes: RefCell<Vec<Node>>,
    ids: RefCell<HashMap<ObjectRefOwned, NodeId>>,
    error: RefCell<Option<String>>,
}

impl<'a> Source<'a> {
    pub fn new(bus: &'a Connection, gate: &'a Gate, recording: bool) -> Self {
        Self {
            bus,
            gate,
            deadline: Instant::now() + Duration::from_secs(if recording { 30 } else { 2 }),
            nodes: RefCell::default(),
            ids: RefCell::default(),
            error: RefCell::default(),
        }
    }

    pub fn check(&self) -> Result<()> {
        ensure!(!self.gate.stopped(), "Read was cancelled");
        ensure!(
            Instant::now() < self.deadline,
            "AT-SPI tree exceeded its time budget"
        );
        if let Some(error) = self.error.borrow().as_ref() {
            return Err(anyhow!(error.clone()));
        }
        Ok(())
    }

    fn required<T: Default>(&self, result: Result<T>) -> T {
        result.unwrap_or_else(|error| {
            self.error
                .borrow_mut()
                .get_or_insert_with(|| format!("{error:#}"));
            T::default()
        })
    }

    pub fn intern(&self, object: ObjectRefOwned) -> Result<NodeId> {
        if let Some(id) = self.ids.borrow().get(&object) {
            return Ok(*id);
        }
        ensure!(object.name().is_some(), "AT-SPI returned a null object");
        let mut nodes = self.nodes.borrow_mut();
        ensure!(nodes.len() < 20_000, "AT-SPI tree exceeded 20000 nodes");
        let id = nodes.len() as NodeId;
        nodes.push(Node {
            object: object.clone(),
            siblings: Rc::new(vec![id]),
            states: None,
            info: None,
            attributes: None,
        });
        self.ids.borrow_mut().insert(object, id);
        Ok(id)
    }

    pub fn proxy(&self, id: NodeId, interface: &str) -> Result<Proxy<'_>> {
        self.check()?;
        let object = self.object(id);
        Ok(zbus::blocking::proxy::Builder::new(self.bus)
            .destination(
                object
                    .name()
                    .context("null AT-SPI object")?
                    .as_str()
                    .to_owned(),
            )?
            .path(object.path().as_str().to_owned())?
            .interface(format!("org.a11y.atspi.{interface}"))?
            .cache_properties(CacheProperties::No)
            .build()?)
    }

    pub fn object(&self, id: NodeId) -> ObjectRefOwned {
        self.nodes.borrow()[id as usize].object.clone()
    }

    pub fn states(&self, id: NodeId) -> Result<StateSet> {
        if let Some(states) = self.nodes.borrow()[id as usize].states {
            return Ok(states);
        }
        Ok(self.proxy(id, "Accessible")?.call("GetState", &())?)
    }

    fn attributes(&self, id: NodeId) -> Result<Attributes> {
        if let Some(attrs) = &self.nodes.borrow()[id as usize].attributes {
            return Ok(attrs.clone());
        }
        let attrs = self.proxy(id, "Accessible")?.call("GetAttributes", &())?;
        self.nodes.borrow_mut()[id as usize].attributes = Some(attrs);
        Ok(self.nodes.borrow()[id as usize]
            .attributes
            .clone()
            .unwrap_or_default())
    }

    pub fn children(&self, id: NodeId) -> Result<Vec<NodeId>> {
        Ok(self.info(id)?.children)
    }

    fn info(&self, id: NodeId) -> Result<NodeInfo> {
        self.check()?;
        if let Some(info) = &self.nodes.borrow()[id as usize].info {
            return Ok(info.clone());
        }
        let siblings = self.nodes.borrow()[id as usize].siblings.clone();
        for batch in siblings.chunks(32) {
            self.check()?;
            let pending: Vec<_> = batch
                .iter()
                .filter_map(|&id| {
                    let nodes = self.nodes.borrow();
                    nodes[id as usize]
                        .info
                        .is_none()
                        .then(|| (id, nodes[id as usize].object.clone()))
                })
                .collect();
            let fetched =
                block_on(join_all(pending.iter().map(|(_, object)| {
                    fetch::node(self.bus.inner(), object.clone())
                })));
            let mut descendants = Vec::new();
            for ((id, _), fetched) in pending.into_iter().zip(fetched) {
                let fetched = fetched?;
                let children = fetched
                    .children
                    .into_iter()
                    .filter(|c| c.name().is_some())
                    .map(|c| self.intern(c))
                    .collect::<Result<Vec<_>>>()?;
                descendants.extend(children.iter().copied());
                let mut nodes = self.nodes.borrow_mut();
                nodes[id as usize].info = Some(NodeInfo {
                    role: fetched.role,
                    purpose: fetched.purpose,
                    value: fetched.value,
                    children,
                });
                nodes[id as usize].attributes = Some(fetched.attributes);
                nodes[id as usize].states = Some(fetched.states);
            }
            let siblings = Rc::new(descendants);
            let mut nodes = self.nodes.borrow_mut();
            for &child in siblings.iter() {
                nodes[child as usize].siblings = siblings.clone();
            }
        }
        self.nodes.borrow()[id as usize]
            .info
            .clone()
            .context("AT-SPI node was not fetched")
    }

    pub fn extent(&self, id: NodeId) -> Option<Rect> {
        let (x, y, w, h): (i32, i32, i32, i32) = self
            .proxy(id, "Component")
            .ok()?
            .call("GetExtents", &(CoordType::Window,))
            .ok()?;
        (w > 0 && h > 0).then_some(Rect {
            x: x.into(),
            y: y.into(),
            width: w.into(),
            height: h.into(),
        })
    }

    pub fn focused(&self, root: NodeId) -> Option<NodeId> {
        let mut pending = vec![(root, 0)];
        while let Some((id, depth)) = pending.pop() {
            if depth > 30 || self.check().is_err() {
                continue;
            }
            if self.states(id).is_ok_and(|s| s.contains(State::Focused)) {
                return Some(id);
            }
            let info = self.node(id);
            if !matches!(info.role, Role::Document | Role::Control | Role::Image) {
                pending.extend(info.children.iter().map(|&child| (child, depth + 1)));
            }
        }
        None
    }
}

impl PageSource for Source<'_> {
    fn node(&self, id: NodeId) -> NodeInfo {
        self.required(self.info(id))
    }

    fn details(&self, id: NodeId) -> Details {
        let attrs = self.required(self.attributes(id));
        Details {
            is_figure: attrs.get("tag").is_some_and(|s| s == "figure")
                || attrs
                    .get("xml-roles")
                    .is_some_and(|s| s.split_whitespace().any(|r| r == "figure")),
            classes: attrs
                .get("class")
                .map(|s| s.split_whitespace().map(str::to_owned).collect())
                .unwrap_or_default(),
        }
    }

    fn rendered(&self, _id: NodeId) -> Option<String> {
        // AT-SPI's container text substitutes U+FFFC for links; its leaf text keeps the actual words.
        None
    }

    fn column_headers(&self, id: NodeId) -> u32 {
        let result = (|| -> Result<u32> {
            let table = self.proxy(id, "Table")?;
            let count: i32 = table.get_property("NColumns")?;
            ensure!((0..=1024).contains(&count), "AT-SPI table is too wide");
            let mut headers = 0;
            for col in 0..count {
                let header: ObjectRefOwned = table.call("GetColumnHeader", &(col,))?;
                headers += u32::from(header.name().is_some());
            }
            Ok(headers)
        })();
        // An unknown table is data, rather than a layout table to read aloud.
        result.unwrap_or(1)
    }

    fn url(&self, id: NodeId) -> Option<String> {
        self.proxy(id, "Document")
            .ok()?
            .call("GetAttributeValue", &("DocURL",))
            .ok()
    }
}

pub struct Extents<'a, 'b> {
    pub source: &'a Source<'b>,
    pub blocks: &'a [berang_text::page::PageBlock],
    pub area: Option<NodeId>,
}

impl BlockExtents for Extents<'_, '_> {
    fn extent(&self, block: u32) -> Option<Rect> {
        let block = self.blocks.get(block as usize)?;
        let first = block.runs.first()?;
        let last = block.runs.last()?;
        if let Some(area) = self.area {
            let text = self.source.node(area).value?;
            let to_chars = |offset: u32| {
                let mut utf16 = 0;
                text.chars()
                    .take_while(|c| {
                        utf16 += c.len_utf16() as u32;
                        utf16 <= offset
                    })
                    .count() as i32
            };
            let from = to_chars(first.offset);
            let to = to_chars(last.offset + last.end - last.start);
            let (x, y, w, h): (i32, i32, i32, i32) = self
                .source
                .proxy(area, "Text")
                .ok()?
                .call("GetRangeExtents", &(from, to, CoordType::Window))
                .ok()?;
            return (w > 0 && h > 0).then_some(Rect {
                x: x.into(),
                y: y.into(),
                width: w.into(),
                height: h.into(),
            });
        }
        let a = self.source.extent(first.node)?;
        let b = self.source.extent(last.node)?;
        Some(Rect {
            x: a.x.min(b.x),
            y: a.y,
            width: a.width.max(b.width),
            height: (b.y + b.height - a.y).max(a.height),
        })
    }
}
