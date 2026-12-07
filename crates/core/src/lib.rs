//! lisage-core: level 1 - canonical storage (the pool port; arena at
//! M2-5). This crate implements the core contract carried by
//! `lisage-algebra` (re-exported as [`interface`]), narrates through
//! [`observer::Observer`], and crosses its errors typed through
//! [`error::CoreError`] (ADR-0103, draft).

pub mod error;
pub mod observer;

pub use lisage_algebra::interface;
pub use lisage_algebra::reduction;

/// The crate name, pinned so the skeleton test asserts crate behavior.
pub fn crate_name() -> &'static str {
    "lisage-core"
}

#[cfg(test)]
mod tests {
    use super::crate_name;

    #[test]
    fn pins_crate_name() {
        assert_eq!(crate_name(), "lisage-core");
    }
}
