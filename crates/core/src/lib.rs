//! lisage-core: level 1 - canonical storage: the pool port and its
//! arena (M2-5, issue #17). This crate implements the core contract
//! carried by `lisage-algebra` (re-exported as [`interface`]), the
//! SOCLE reduction chain its arena dispatches at every handle
//! creation (re-exported as [`reduction`], ADR-0102, draft), and the
//! attributed transductions that read and write through that port
//! (re-exported as [`transduction`], M2-7, issue #19), narrates
//! through [`observer::Observer`], and crosses its errors typed
//! through [`error::CoreError`] (ADR-0103, draft).

pub mod arena;
pub mod error;
pub mod observer;

pub use lisage_algebra::interface;
pub use lisage_algebra::reduction;
pub use lisage_algebra::transduction;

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
