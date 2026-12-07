//! Statement C2 (M2-4, issue #16): the typed union - `Tag`, one level
//! per useful edge, the discriminant carried by the level. The
//! schemas landed at M2-6 (issue #18); the property is instantiated
//! against them over the pinned sweep: a Tag value reads through
//! exactly the useful edges of its discriminant, and the union never
//! pads the path.

mod common;

use common::tagged_schema;
use lisage_lang::schema::{Edge, Schema};
use lisage_lang::value::{Label, Value};

/// C2: over the sweep of the pinned tag schema, every value reads its
/// discriminant first (the level's reading), then exactly the
/// payload's path under the selected variant - one level per useful
/// edge, never one per case of the union.
#[test]
fn test_c2_one_level_per_useful_edge() {
    let schema = tagged_schema();
    for value in schema.universe() {
        let Value::Tag(label, payload) = &value else {
            unreachable!("the tag universe holds tagged values");
        };
        let variant = schema.variant(label).expect("the label is declared");
        let path = schema.path(&value).expect("the value is typed");
        assert_eq!(
            path.first(),
            Some(&Edge::Discriminant(*label)),
            "the discriminant is the level's reading"
        );
        let expected = variant.path(payload).expect("the payload is typed");
        assert_eq!(
            &path[1..],
            expected.as_slice(),
            "the union reads through the selected variant, nothing else"
        );
        assert_eq!(
            path.len(),
            1 + expected.len(),
            "one level per useful edge, never one per case of the union"
        );
    }
    // The same values under a grown union (variants prepended and
    // appended) read the same paths: the added cases contribute no
    // level to another variant's values.
    let grown = Schema::tag(vec![
        (Label("padded-before"), Schema::atom("padding", 2)),
        (Label("idle"), Schema::atom("phase", 3)),
        (
            Label("pair"),
            Schema::map(Schema::atom("left", 2), Schema::atom("right", 2)),
        ),
        (Label("watched"), Schema::set(Schema::atom("forks", 2))),
        (
            Label("padded-after"),
            Schema::set(Schema::atom("padding", 3)),
        ),
    ]);
    assert!(grown.well_declared());
    for value in schema.universe() {
        assert_eq!(
            schema.path(&value).expect("the reference value is typed"),
            grown.path(&value).expect("the value is typed"),
            "a grown union never pads the path of another variant"
        );
    }
}
