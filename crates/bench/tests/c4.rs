//! Statement C4 (M2-4, issue #16): the analytical profitability oracle
//! - the first predictive model (domain size, expected density,
//! encoding cost, downstream queries) must beat the pinned heuristic
//! threshold, and the differential is the falsification instrument.
//! The planner lands at M2-10 (issue #22); the property is committed
//! red and turns green with it.

/// C4, red: the oracle predicts - on the corpus of the two golden
/// threads, the analytical model must beat the pinned threshold
/// (falsified explicitly if the measurement says otherwise, never
//! weakened). The planner lands at M2-10 (issue #22).
#[test]
#[ignore = "red (M2-4): the planner lands with issue #22 (M2-10)"]
fn test_c4_oracle_beats_the_threshold() {
    panic!(
        "red (M2-4): instantiate this property against the planner of issue #22 \
         (M2-10): the analytical profitability oracle must predict better than the \
         pinned heuristic threshold on the corpus; un-ignored today it fails, which \
         is the committed red of the suite"
    );
}
