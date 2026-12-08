#[cfg(any(target_os = "macos", target_os = "windows", test))]
pub mod ax;

#[cfg(any(target_os = "macos", test))]
pub mod guide;

#[cfg(any(target_os = "macos", test))]
pub mod update;

#[cfg(target_os = "linux")]
pub mod linux;

#[cfg(any(target_os = "windows", test))]
pub mod windows;

#[cfg(target_os = "macos")]
pub mod macos;

#[cfg(target_os = "macos")]
pub use macos::updater;
#[cfg(target_os = "windows")]
pub use windows::updater;
