//! Statement C8 (M2-4, issue #16): the compactness of the corpus - a
//! constant number of forms reads a state space that grows
//! exponentially. The reference lane (M2-3) executes the property
//! today: the same seven philosophers forms and the same four window
//! forms read every size, while the cardinalities and the word counts
//! grow. The M2-12 instantiation (issue #24) adds the structural
//! pool-side evidence: the flat window diagram grows 2k under the
//! real D-abs and D-trans while the same four relative forms read
//! every (window, base). The measured half of the statement (the
//! O(1) + edge sharing, the measured left-handed ratio) stays
//! committed red: the workshop measures it (M2-14, issue #26).

mod common;

use common::RelativeWindow;
use common::all_rings;
use common::all_words;
use common::pool_verdict;
use common::window_arena;
use common::window_diagram;
use lisage_bench::forms;
use lisage_bench::philosophers;
use lisage_bench::window;
use lisage_core::interface::Pool;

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

/// C8, the structural pool-side half instantiated (M2-12, issue
/// #24): the flat window diagram over the real pool reads every word
/// of the language through real D-abs and D-trans while the four
/// relative forms read every (window, base) without growing - the
/// forms stay four, the pool grows 2k, the words double per base.
/// The measured sharing half stays red (M2-14, issue #26).
#[test]
fn test_c8_the_flat_window_lane_grows_while_the_forms_stay_four() {
    let pins = [2usize, 4, 6, 8, 10];
    for (index, size) in (1..=5usize).enumerate() {
        let mut pool = window_arena();
        let root = window_diagram(&mut pool, size);
        assert_eq!(
            pool.node_count(),
            pins[index],
            "the pool grows 2k, k = {size}"
        );
        let language = window::language(size);
        assert_eq!(
            language.len(),
            (1 << (size + 1)) - 1,
            "the words double per base, k = {size}"
        );
        // The four relative forms read the same window at every base.
        for base in [0i64, 3, 7] {
            let reading = RelativeWindow::new(base, size as i64);
            for cells in &language {
                assert!(
                    reading.verdict(cells),
                    "k = {size}, base = {base}, cells = {cells:?}"
                );
            }
        }
        // The flat pool agrees with the language on every word.
        for word in all_words(size, 3) {
            let cells: Vec<u64> = word.iter().map(|key| *key as u64).collect();
            assert_eq!(
                pool_verdict(&pool, root, &cells),
                language.contains(&cells),
                "k = {size}, cells = {cells:?}"
            );
        }
    }
}
