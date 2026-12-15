//! lisage-bench: differential harness, PBT, corpus benches, BDD witnesses.

//!
//! The corpus charges ([`philosophers`], [`window`]) and the form
//! automata ([`forms`]) feed the differential triptych ([`triptych`]):
//! path A is the DD-free reference interpreter of lisage-lang; paths
//! B and C land with the kernel chain (M2-4, issue #17) and the
//! planner (M2-6, issue #22).

pub mod forms;
pub mod philosophers;
pub mod pnml;
pub mod triptych;
pub mod window;
pub mod witness_bdd;
pub mod xml;

/// The crate name, pinned so the skeleton test asserts crate behavior.
pub fn crate_name() -> &'static str {
    "lisage-bench"
}

#[cfg(test)]
mod tests {
    use super::crate_name;

    #[test]
    fn pins_crate_name() {
        assert_eq!(crate_name(), "lisage-bench");
    }
}
