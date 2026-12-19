//! lisage-bench: differential harness, PBT, corpus benches, BDD witnesses.

//!
//! The corpus charges ([`philosophers`], [`window`]) and the form
//! automata ([`forms`]) feed the differential triptych ([`triptych`]):
//! path A is the DD-free reference interpreter of lisage-lang; paths
//! B and C land with the kernel chain (M2-4, issue #17) and the
//! planner (M2-6, issue #22). The confrontation charges
//! ([`confrontation`]) carry the witness harness of M2-15 (issue
//! #27): the truth tables of the LCG, CNF and PNML charges, their
//! standard stdin serialization for the containerized witnesses
//! (ADR-0107), and the independent mini-BDD witness
//! ([`witness_bdd`]) that pins the cross-check constants in CI. The
//! instance installations of M2-16 (issue #28) sit over the pool: the
//! sentential installation through the vtree ([`sdd`]) is the C6
//! completeness test - no ad hoc extension of the kernel; the ZDD
//! instance ([`zdd`]) pins the presence triples of the instance
//! table and the A8 restorations; the HSDD tower ([`hsdd`]) benches
//! the storage and fold core of the hierarchical spike.

pub mod charges;
pub mod confrontation;
pub mod cycle;
pub mod forms;
pub mod hsdd;
pub mod hsdd_lane;
pub mod hsdd_lowering;
pub mod hsdd_vtree;
pub mod interleaved_lane;
pub mod philosophers;
pub mod pnml;
pub mod reach_symbolic;
pub mod saturation;
pub mod sdd;
pub mod tower_reach;
pub mod triptych;
pub mod window;
pub mod witness_bdd;
pub mod xml;
pub mod zdd;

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
