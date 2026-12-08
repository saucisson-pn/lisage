//! Statement C3 (M2-4, issue #16): the typed order - alignment is
//! typing (two operands compose only under a common order), and
//! converting reorders without changing the semantics. The orders
//! land with the planner (M2-10, issue #22); the property is
//! committed red and turns green with them.

/// C3, red: converting preserves the semantics - folding a diagram
//! through any conversion of the same controller reads the same
/// value, and two operands without a common order must not compose.
/// The orders land at M2-10 (issue #22).
#[test]
#[ignore = "red (M2-4): the orders land with issue #22 (M2-10)"]
fn test_c3_conversions_preserve_semantics() {
    panic!(
        "red (M2-4): instantiate this property against the orders of issue #22 \
         (M2-10): a conversion must preserve the reading of the folded diagram, and \
         composition must require a common order; un-ignored today it fails, which is \
         the committed red of the suite"
    );
}
