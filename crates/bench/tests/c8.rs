//! Statement C8 (M2-4, issue #16): the compactness of the corpus - a
//! constant number of forms reads a state space that grows
//! exponentially. The reference lane (M2-3) executes the property
//! today: the same seven philosophers forms and the same four window
//! forms read every size, while the cardinalities and the word counts
//! grow. The pool-side half of the statement (the O(1) + edge
//! sharing, the measured left-handed ratio) is committed red: the
//! workshop measures it (M2-14, issue #26).

mod common;

use common::all_rings;
use common::all_words;
use lisage_bench::forms;
use lisage_bench::philosophers;
use lisage_bench::window;

/// C8: the same seven forms read every size - the verdict of the
/// promise automaton and the well-typedness of the reference language
/// agree on every ring, for each size of the pinned range (the M2-3
/// cross-check, generalized from n = 4 to a property over the range).
#[test]
fn test_c8_the_seven_forms_read_every_size() {
    let automaton = forms::philosophers();
    for size in [3usize, 4, 5] {
        for ring in all_rings(size) {
            let word: Vec<usize> = ring.iter().map(|cell| *cell as usize).collect();
            assert_eq!(
                forms::verdict(&automaton, 0, &word) == forms::Verdict::Accept,
                philosophers::is_well_typed(&ring),
                "the seven forms and the reference language disagree at n = {size} on {ring:?}"
            );
        }
    }
}

/// C8: the same four forms read every window - the verdict of the
/// window automaton and membership in the reference language agree on
/// every word, for each window size of the pinned range.
#[test]
fn test_c8_the_four_forms_read_every_window() {
    let automaton = forms::window();
    for size in [2usize, 3, 4] {
        let language = window::language(size);
        for word in all_words(size, 3) {
            let cells: Vec<u64> = word.iter().map(|key| *key as u64).collect();
            assert_eq!(
                forms::verdict(&automaton, 0, &word) == forms::Verdict::Accept,
                language.contains(&cells),
                "the four forms and the reference language disagree at k = {size} on {word:?}"
            );
        }
    }
}

/// C8: the tension is the statement - the state spaces grow while the
/// form counts stay constant. The golden cardinalities multiply by
/// roughly 2.7 per philosopher (n = 3..8), the window words double per
/// base (k = 1..5), and the form counts stay seven (five classes plus
/// the two terminals) and four (two classes plus the two terminals)
/// on the same range.
#[test]
fn test_c8_spaces_grow_while_forms_stay_constant() {
    let mut previous = 0;
    for size in 3..=8u32 {
        let current = philosophers::fold_count(size);
        assert!(current > previous, "|R_{size}| must grow");
        previous = current;
    }
    for size in 1..=5usize {
        assert_eq!(
            window::language(size).len(),
            (1 << (size + 1)) - 1,
            "the window words must double per base, k = {size}"
        );
    }
    assert_eq!(distinct_classes(&forms::philosophers()), 5);
    assert_eq!(distinct_classes(&forms::window()), 2);
}

fn distinct_classes(automaton: &forms::Automaton) -> usize {
    let mut classes = forms::refine(automaton);
    classes.sort_unstable();
    classes.dedup();
    classes.len()
}

/// C8, red: the pool-side half - O(1) work for the core of N replicas
/// with invariant events, plus the boundary term, and the measured
/// left-handed ratio. The workshop kernel measures it (M2-14, issue
/// #26); the differential triptych arbitrates.
#[test]
#[ignore = "red (M2-4): the workshop measures the sharing with issue #26 (M2-14)"]
fn test_c8_sharing_is_constant_plus_edge() {
    panic!(
        "red (M2-4): measure the pool-side sharing against the workshop kernel of \
         issue #26 (M2-14): the core of N replicas with invariant events must cost O(1) \
         plus the boundary term, and the left-handed ratio must stay constant; \
         un-ignored today it fails, which is the committed red of the suite"
    );
}
