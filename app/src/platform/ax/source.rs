//! A window's accessibility tree as the page reader's [`PageSource`]. Mirrors `AXSource.swift`.
//!
//! The tree is read as the reader asks for it. An element has one name, so the focused element is its node in the
//! tree, however it was reached.

use std::cell::RefCell;
use std::collections::HashMap;

use berang_text::page::{Details, NodeId, NodeInfo, PageSource};
use berang_voice::audio::Gate;

use super::roles;

/// What one request for an element's role, subrole, value, and children returns. A value that is not text is none.
pub struct Attributes<E> {
    pub role: Option<String>,
    pub subrole: Option<String>,
    pub value: Option<String>,
    pub children: Vec<E>,
}

/// What marks a group as a figure or as something a page leaves out of print.
#[derive(Default)]
pub struct Description {
    pub role_description: String,
    pub classes: Vec<String>,
}

/// An element of an application's accessibility tree.
pub trait Element: Clone {
    fn attributes(&self) -> Attributes<Self>;
    fn description(&self) -> Description;
    /// The text a browser renders for the element, read through WebKit's or Chromium's text markers.
    fn rendered(&self) -> Option<String>;
    fn column_headers(&self) -> u32;
    fn url(&self) -> Option<String>;
    /// Elements that are the same on screen have the same hash and are `same`.
    fn hash_code(&self) -> u64;
    fn same(&self, other: &Self) -> bool;
}

struct State<E> {
    elements: Vec<E>,
    nodes: HashMap<NodeId, NodeInfo>,
    named: HashMap<u64, Vec<NodeId>>,
}

enum FigureNames {
    #[cfg(test)]
    Fixed(Vec<String>),
    Lazy(fn() -> &'static [String]),
}

impl FigureNames {
    fn as_slice(&self) -> &[String] {
        match self {
            #[cfg(test)]
            Self::Fixed(names) => names,
            Self::Lazy(load) => load(),
        }
    }
}

pub struct Source<E> {
    state: RefCell<State<E>>,
    /// What browsers call a figure. The word is localized, so the caller lists it.
    figure_names: FigureNames,
    gate: Gate,
}

impl<E: Element> Source<E> {
    #[cfg(test)]
    pub fn new(figure_names: Vec<String>, gate: Gate) -> Self {
        Self::with_figure_names(FigureNames::Fixed(figure_names), gate)
    }

    pub fn new_lazy(figure_names: fn() -> &'static [String], gate: Gate) -> Self {
        Self::with_figure_names(FigureNames::Lazy(figure_names), gate)
    }

    fn with_figure_names(figure_names: FigureNames, gate: Gate) -> Self {
        Self {
            state: RefCell::new(State {
                elements: Vec::new(),
                nodes: HashMap::new(),
                named: HashMap::new(),
            }),
            figure_names,
            gate,
        }
    }

    /// Names `element` for the reader. The first element named is the root.
    pub fn id_of(&self, element: &E) -> NodeId {
        let hash = element.hash_code();
        let mut state = self.state.borrow_mut();
        if let Some(&known) = state.named.get(&hash).and_then(|ids| {
            ids.iter()
                .find(|&&id| state.elements[id as usize].same(element))
        }) {
            return known;
        }
        let id = state.elements.len() as NodeId;
        state.elements.push(element.clone());
        state.named.entry(hash).or_default().push(id);
        id
    }

    /// The node of `element` if the reader met it, without naming it otherwise.
    pub fn find(&self, element: &E) -> Option<NodeId> {
        let state = self.state.borrow();
        state
            .named
            .get(&element.hash_code())?
            .iter()
            .copied()
            .find(|&id| state.elements[id as usize].same(element))
    }

    pub fn element(&self, id: NodeId) -> E {
        self.state.borrow().elements[id as usize].clone()
    }

    pub fn cancelled(&self) -> bool {
        self.gate.stopped()
    }
}

impl<E: Element> PageSource for Source<E> {
    fn node(&self, id: NodeId) -> NodeInfo {
        if let Some(info) = self.state.borrow().nodes.get(&id) {
            return info.clone();
        }
        // A cancelled read sees an empty tree, so it ends at once. The caller checks `cancelled`.
        if self.gate.stopped() {
            return NodeInfo::default();
        }
        let attributes = self.element(id).attributes();
        let info = NodeInfo {
            role: roles::role(attributes.role.as_deref()),
            purpose: roles::purpose(attributes.subrole.as_deref()),
            value: attributes.value,
            children: attributes
                .children
                .iter()
                .map(|child| self.id_of(child))
                .collect(),
        };
        self.state.borrow_mut().nodes.insert(id, info.clone());
        info
    }

    fn details(&self, id: NodeId) -> Details {
        let description = self.element(id).description();
        Details {
            is_figure: self
                .figure_names
                .as_slice()
                .contains(&description.role_description),
            classes: description.classes,
        }
    }

    fn rendered(&self, id: NodeId) -> Option<String> {
        self.element(id).rendered()
    }

    fn column_headers(&self, id: NodeId) -> u32 {
        self.element(id).column_headers()
    }

    fn url(&self, id: NodeId) -> Option<String> {
        self.element(id).url()
    }
}
