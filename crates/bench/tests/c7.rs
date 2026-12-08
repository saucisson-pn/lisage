//! Statement C7 (M2-4, issue #16): the semirings - the construction
//! merge (hash-consing is the Bool choice) and the query semiring are
//! two declarations, and the fold is exact exactly when its reading
//! factors through what the construction preserved (A5's condition).
//! The transductions and the fold land at M2-7 (issue #19); the
//! property is committed red and turns green with them.

/// C7, red: the fold is exact through the query semiring - the exact
//! reading factors through the construction merge (the counting fold
//! on the corpus), and the non-idempotent merge of the weighted
//! instance stays sound. The transductions land at M2-7 (issue #19).
#[test]
#[ignore = "red (M2-4): the transductions land with issue #19 (M2-7)"]
fn test_c7_fold_is_exact_through_the_semiring() {
    panic!(
        "red (M2-4): instantiate this property against the transductions of issue \
         #19 (M2-7): the fold over the query semiring must be exact exactly when its \
         reading factors through what the construction merge preserved; un-ignored \
         today it fails, which is the committed red of the suite"
    );
}
