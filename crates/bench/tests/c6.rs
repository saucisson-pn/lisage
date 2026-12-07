//! Statement C6 (M2-4, issue #16): identical reproduction - the pool
//! reproduces the witness libraries node for node on the classic BDD
//! instance (CUDD, Sylvan), and the sentential instance installs
//! without ad hoc extension. The witness harness lands at M2-15
//! (issue #27), the installations at M2-16 (issue #28); the property
//! is committed red and turns green with them.

/// C6, red: identical reproduction - on the classic BDD instance, the
/// pool's node count matches the witness library's, and the sentential
/// instance installs through the controller tower without any ad hoc
/// extension. The witnesses land at M2-15 (issue #27).
#[test]
#[ignore = "red (M2-4): the witness harness lands with issue #27 (M2-15)"]
fn test_c6_reproduces_the_witness_libraries() {
    panic!(
        "red (M2-4): instantiate this property against the witness harness of \
         issue #27 (M2-15): the pool must reproduce CUDD and Sylvan node for node on \
         the classic BDD instance; un-ignored today it fails, which is the committed \
         red of the suite"
    );
}
