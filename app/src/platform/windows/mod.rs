pub mod capture;
#[cfg(target_os = "windows")]
pub mod geometry;
#[cfg(target_os = "windows")]
pub mod grab;
pub mod ocr;
#[cfg(target_os = "windows")]
pub mod overlay;
mod pixels;
mod roles;
mod source;
#[cfg(test)]
mod tests;
#[cfg(target_os = "windows")]
mod uia;
pub mod updater;
