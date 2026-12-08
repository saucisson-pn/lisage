//! Statement C2 (M2-4, issue #16): the typed union - `Tag`, one level
//! per useful edge, the discriminant carried by the level. The
//! schemas that define the union land at M2-6 (issue #18); the
//! property is committed red and turns green with them.

/// C2, red: a value of a union type reads through exactly the useful
/// edges of its discriminant - one level per useful edge, never one
/// per case of the union, and the discriminant is the level's reading.
/// The schemas land at M2-6 (issue #18).
#[test]
#[ignore = "red (M2-4): the schemas land with issue #18 (M2-6)"]
fn test_c2_one_level_per_useful_edge() {
    panic!(
        "red (M2-4): instantiate this property against the schemas of issue #18 \
         (M2-6): a Tag value must place one level per useful edge and read through \
         its discriminant; un-ignored today it fails, which is the committed red of \
         the suite"
    );
}
