//! Statement A8 (M2-4, issue #16): one designation of the default,
//! D_delta = D_def - R-default is the value-side encoding of
//! R-absorb, restoration by value and restoration by target read the
//! same absorbed object. The value side is executable today, on the
//! key algebra of the M2-2 contract: the designated default is a
//! canonical key of the swept universe, and the normal form is
//! idempotent (the canonical section is confluent, specification
//! 2.4.5 clause iii - no hash-consing without it). The restoration
//! property itself is committed red: the absorption lands with the
//! chain (M2-5, issue #17), the ZDD instance that exercises the
//! generalized form with the installations (M2-16, issue #28).

mod common;

use common::LEVELS;
use common::ModuloKeys;
use common::SPELLINGS;
use lisage_core::interface::KeyAlgebra;

/// A8, value side: the designated default is in normal form - the
/// restoration by value reads a canonical key (a default outside the
/// normal form would spell two writings of one absorbed object).
#[test]
fn test_a8_default_is_canonical() {
    let keys = ModuloKeys;
    for level in LEVELS {
        let designated = keys.default(level);
        assert_eq!(
            keys.normal_form(&designated),
            designated,
            "the designated default must be its own normal form"
        );
    }
}

/// A8, value side: the designated default is a key of the swept
/// universe - the restoration by value points inside the universe it
/// defaults.
#[test]
fn test_a8_default_designates_a_key_of_the_universe() {
    let keys = ModuloKeys;
    for level in LEVELS {
        assert!(
            u64::from(keys.default(level)) < keys.cardinality(level),
            "the designated default must be a key of the universe"
        );
    }
}

/// A8, canonical section: the normal form is idempotent - two passes
/// agree with one, so two spellings of a key share one canonical
/// writing and the hash-consing of the chain stays sound
/// (specification 2.4.5 clause iii).
#[test]
fn test_a8_normal_form_is_idempotent() {
    let keys = ModuloKeys;
    for spelling in SPELLINGS {
        let canonical = keys.normal_form(&spelling);
        assert_eq!(
            keys.normal_form(&canonical),
            canonical,
            "the spellings {spelling} and {canonical} must share one canonical writing"
        );
    }
}

/// A8, red: restoration by value and restoration by target read the
/// same absorbed object (R-default is the value-side encoding of
/// R-absorb). The absorption lands with the chain (M2-5, issue #17).
#[test]
#[ignore = "red (M2-4): the absorption lands with issue #17 (M2-5)"]
fn test_a8_restorations_agree() {
    panic!(
        "red (M2-4): instantiate this property against the chain of issue #17 \
         (M2-5): absorbing a sub-domain by value (R-default) and by target (R-absorb) \
         must read the same object under the one designation D_delta = D_def; \
         un-ignored today it fails, which is the committed red of the suite"
    );
}
