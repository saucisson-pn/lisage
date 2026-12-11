//! The philosophers corpus charge (M2-3, issue #15): the golden
//! thread of `docs/golden-thread-example-n-philosophers-end-to-end.md`,
//! modeled naively, without any decision diagram.
//!
//! A state is a ring of `size` cells, each one of the five legal cells
//! of golden thread section 3; the explicit `Value::Map` carries
//! position i to its cell. The three events (hungry, take, release)
//! fire at every position; the reachable space is the fixpoint of
//! their union, and the golden numbers of the document are the
//! cardinality of that fixpoint (section 0: 20, 56, 152, 416, 3104
//! for n = 3..8, and 536754176 at n = 20 through the counting fold).

use std::collections::BTreeSet;

use lisage_lang::interpreter::saturate;
use lisage_lang::value::Atom;
use lisage_lang::value::Value;

/// Cell (think, free): the default cell, absorbable D^def.
pub const THINK_FREE: u64 = 0;
/// Cell (hungry, free).
pub const HUNGRY_FREE: u64 = 1;
/// Cell (eat, me): the philosopher eats, both forks held.
pub const EAT_ME: u64 = 2;
/// Cell (think, prev): the previous philosopher eats.
pub const THINK_PREV: u64 = 3;
/// Cell (hungry, prev).
pub const HUNGRY_PREV: u64 = 4;

/// The five legal cells of golden thread section 3; the key order of
/// the promise automaton of `crate::forms` follows this array.
pub const LEGAL_CELLS: [u64; 5] = [THINK_FREE, HUNGRY_FREE, EAT_ME, THINK_PREV, HUNGRY_PREV];

/// A ring state: position i maps to its cell.
pub fn state(cells: &[u64]) -> Value {
    Value::Map(
        cells
            .iter()
            .enumerate()
            .map(|(position, cell)| (atom(position), atom(*cell as usize)))
            .collect(),
    )
}

/// The initial state: every philosopher thinks, every fork free.
pub fn initial(size: usize) -> Value {
    state(&vec![THINK_FREE; size])
}

/// Decodes a ring state back to its cells, in position order.
pub fn decode(member: &Value) -> Vec<u64> {
    let Value::Map(map) = member else {
        unreachable!("a ring state is an explicit map of atoms");
    };
    map.values()
        .map(|value| match value {
            Value::Atom(Atom(cell)) => *cell,
            _ => unreachable!("a ring cell is an atom"),
        })
        .collect()
}

fn atom(index: usize) -> Value {
    Value::Atom(Atom(index as u64))
}

/// Image of `hungry` at `position` (None when the guard fails): a
/// thinking philosopher becomes hungry, the forks do not move.
fn hungry_image(cells: &[u64], position: usize) -> Option<Vec<u64>> {
    let mut image = cells.to_vec();
    match image[position] {
        THINK_FREE => image[position] = HUNGRY_FREE,
        THINK_PREV => image[position] = HUNGRY_PREV,
        _ => return None,
    }
    Some(image)
}

/// Image of `take` at `position`: a hungry philosopher seizes both
/// forks - its left fork free and the right fork free; it eats, the
/// right neighbor reads `prev`.
fn take_image(cells: &[u64], position: usize) -> Option<Vec<u64>> {
    let next = next_position(position, cells.len());
    if cells[position] != HUNGRY_FREE {
        return None;
    }
    if cells[next] != THINK_FREE && cells[next] != HUNGRY_FREE {
        return None;
    }
    let mut image = cells.to_vec();
    image[position] = EAT_ME;
    image[next] = if cells[next] == THINK_FREE {
        THINK_PREV
    } else {
        HUNGRY_PREV
    };
    Some(image)
}

/// Image of `release` at `position`: an eating philosopher thinks
/// again and both forks return free.
fn release_image(cells: &[u64], position: usize) -> Option<Vec<u64>> {
    let next = next_position(position, cells.len());
    if cells[position] != EAT_ME {
        return None;
    }
    let mut image = cells.to_vec();
    image[position] = THINK_FREE;
    image[next] = if cells[next] == THINK_PREV {
        THINK_FREE
    } else {
        HUNGRY_FREE
    };
    Some(image)
}

fn next_position(position: usize, size: usize) -> usize {
    (position + 1) % size
}

/// One saturation round: every firing of every event at every
/// position, over every state of `current`.
pub fn step(current: &BTreeSet<Value>) -> BTreeSet<Value> {
    let mut images = BTreeSet::new();
    for member in current {
        let cells = decode(member);
        for position in 0..cells.len() {
            for cells in [
                hungry_image(&cells, position),
                take_image(&cells, position),
                release_image(&cells, position),
            ]
            .into_iter()
            .flatten()
            {
                images.insert(state(&cells));
            }
        }
    }
    images
}

/// The reachable space, by explicit saturation of the three events
/// over the ring (path A of the triptych on this charge).
pub fn reachability(size: usize) -> BTreeSet<Value> {
    let mut start = BTreeSet::new();
    start.insert(initial(size));
    saturate(step, start)
}

/// Ring consistency (golden thread section 3): a cell reads `prev`
/// exactly when the previous philosopher eats.
pub fn is_well_typed(cells: &[u64]) -> bool {
    (0..cells.len()).all(|position| {
        let previous = (position + cells.len() - 1) % cells.len();
        reads_prev(cells[position]) == (cells[previous] == EAT_ME)
    })
}

/// The language lane: every well-typed ring of legal cells, by
/// exhaustive enumeration (the exhaustive membership of golden thread
/// section 0).
pub fn language(size: usize) -> BTreeSet<Value> {
    let mut words = BTreeSet::new();
    let mut cells = vec![THINK_FREE; size];
    enumerate_legal(&mut cells, 0, &mut words);
    words
}

fn enumerate_legal(cells: &mut [u64], position: usize, words: &mut BTreeSet<Value>) {
    if position == cells.len() {
        if is_well_typed(cells) {
            words.insert(state(cells));
        }
        return;
    }
    for cell in LEGAL_CELLS {
        cells[position] = cell;
        enumerate_legal(cells, position + 1, words);
    }
}

fn reads_prev(cell: u64) -> bool {
    cell == THINK_PREV || cell == HUNGRY_PREV
}

/// The counting fold (golden thread sections 0 and 6.2): the closed
/// walks of the two inherited configurations (the previous
/// philosopher eats or not), the exact integer form of |R_n| = 2^n
/// times the independence polynomial of the cycle at 1/2, closed as
/// (1 + sqrt(3))^n + (1 - sqrt(3))^n.
pub fn fold_count(size: u32) -> u64 {
    let mut power = [[1u64, 0], [0, 1]];
    let matrix = [[2u64, 1], [2, 0]];
    for _ in 0..size {
        power = multiply(&power, &matrix);
    }
    power[0][0] + power[1][1]
}

fn multiply(left: &[[u64; 2]; 2], right: &[[u64; 2]; 2]) -> [[u64; 2]; 2] {
    let mut product = [[0u64; 2]; 2];
    for row in 0..2 {
        for column in 0..2 {
            for index in 0..2 {
                product[row][column] += left[row][index] * right[index][column];
            }
        }
    }
    product
}

/// The control reading of golden thread section 4: exactly `eaters`
/// eat, every other philosopher thinks, the left forks follow.
pub fn control_reading(size: usize, eaters: &[usize]) -> Value {
    let mut cells = vec![THINK_FREE; size];
    for eater in eaters {
        cells[*eater] = EAT_ME;
    }
    for position in 0..size {
        let previous = (position + size - 1) % size;
        if cells[previous] == EAT_ME && cells[position] == THINK_FREE {
            cells[position] = THINK_PREV;
        }
    }
    state(&cells)
}

#[cfg(test)]
mod tests {
    use super::EAT_ME;
    use super::HUNGRY_FREE;
    use super::THINK_FREE;
    use super::THINK_PREV;
    use super::hungry_image;
    use super::is_well_typed;
    use super::release_image;
    use super::take_image;

    #[test]
    fn hungry_needs_a_thinking_philosopher() {
        assert_eq!(hungry_image(&[EAT_ME, THINK_FREE], 0), None);
        assert_eq!(
            hungry_image(&[THINK_FREE, THINK_FREE], 0),
            Some(vec![HUNGRY_FREE, THINK_FREE])
        );
    }

    #[test]
    fn take_needs_both_forks_free() {
        assert_eq!(take_image(&[THINK_FREE, THINK_FREE], 0), None);
        assert_eq!(take_image(&[HUNGRY_FREE, THINK_PREV], 0), None);
        assert_eq!(
            take_image(&[HUNGRY_FREE, THINK_FREE], 0),
            Some(vec![EAT_ME, THINK_PREV])
        );
    }

    #[test]
    fn release_restores_both_forks() {
        assert_eq!(release_image(&[THINK_FREE, THINK_FREE], 0), None);
        assert_eq!(
            release_image(&[EAT_ME, THINK_PREV], 0),
            Some(vec![THINK_FREE, THINK_FREE])
        );
    }

    #[test]
    fn well_typedness_rejects_adjacent_eaters() {
        assert!(is_well_typed(&[THINK_FREE, EAT_ME, THINK_PREV]));
        assert!(!is_well_typed(&[EAT_ME, EAT_ME, THINK_FREE]));
    }
}
