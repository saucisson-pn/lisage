//! Statement C4 (M2-4, issue #16; instantiated green at M2-10,
//! issue #22): the analytical profitability oracle predicts better
//! than the pinned heuristic threshold on the corpus. The corpus
//! profiles are pinned from the golden threads' own witnesses: the
//! philosophers' reachable space counted in O(n) by the pool at n = 5,
//! the sliding window whose pool stays four while the base traverses
//! the naturals, and the two counter cases (a dense one-shot scan
//! amortizes nothing; a small one-shot lookup never pays its
//! construction). The falsifier stays explicit: if the measured
//! harness (M2-15, issue #27) contradicts a pinned verdict, the
//! statement is falsified, never weakened. The v1 model is coarse and
//! pinned open; the differential measurement is the later instrument.

use lisage_plan::oracle::{DENSITY_SCALE, Profile, Verdict, profitable};

/// The corpus: the pinned profiles and their pinned verdicts, every
/// number a witness of the golden threads.
fn corpus() -> Vec<(&'static str, Profile, Verdict)> {
    vec![
        (
            "the philosophers at five: the fold is the jackpot",
            Profile {
                // The reachable space of the ring at n = 5, counted
                // by the pool in O(n) (the corpus figure).
                domain: 536_754_176,
                // One reachable state over the whole space: the ring
                // is sparse.
                density: 1,
                encoding_cost: 1_000,
                concrete_costs: vec![53_675_417_600],
                construction_cost: 600_000,
                downstream_queries: 100,
                downstream_value: 1_000_000,
            },
            Verdict::Represent {
                diagram: 536_754,
                alternative: 53_774_817_600,
            },
        ),
        (
            "the sliding window: the pool stays four",
            Profile {
                // The base traverses the naturals; the pool holds
                // the window and reuses it across the traversal.
                domain: 1_024,
                density: 500_000,
                encoding_cost: 10,
                concrete_costs: vec![1_024; 3],
                construction_cost: 40,
                downstream_queries: 64,
                downstream_value: 1_000,
            },
            Verdict::Represent {
                diagram: 5_120,
                alternative: 67_032,
            },
        ),
        (
            "the dense one-shot scan: nothing amortizes",
            Profile {
                // A one-shot scan of a dense bounded set: the
                // construction pays the sweep, no query amortizes it.
                domain: 65_536,
                density: 900_000,
                encoding_cost: 1,
                concrete_costs: vec![65_536],
                construction_cost: 65_536,
                downstream_queries: 0,
                downstream_value: 0,
            },
            Verdict::Concrete {
                diagram: 58_982,
                alternative: 0,
            },
        ),
        (
            "the small one-shot lookup: the construction never pays",
            Profile {
                // A one-shot lookup on a small domain: the concrete
                // chain costs less than any construction.
                domain: 16,
                density: 250_000,
                encoding_cost: 10,
                concrete_costs: vec![16],
                construction_cost: 160,
                downstream_queries: 0,
                downstream_value: 0,
            },
            Verdict::Concrete {
                diagram: 40,
                alternative: 0,
            },
        ),
    ]
}

/// The pinned heuristic threshold the oracle must beat: represent iff
/// the domain is large. It misclassifies exactly two corpus profiles.
const THRESHOLD: u64 = 4_096;

#[test]
fn test_c4_oracle_beats_the_threshold() {
    assert_eq!(
        DENSITY_SCALE, 1_000_000,
        "the density reads in parts per million"
    );
    let mut oracle_hits = 0;
    let mut heuristic_hits = 0;
    let mut misclassified: Vec<&str> = Vec::new();
    for (name, profile, pinned) in corpus() {
        let verdict = profitable(&profile);
        assert_eq!(verdict, pinned, "the oracle classifies {name}");
        assert_eq!(
            verdict.represents(),
            pinned.represents(),
            "the verdict accessor reads {name}"
        );
        oracle_hits += 1;
        let heuristic = profile.domain > THRESHOLD;
        if heuristic == pinned.represents() {
            heuristic_hits += 1;
        } else {
            misclassified.push(name);
        }
    }
    assert_eq!(oracle_hits, 4, "the oracle classifies the whole corpus");
    assert_eq!(
        heuristic_hits, 2,
        "the threshold classifies half the corpus"
    );
    assert_eq!(
        misclassified.len(),
        2,
        "the threshold is wrong twice, no more"
    );
    assert!(
        misclassified.iter().any(|name| name.contains("window")),
        "the window is misclassified: its pool stays four"
    );
    assert!(
        misclassified.iter().any(|name| name.contains("dense")),
        "the dense scan is misclassified: nothing amortizes"
    );
}
