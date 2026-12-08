//! The macOS Accessibility API's tree, as the page reader reads it. The reader's words for roles are in
//! `berang_text::page`; this module maps AX's to them. The FFI that fetches the elements is `platform::macos`, so
//! these rules run in tests on every system.

#![cfg_attr(
    not(target_os = "macos"),
    allow(
        dead_code,
        reason = "only the Mac app reads through AX; Windows lays out its pages with `layout`, and other systems run the tests"
    )
)]

pub mod address;
pub mod layout;
pub mod pdf;
pub mod roles;
pub mod source;
#[cfg(test)]
mod tests;
