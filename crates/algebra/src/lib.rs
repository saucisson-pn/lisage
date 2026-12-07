//! lisage-algebra: level 2 - extended controller, transductions,
//! reductions.
//!
//! This crate carries the core contract ([`interface`]), the SOCLE
//! reduction chain ([`reduction`]) and the attributed transductions
//! ([`transduction`], M2-7, issue #19): the low-level pool
//! (implemented by `lisage-core` at M2-5) only stores forms, keyed by
//! handles; it implements that contract and nothing else
//! (ADR-0103, draft).

pub mod interface;
pub mod reduction;
pub mod transduction;

/// The crate name, pinned so the skeleton test asserts crate behavior.
pub fn crate_name() -> &'static str {
    "lisage-algebra"
}

#[cfg(test)]
mod tests {
    use super::crate_name;

    #[test]
    fn pins_crate_name() {
        assert_eq!(crate_name(), "lisage-algebra");
    }
}
