//! lisage-lang: reference schemas and the DD-free reference interpreter.
//!
//! The reference values ([`value`]) are the bounded instance of the
//! type algebra of the specification; reference schemas arrive at M2-6
//! (issue #18).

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
