//! lisage-lang: reference schemas and the DD-free reference interpreter.
//!
//! The reference interpreter ([`interpreter`]) is the semantic truth,
//! explicit and without any decision diagram: path A of the
//! differential triptych (M2-3, issue #15). The reference schemas
//! ([`schema`]) landed at M2-6 (issue #18): the bounded type algebra
//! (`Atom(D)`, `Set(T)`, `Map(K, V)`, `Seq(T)` under its two
//! compilations, `Tag(l -> T)`), read against the values
//! ([`value`]). The lang boundary fails typed ([`LangError`]).

pub mod error;
pub mod interpreter;
pub mod schema;
pub mod value;

pub use error::LangError;
pub use value::{Atom, Label, Value};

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
