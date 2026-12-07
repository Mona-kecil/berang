#[cfg(target_os = "linux")]
pub mod linux;

#[cfg(any(target_os = "windows", test))]
pub mod windows;
