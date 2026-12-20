//! lisage-algebra: level 2 - extended controller, transductions,
//! reductions.
//!
//! This crate carries the core contract ([`interface`]), the SOCLE
//! reduction chain ([`reduction`]) and the attributed transductions
//! ([`transduction`], M2-7, issue #19): the low-level pool
//! (implemented by `lisage-core` at M2-5) only stores forms, keyed by
//! handles; it implements that contract and nothing else
//! (ADR-0103, draft).
//!
//! The class and tag bits of the `NodeId` budget arrive at M2-11
//! (issue #23, [`class_bits`]): the tripartite identifier arbitrated
//! by the storage port (ADR-0105, proposed).
//!
//! The relative forms arrive at M2-12 (issue #24, [`relative`]): the
//! composite anchors, the relative encoding and the canonical
//! section of the sequence numbers - algebra side only, the pool
//! stays blind.
//!
//! The continuous delta arrived at M2-13 (issue #25, [`region`] and
//! [`dbm`]): the region axes of the key contract - coverage,
//! measure, intersection - and its two key algebras, the inclusive
//! integer segments and the difference bound matrices with canonical
//! closure. The keys read regions, the pool stays blind, the fold
//! becomes an integral.
//!
//! The structured orders arrive at M2-16 (issue #28, [`vtree`]):
//! the vtree of the sentential installations, the variables bare
//! ordinals - the order is a framework parameter, the pool stays
//! blind.

pub mod class_bits;
pub mod dbm;
pub mod domain;
pub mod interface;
pub mod lowering;
pub mod reduction;
pub mod region;
pub mod relative;
pub mod transduction;
pub mod vtree;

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
