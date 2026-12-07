//! The minimal forms of the two corpus diagrams (M2-3, issue #15):
//! the naive, DD-free verification that the philosophers language has
//! exactly seven forms - five states of the promise automaton plus
//! the two terminals (golden thread sections 0 and 4) - and the
//! window language exactly four (second golden thread section 4).

use std::collections::BTreeMap;

/// An explicit corpus automaton: one row of transitions per state,
/// one column per key; a `None` transition reads the reject terminal
/// (the key is not placed at this state).
pub struct Automaton {
    /// Transitions by state and key.
    pub table: Vec<Vec<Option<usize>>>,
    /// Anchor verdict per state: `Some(true)` halts at the accept
    /// terminal, `Some(false)` at the reject terminal, `None` marks a
    /// state where the anchor is never reached (the start, n >= 3).
    pub verdicts: Vec<Option<bool>>,
}

/// The verdict of reading a word, then halting at the anchor.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Verdict {
    /// The anchor accepts (the accept terminal).
    Accept,
    /// The anchor rejects (the reject terminal).
    Reject,
    /// The halt happens at a state without a verdict.
    Undefined,
}

/// Reads `word` from `state`, then halts at the anchor.
pub fn verdict(automaton: &Automaton, state: usize, word: &[usize]) -> Verdict {
    let mut current = state;
    for key in word {
        match automaton.table[current][*key] {
            Some(next) => current = next,
            None => return Verdict::Reject,
        }
    }
    match automaton.verdicts[current] {
        Some(true) => Verdict::Accept,
        Some(false) => Verdict::Reject,
        None => Verdict::Undefined,
    }
}

/// Refines `automaton` to its minimal classes: the classical iterative
/// partition, naive like the rest of the oracle - the anchor verdict
/// starts the split, the transitions carry it, an unplaced key is its
/// own reject signature. Returns one class identifier per state; two
/// states are equivalent exactly when their identifiers are equal.
pub fn refine(automaton: &Automaton) -> Vec<usize> {
    let mut classes: Vec<usize> = automaton
        .verdicts
        .iter()
        .map(|verdict| match verdict {
            None => 0,
            Some(false) => 1,
            Some(true) => 2,
        })
        .collect();
    loop {
        let mut signatures = BTreeMap::new();
        let mut next = Vec::with_capacity(classes.len());
        for state in 0..classes.len() {
            let mut signature = vec![classes[state]];
            for key in 0..automaton.table[state].len() {
                signature.push(match automaton.table[state][key] {
                    Some(target) => classes[target] + 1,
                    None => 0,
                });
            }
            let identifier = match signatures.get(&signature) {
                Some(identifier) => *identifier,
                None => {
                    let identifier = signatures.len();
                    signatures.insert(signature, identifier);
                    identifier
                }
            };
            next.push(identifier);
        }
        if next == classes {
            return classes;
        }
        classes = next;
    }
}

/// The philosophers promise automaton: the transition table of golden
/// thread section 4 (the ASCII source of truth). States in order:
/// S, A0, A1, B0, B1; keys in order: (think, free), (hungry, free),
/// (eat, me), (think, prev), (hungry, prev) - the order of
/// [`crate::philosophers::LEGAL_CELLS`]; the anchor verdicts check
/// the promise read by the root.
pub fn philosophers() -> Automaton {
    Automaton {
        table: vec![
            vec![Some(1), Some(1), Some(2), Some(3), Some(3)],
            vec![Some(1), Some(1), Some(2), None, None],
            vec![None, None, None, Some(1), Some(1)],
            vec![Some(3), Some(3), Some(4), None, None],
            vec![None, None, None, Some(3), Some(3)],
        ],
        verdicts: vec![None, Some(true), Some(false), Some(false), Some(true)],
    }
}

/// The window automaton of the second golden thread section 4:
/// IN_FLIGHT and FREE; keys in order: in-flight, acknowledged, free -
/// the cell constants of [`crate::window`]; both states halt accepted
/// at the horizon.
pub fn window() -> Automaton {
    Automaton {
        table: vec![vec![Some(0), Some(0), Some(1)], vec![None, None, Some(1)]],
        verdicts: vec![Some(true), Some(true)],
    }
}

#[cfg(test)]
mod tests {
    use super::Verdict;
    use super::philosophers;
    use super::verdict;

    #[test]
    fn an_unplaced_key_rejects_and_the_start_cannot_anchor() {
        let automaton = philosophers();
        assert_eq!(verdict(&automaton, 1, &[3]), Verdict::Reject);
        assert_eq!(verdict(&automaton, 0, &[]), Verdict::Undefined);
    }
}
