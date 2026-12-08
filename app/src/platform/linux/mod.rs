pub(crate) mod capture;
pub mod fallback;
mod fetch;
pub mod geometry;
pub mod grab;
mod hyprland;
pub mod instance;
pub mod layer;
pub mod notice;
pub(crate) mod ocr;
mod roles;
mod selection;
pub mod shortcut;
mod source;

/// Present while the GlobalShortcuts session from PR #125 has registered Read.
/// The registration owner sets it on success and removes it when that session ends.
pub(crate) struct RegisteredReadShortcut;

impl gpui::Global for RegisteredReadShortcut {}
