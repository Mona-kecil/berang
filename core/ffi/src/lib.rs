//! The Swift app's way into the Rust core. UniFFI turns what this crate exports into Swift.

uniffi::setup_scaffolding!();

/// The core's version, such as "0.1.0".
#[uniffi::export]
pub fn core_version() -> String {
    env!("CARGO_PKG_VERSION").to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn version_is_three_numbers() {
        let parts: Vec<_> = core_version().split('.').map(str::parse::<u32>).collect();
        assert_eq!(parts.len(), 3);
        assert!(parts.iter().all(Result::is_ok));
    }
}
