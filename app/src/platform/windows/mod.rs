pub mod capture;
#[cfg(target_os = "windows")]
pub mod geometry;
#[cfg(target_os = "windows")]
pub mod grab;
#[cfg(target_os = "windows")]
pub mod overlay;
mod pixels;
pub mod ocr;
mod roles;
mod source;
#[cfg(test)]
mod tests;
#[cfg(target_os = "windows")]
mod uia;
