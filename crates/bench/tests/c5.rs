//! Statement C5 (M2-4, issue #16): the two-plane pool - main and
//! shadow planes, attribute co-location, the locality of the shared
//! storage. The two-plane pool lands at M2-11 (issue #23); the
//! property is committed red and turns green with it.

/// C5, red: the planes stay local - attribute co-location keeps the
/// live set inside the declared locality budget on the corpus, and
/// the compaction preserves the handles. The two-plane pool lands at
/// M2-11 (issue #23).
#[test]
#[ignore = "red (M2-4): the two-plane pool lands with issue #23 (M2-11)"]
fn test_c5_colocation_keeps_the_planes_local() {
    panic!(
        "red (M2-4): instantiate this property against the two-plane pool of issue \
         #23 (M2-11): attribute co-location must keep the corpus live set inside the \
         declared locality budget; un-ignored today it fails, which is the committed \
         red of the suite"
    );
}
