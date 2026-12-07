//! lisage-lang: reference schemas and the DD-free reference interpreter.
//!
//! The reference interpreter ([`interpreter`]) is the semantic truth,
//! explicit and without any decision diagram: path A of the
//! differential triptych (M2-3, issue #15). Reference schemas arrive
//! at M2-6 (issue #18).

pub mod interpreter;
pub mod value;

pub use value::{Atom, Value};

/// The crate name, pinned so the skeleton test asserts crate behavior.
pub fn crate_name() -> &'static str {
    "lisage-lang"
}

#[cfg(test)]
mod tests {
    use super::crate_name;

    #[test]
    fn pins_crate_name() {
        assert_eq!(crate_name(), "lisage-lang");
    }
}
