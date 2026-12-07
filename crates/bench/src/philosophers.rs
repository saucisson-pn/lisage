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

/// The five legal cells of golden thread section 3, as a closed set:
/// adding a variant makes every match site below fail to compile.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub enum Cell {
    /// (think, free): the default cell, absorbable D^def.
    ThinkFree,
    /// (hungry, free).
    HungryFree,
    /// (eat, me): the philosopher eats, both forks held.
    EatMe,
    /// (think, previous): the previous philosopher eats.
    ThinkPrevious,
    /// (hungry, previous).
    HungryPrevious,
}

impl Cell {
    /// The five legal cells; the key order of the promise automaton of
    /// `crate::forms` follows this array.
    pub const LEGAL_CELLS: [Cell; 5] = [
        Cell::ThinkFree,
        Cell::HungryFree,
        Cell::EatMe,
        Cell::ThinkPrevious,
        Cell::HungryPrevious,
    ];

    /// The atom encoding of the cell in a `Value` map.
    pub fn as_u64(self) -> u64 {
        match self {
            Cell::ThinkFree => 0,
            Cell::HungryFree => 1,
            Cell::EatMe => 2,
            Cell::ThinkPrevious => 3,
            Cell::HungryPrevious => 4,
        }
    }

    /// The cell encoded by an atom, `None` when outside the closed set.
    fn from_u64(raw: u64) -> Option<Cell> {
        match raw {
            0 => Some(Cell::ThinkFree),
            1 => Some(Cell::HungryFree),
            2 => Some(Cell::EatMe),
            3 => Some(Cell::ThinkPrevious),
            4 => Some(Cell::HungryPrevious),
            _ => None,
        }
    }
}

/// A ring state: position i maps to its cell.
pub fn state(cells: &[Cell]) -> Value {
    Value::Map(
        cells
            .iter()
            .enumerate()
            .map(|(position, cell)| (atom(position as u64), atom(cell.as_u64())))
            .collect(),
    )
}

/// The initial state: every philosopher thinks, every fork free.
pub fn initial(size: usize) -> Value {
    state(&vec![Cell::ThinkFree; size])
}

/// Decodes a ring state back to its cells, in position order.
pub fn decode(member: &Value) -> Vec<Cell> {
    let Value::Map(map) = member else {
        unreachable!("a ring state is an explicit map of atoms");
    };
    map.values()
        .map(|value| match value {
            Value::Atom(Atom(raw)) => Cell::from_u64(*raw).expect("a ring cell is a legal atom"),
            _ => unreachable!("a ring cell is an atom"),
        })
        .collect()
}

fn atom(index: u64) -> Value {
    Value::Atom(Atom(index))
}

/// Image of `hungry` at `position` (None when the guard fails): a
/// thinking philosopher becomes hungry, the forks do not move.
fn hungry_image(cells: &[Cell], position: usize) -> Option<Vec<Cell>> {
    let mut image = cells.to_vec();
    match image[position] {
        Cell::ThinkFree => image[position] = Cell::HungryFree,
        Cell::ThinkPrevious => image[position] = Cell::HungryPrevious,
        Cell::HungryFree | Cell::EatMe | Cell::HungryPrevious => return None,
    }
    Some(image)
}

/// Image of `take` at `position`: a hungry philosopher seizes both
/// forks - its left fork free and the right fork free; it eats, the
/// right neighbor reads `previous`.
fn take_image(cells: &[Cell], position: usize) -> Option<Vec<Cell>> {
    let next = next_position(position, cells.len());
    if cells[position] != Cell::HungryFree {
        return None;
    }
    let mut image = cells.to_vec();
    image[position] = Cell::EatMe;
    image[next] = match cells[next] {
        Cell::ThinkFree => Cell::ThinkPrevious,
        Cell::HungryFree => Cell::HungryPrevious,
        Cell::EatMe | Cell::ThinkPrevious | Cell::HungryPrevious => return None,
    };
    Some(image)
}

/// Image of `release` at `position`: an eating philosopher thinks
/// again and both forks return free.
fn release_image(cells: &[Cell], position: usize) -> Option<Vec<Cell>> {
    let next = next_position(position, cells.len());
    if cells[position] != Cell::EatMe {
        return None;
    }
    let mut image = cells.to_vec();
    image[position] = Cell::ThinkFree;
    image[next] = match cells[next] {
        Cell::ThinkPrevious => Cell::ThinkFree,
        Cell::ThinkFree | Cell::HungryFree | Cell::EatMe | Cell::HungryPrevious => Cell::HungryFree,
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

/// Ring consistency (golden thread section 3): a cell reads `previous`
/// exactly when the previous philosopher eats.
pub fn is_well_typed(cells: &[Cell]) -> bool {
    (0..cells.len()).all(|position| {
        let previous = (position + cells.len() - 1) % cells.len();
        reads_previous(cells[position]) == (cells[previous] == Cell::EatMe)
    })
}

/// The language lane: every well-typed ring of legal cells, by
/// exhaustive enumeration (the exhaustive membership of golden thread
/// section 0).
pub fn language(size: usize) -> BTreeSet<Value> {
    let mut words = BTreeSet::new();
    let mut cells = vec![Cell::ThinkFree; size];
    enumerate_legal(&mut cells, 0, &mut words);
    words
}

fn enumerate_legal(cells: &mut [Cell], position: usize, words: &mut BTreeSet<Value>) {
    if position == cells.len() {
        if is_well_typed(cells) {
            words.insert(state(cells));
        }
        return;
    }
    for cell in Cell::LEGAL_CELLS {
        cells[position] = cell;
        enumerate_legal(cells, position + 1, words);
    }
}

fn reads_previous(cell: Cell) -> bool {
    matches!(cell, Cell::ThinkPrevious | Cell::HungryPrevious)
}

/// Identity of the 2x2 matrix algebra, the seed of the counting fold.
const IDENTITY_MATRIX: [[u64; 2]; 2] = [[1, 0], [0, 1]];

/// Transfer matrix of the counting fold: one step of the closed-walk
/// recurrence whose closed form |R_n| is stated on `fold_count`.
const TRANSFER_MATRIX: [[u64; 2]; 2] = [[2, 1], [2, 0]];

/// The counting fold (golden thread sections 0 and 6.2): the closed
/// walks of the two inherited configurations (the previous
/// philosopher eats or not), the exact integer form of |R_n| = 2^n
/// times the independence polynomial of the cycle at 1/2, closed as
/// (1 + sqrt(3))^n + (1 - sqrt(3))^n.
pub fn fold_count(size: u32) -> u64 {
    let mut power = IDENTITY_MATRIX;
    let matrix = TRANSFER_MATRIX;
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
    let mut cells = vec![Cell::ThinkFree; size];
    for eater in eaters {
        cells[*eater] = Cell::EatMe;
    }
    for position in 0..size {
        let previous = (position + size - 1) % size;
        if cells[previous] == Cell::EatMe && cells[position] == Cell::ThinkFree {
            cells[position] = Cell::ThinkPrevious;
        }
    }
    state(&cells)
}

#[cfg(test)]
mod tests {
    use super::Cell;
    use super::hungry_image;
    use super::is_well_typed;
    use super::release_image;
    use super::take_image;

    #[test]
    fn hungry_needs_a_thinking_philosopher() {
        assert_eq!(hungry_image(&[Cell::EatMe, Cell::ThinkFree], 0), None);
        assert_eq!(
            hungry_image(&[Cell::ThinkFree, Cell::ThinkFree], 0),
            Some(vec![Cell::HungryFree, Cell::ThinkFree])
        );
    }

    #[test]
    fn take_needs_both_forks_free() {
        assert_eq!(take_image(&[Cell::ThinkFree, Cell::ThinkFree], 0), None);
        assert_eq!(
            take_image(&[Cell::HungryFree, Cell::ThinkPrevious], 0),
            None
        );
        assert_eq!(
            take_image(&[Cell::HungryFree, Cell::ThinkFree], 0),
            Some(vec![Cell::EatMe, Cell::ThinkPrevious])
        );
    }

    #[test]
    fn release_restores_both_forks() {
        assert_eq!(release_image(&[Cell::ThinkFree, Cell::ThinkFree], 0), None);
        assert_eq!(
            release_image(&[Cell::EatMe, Cell::ThinkPrevious], 0),
            Some(vec![Cell::ThinkFree, Cell::ThinkFree])
        );
    }

    #[test]
    fn well_typedness_rejects_adjacent_eaters() {
        assert!(is_well_typed(&[
            Cell::ThinkFree,
            Cell::EatMe,
            Cell::ThinkPrevious
        ]));
        assert!(!is_well_typed(&[Cell::EatMe, Cell::EatMe, Cell::ThinkFree]));
    }
}
