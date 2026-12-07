//! Statement C6 (M2-4, issue #16): identical reproduction - the pool
//! reproduces the witness libraries node for node on the classic BDD
//! instance (CUDD, Sylvan), and the sentential instance installs
//! without ad hoc extension. The witness harness landed at M2-15
//! (issue #27: containerized witnesses, charges, pinned constants
//! through the internal mini-BDD witness); the pool's classic BDD
//! instance lands with M2-16 (issue #28), and the property turns
//! green with it.

/// C6, red: identical reproduction - on the classic BDD instance, the
/// pool's node count matches the witness library's, and the
/// sentential instance installs through the controller tower without
/// any ad hoc extension. The containerized witnesses are in place
/// since M2-15 (issue #27); the pool's classic BDD instance is the
/// missing half.
#[test]
#[ignore = "red (M2-4): the pool's classic BDD instance lands with issue #28 (M2-16)"]
fn test_c6_reproduces_the_witness_libraries() {
    panic!(
        "red (M2-4): the witness harness of issue #27 (M2-15) has landed - containerized \
         witnesses, charges, pinned constants through the internal mini-BDD witness; the \
         missing half is the pool's classic BDD instance (issue #28, M2-16): un-ignored today \
         it fails, which is the committed red of the suite"
    );
}
