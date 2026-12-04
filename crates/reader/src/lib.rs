//! lisage-reader: trace replay kernel and deterministic SVG rendering.

/// The crate name, pinned so the skeleton test asserts crate behavior.
pub fn crate_name() -> &'static str {
    "lisage-reader"
}

#[cfg(test)]
mod tests {
    use super::crate_name;

    #[test]
    fn pins_crate_name() {
        assert_eq!(crate_name(), "lisage-reader");
    }
}
