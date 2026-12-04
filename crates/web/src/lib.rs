//! lisage-web: the axum server crate and the public HTTP surface. Skeleton: depends on lisage-core and lisage-reader, never on lisage-backend (see tests/boundary.rs).

/// The crate name, pinned so the skeleton test asserts crate behavior.
pub fn crate_name() -> &'static str {
    "lisage-web"
}

#[cfg(test)]
mod tests {
    use super::crate_name;

    #[test]
    fn pins_crate_name() {
        assert_eq!(crate_name(), "lisage-web");
    }
}
