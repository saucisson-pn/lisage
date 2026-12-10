//! The sliding-window corpus charge (M2-3, issue #15): the second
//! golden thread,
//! `docs/second-golden-thread-example-the-sliding-window-protocol.md`,
//! modeled naively on its bounded instance (window k, bases below a
//! bound), without any decision diagram.
//!
//! A state is the sender window: the base (the first sequence number
//! of the window) and k cells, each in-flight, acknowledged or free;
//! the explicit `Value::Map` carries 0 to the base and 1 + i to the
//! cell of position i. The three events (send, ack, slide) fire over
//! the bounded instance; the golden numbers of the document are the
//! window configurations per base (section 3: 2^(k+1) - 1 for
//! k = 1..5).

use std::collections::BTreeMap;
use std::collections::BTreeSet;

use lisage_lang::interpreter::saturate;
use lisage_lang::value::Atom;
use lisage_lang::value::Value;

/// Cell in-flight: sent, not acknowledged.
pub const IN_FLIGHT: u64 = 0;
/// Cell acknowledged: sent, the receiver holds it.
pub const ACKNOWLEDGED: u64 = 1;
/// Cell free: never sent.
pub const FREE: u64 = 2;

/// Key of the base field in the state map encoding.
const BASE_FIELD_KEY: u64 = 0;
/// Offset of the cell keys: position i maps to key CELL_KEY_OFFSET + i.
const CELL_KEY_OFFSET: u64 = 1;

/// A window state: the base and its k cells.
pub fn state(base: u64, cells: &[u64]) -> Value {
    let mut fields = BTreeMap::new();
    fields.insert(atom_value(BASE_FIELD_KEY), atom_value(base));
    for (position, cell) in cells.iter().enumerate() {
        fields.insert(
            atom_value(CELL_KEY_OFFSET + position as u64),
            atom_value(*cell),
        );
    }
    Value::Map(fields)
}

/// The initial state: base 0, every cell free.
pub fn initial(window: usize) -> Value {
    state(0, &vec![FREE; window])
}

/// Decodes a window state back to (base, cells).
pub fn decode(member: &Value) -> (u64, Vec<u64>) {
    let Value::Map(fields) = member else {
        unreachable!("a window state is an explicit map of atoms");
    };
    let base = match fields.get(&atom_value(BASE_FIELD_KEY)) {
        Some(Value::Atom(Atom(base))) => *base,
        _ => unreachable!("the base of a window state is an atom"),
    };
    let cells = fields
        .values()
        .skip(CELL_KEY_OFFSET as usize)
        .map(|value| match value {
            Value::Atom(Atom(cell)) => *cell,
            _ => unreachable!("a window cell is an atom"),
        })
        .collect();
    (base, cells)
}

fn atom_value(index: u64) -> Value {
    Value::Atom(Atom(index))
}

/// Image of `send`: the smallest free sequence number of the window
/// becomes in-flight.
fn send_image(base: u64, cells: &[u64]) -> Option<(u64, Vec<u64>)> {
    let mut image = cells.to_vec();
    let first = image.iter().position(|cell| *cell == FREE)?;
    image[first] = IN_FLIGHT;
    Some((base, image))
}

/// Image of `ack(position)`: selective acknowledgment, any in-flight
/// cell becomes acknowledged.
fn ack_image(base: u64, cells: &[u64], position: usize) -> Option<(u64, Vec<u64>)> {
    if cells[position] != IN_FLIGHT {
        return None;
    }
    let mut image = cells.to_vec();
    image[position] = ACKNOWLEDGED;
    Some((base, image))
}

/// Image of `slide`: the base cell is acknowledged, the base advances
/// by one step, the acknowledged cell leaves the window and a free
/// cell enters; bounded by `base_bound` on this instance.
fn slide_image(base: u64, cells: &[u64], base_bound: u64) -> Option<(u64, Vec<u64>)> {
    if cells[0] != ACKNOWLEDGED || base >= base_bound {
        return None;
    }
    let mut image = cells[1..].to_vec();
    image.push(FREE);
    Some((base + 1, image))
}

/// One saturation round over the bounded instance.
pub fn step(base_bound: u64) -> impl Fn(&BTreeSet<Value>) -> BTreeSet<Value> {
    move |current| {
        let mut images = BTreeSet::new();
        for member in current {
            let (base, cells) = decode(member);
            if let Some((next_base, next_cells)) = send_image(base, &cells) {
                images.insert(state(next_base, &next_cells));
            }
            for position in 0..cells.len() {
                if let Some((next_base, next_cells)) = ack_image(base, &cells, position) {
                    images.insert(state(next_base, &next_cells));
                }
            }
            if let Some((next_base, next_cells)) = slide_image(base, &cells, base_bound) {
                images.insert(state(next_base, &next_cells));
            }
        }
        images
    }
}

/// The reachable space of the bounded instance (path A of the
/// triptych on this charge).
pub fn reachability(window: usize, base_bound: u64) -> BTreeSet<Value> {
    let mut start = BTreeSet::new();
    start.insert(initial(window));
    saturate(step(base_bound), start)
}

/// The well-typed window words (section 3):
/// (in-flight | acknowledged)^j free^(k - j), j <= k.
pub fn language(window: usize) -> BTreeSet<Vec<u64>> {
    let mut words = BTreeSet::new();
    for prefix in 0..=window {
        for pattern in 0..(1u64 << prefix) {
            let mut word = Vec::with_capacity(window);
            for position in 0..prefix {
                let cell = if (pattern & (1 << position)) == 0 {
                    IN_FLIGHT
                } else {
                    ACKNOWLEDGED
                };
                word.push(cell);
            }
            word.extend(vec![FREE; window - prefix]);
            words.insert(word);
        }
    }
    words
}

#[cfg(test)]
mod tests {
    use super::ACKNOWLEDGED;
    use super::FREE;
    use super::IN_FLIGHT;
    use super::ack_image;
    use super::send_image;
    use super::slide_image;

    #[test]
    fn send_needs_a_free_cell() {
        assert_eq!(send_image(0, &[IN_FLIGHT, ACKNOWLEDGED]), None);
        assert_eq!(
            send_image(0, &[ACKNOWLEDGED, FREE]),
            Some((0, vec![ACKNOWLEDGED, IN_FLIGHT]))
        );
    }

    #[test]
    fn ack_needs_an_in_flight_cell() {
        assert_eq!(ack_image(0, &[FREE], 0), None);
        assert_eq!(ack_image(0, &[ACKNOWLEDGED], 0), None);
        assert_eq!(ack_image(0, &[IN_FLIGHT], 0), Some((0, vec![ACKNOWLEDGED])));
    }

    #[test]
    fn slide_needs_an_acknowledged_base_below_the_bound() {
        assert_eq!(slide_image(0, &[IN_FLIGHT], 3), None);
        assert_eq!(slide_image(3, &[ACKNOWLEDGED], 3), None);
        assert_eq!(
            slide_image(0, &[ACKNOWLEDGED, FREE], 3),
            Some((1, vec![FREE, FREE]))
        );
    }
}
