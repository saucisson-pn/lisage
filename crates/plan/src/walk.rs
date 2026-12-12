//! The level track and the decomposing walk of an order: the walk
//! follows the order's layout, so the addresses it emits follow the
//! track.

use std::collections::{BTreeMap, BTreeSet};

use lisage_lang::schema::Schema;
use lisage_lang::value::{Label, Value};

use crate::error::PlanError;
use crate::order::{Address, Order};
use lisage_lang::schema::{Compilation, Edge};

/// Two steps per key or position block: the presence level, then the
/// value or element subtree.
const BLOCK_STRIDE: u32 = 2;

/// One step past the discriminant per variant block.
const VARIANT_CHILD_OFFSET: u32 = 1;

/// The second step of a key or position block: the value or element
/// subtree follows the presence level.
const SUBTREE_STEP_OFFSET: u32 = 1;

impl Order {
    /// The level track of the order: the addresses of its levels in
    /// the order's layout. Typed first: an untyped order carries no
    /// track.
    pub fn track(&self, schema: &Schema) -> Result<Vec<Address>, PlanError> {
        if !self.typed_against(schema) {
            return Err(PlanError::UntypedOrder);
        }
        let mut track = Vec::new();
        self.lay(schema, &Address::root(), &mut track);
        Ok(track)
    }

    fn lay(&self, schema: &Schema, prefix: &Address, track: &mut Vec<Address>) {
        match (self, schema) {
            (Order::Atom { .. }, Schema::Atom(_)) => track.push(prefix.clone()),
            (Order::Set { permutation }, Schema::Set(_)) => {
                lay_set(permutation, prefix, track);
            }
            (
                Order::Map {
                    permutation,
                    values,
                },
                Schema::Map(_, value_schema),
            ) => lay_map(permutation, values, value_schema, prefix, track),
            (
                Order::Positions {
                    permutation,
                    element,
                },
                Schema::Seq {
                    element: element_schema,
                    compilation: Compilation::Positions,
                    ..
                },
            ) => lay_positions(permutation, element, element_schema, prefix, track),
            (Order::Enumeration, Schema::Seq { bound, .. }) => {
                lay_enumeration(*bound, prefix, track);
            }
            (
                Order::Tag {
                    permutation,
                    variants,
                },
                Schema::Tag(declared),
            ) => lay_tag(permutation, variants, declared, prefix, track),
            _ => unreachable!("the order reads through the schema"),
        }
    }

    /// The order-aware decomposition of the value: one observation per
    /// useful edge, each at its address, in the order's layout. Under
    /// the identity order the reading is exactly the M2-6 reference
    /// path (pinned by the C3 property); under any typed conversion
    /// the observations permute with the track, the reading never
    /// changes.
    pub fn decompose(
        &self,
        schema: &Schema,
        value: &Value,
    ) -> Result<Vec<(Address, Edge)>, PlanError> {
        if !self.typed_against(schema) {
            return Err(PlanError::UntypedOrder);
        }
        if !schema.contains(value) {
            return Err(PlanError::UntypedValue);
        }
        let mut pairs = Vec::new();
        self.observe(schema, value, &Address::root(), &mut pairs);
        Ok(pairs)
    }

    fn observe(
        &self,
        schema: &Schema,
        value: &Value,
        prefix: &Address,
        pairs: &mut Vec<(Address, Edge)>,
    ) {
        match (self, schema, value) {
            (Order::Atom { .. }, Schema::Atom(_), Value::Atom(atom)) => {
                pairs.push((prefix.clone(), Edge::Atom(*atom)));
            }
            (Order::Set { permutation }, Schema::Set(element), Value::Set(members)) => {
                observe_set(permutation, element, members, prefix, pairs);
            }
            (
                Order::Map {
                    permutation,
                    values,
                },
                Schema::Map(keys, value_schema),
                Value::Map(map),
            ) => observe_map(permutation, values, keys, value_schema, map, prefix, pairs),
            (
                Order::Positions {
                    permutation,
                    element,
                },
                Schema::Seq {
                    element: element_schema,
                    compilation: Compilation::Positions,
                    ..
                },
                Value::Seq(items),
            ) => observe_positions(permutation, element, element_schema, items, prefix, pairs),
            (
                Order::Enumeration,
                Schema::Seq {
                    element: element_schema,
                    compilation: Compilation::Enumeration,
                    ..
                },
                Value::Seq(items),
            ) => observe_enumeration(element_schema, items, prefix, pairs),
            (Order::Tag { variants, .. }, Schema::Tag(declared), Value::Tag(label, payload)) => {
                observe_tag(variants, declared, label, payload, prefix, pairs);
            }
            _ => unreachable!("the value is typed against the schema"),
        }
    }
}

/// The set's track: one level per member, in the permutation's order.
fn lay_set(permutation: &[u32], prefix: &Address, track: &mut Vec<Address>) {
    for step in permutation {
        track.push(prefix.child(*step));
    }
}

/// The map's track: a presence level then the value subtree per key,
/// two steps per key block, in the permutation's order.
fn lay_map(
    permutation: &[u32],
    values: &Order,
    value_schema: &Schema,
    prefix: &Address,
    track: &mut Vec<Address>,
) {
    for step in permutation {
        track.push(prefix.child(BLOCK_STRIDE * step));
        values.lay(
            value_schema,
            &prefix.child(BLOCK_STRIDE * step + SUBTREE_STEP_OFFSET),
            track,
        );
    }
}

/// The positions' track: a presence level then the element subtree
/// per position, two steps per position block, in the permutation's
/// order.
fn lay_positions(
    permutation: &[u32],
    element: &Order,
    element_schema: &Schema,
    prefix: &Address,
    track: &mut Vec<Address>,
) {
    for step in permutation {
        track.push(prefix.child(BLOCK_STRIDE * step));
        element.lay(
            element_schema,
            &prefix.child(BLOCK_STRIDE * step + SUBTREE_STEP_OFFSET),
            track,
        );
    }
}

/// The enumeration's track: one level per occurrence, bounded by the
/// length.
fn lay_enumeration(bound: u32, prefix: &Address, track: &mut Vec<Address>) {
    for step in 0..=bound {
        track.push(prefix.child(step));
    }
}

/// The tag's track: the discriminant level, then one subtree per
/// variant, one step past the discriminant each.
fn lay_tag(
    permutation: &[u32],
    variants: &[(Label, Order)],
    declared: &[(Label, Schema)],
    prefix: &Address,
    track: &mut Vec<Address>,
) {
    track.push(prefix.clone());
    for step in permutation {
        let (_, order) = &variants[*step as usize];
        let (_, variant_schema) = &declared[*step as usize];
        order.lay(
            variant_schema,
            &prefix.child(step + VARIANT_CHILD_OFFSET),
            track,
        );
    }
}

/// The set's observations: one presence edge per member, in the
/// permutation's order.
fn observe_set(
    permutation: &[u32],
    element: &Schema,
    members: &BTreeSet<Value>,
    prefix: &Address,
    pairs: &mut Vec<(Address, Edge)>,
) {
    let universe = element.universe();
    for step in permutation {
        let member = &universe[*step as usize];
        let edge = if members.contains(member) {
            Edge::Present
        } else {
            Edge::Absent
        };
        pairs.push((prefix.child(*step), edge));
    }
}

/// The map's observations: per key, the presence level then the
/// value subtree when the key is present, two steps per key block.
fn observe_map(
    permutation: &[u32],
    values: &Order,
    keys: &Schema,
    value_schema: &Schema,
    map: &BTreeMap<Value, Value>,
    prefix: &Address,
    pairs: &mut Vec<(Address, Edge)>,
) {
    let universe = keys.universe();
    for step in permutation {
        match map.get(&universe[*step as usize]) {
            Some(entry) => {
                pairs.push((prefix.child(BLOCK_STRIDE * step), Edge::Present));
                values.observe(
                    value_schema,
                    entry,
                    &prefix.child(BLOCK_STRIDE * step + SUBTREE_STEP_OFFSET),
                    pairs,
                );
            }
            None => pairs.push((prefix.child(BLOCK_STRIDE * step), Edge::Absent)),
        }
    }
}

/// The positions' observations: per position, the presence level
/// then the element subtree, the End edge at the marker, the absent
/// edge past it.
fn observe_positions(
    permutation: &[u32],
    element: &Order,
    element_schema: &Schema,
    items: &[Value],
    prefix: &Address,
    pairs: &mut Vec<(Address, Edge)>,
) {
    for step in permutation {
        let position = *step as usize;
        if position < items.len() {
            pairs.push((prefix.child(BLOCK_STRIDE * step), Edge::Present));
            element.observe(
                element_schema,
                &items[position],
                &prefix.child(BLOCK_STRIDE * step + SUBTREE_STEP_OFFSET),
                pairs,
            );
        } else if position == items.len() {
            pairs.push((prefix.child(BLOCK_STRIDE * step), Edge::Present));
            pairs.push((
                prefix.child(BLOCK_STRIDE * step + SUBTREE_STEP_OFFSET),
                Edge::End,
            ));
        } else {
            pairs.push((prefix.child(BLOCK_STRIDE * step), Edge::Absent));
        }
    }
}

/// The enumeration's observations: the reference decomposition of
/// each occurrence, then the End edge at the length.
fn observe_enumeration(
    element_schema: &Schema,
    items: &[Value],
    prefix: &Address,
    pairs: &mut Vec<(Address, Edge)>,
) {
    let canonical_element = Order::canonical(element_schema);
    for (index, item) in items.iter().enumerate() {
        canonical_element.observe(element_schema, item, &prefix.child(index as u32), pairs);
    }
    pairs.push((prefix.child(items.len() as u32), Edge::End));
}

/// The tag's observations: the discriminant edge, then the variant's
/// payload one step past it.
fn observe_tag(
    variants: &[(Label, Order)],
    declared: &[(Label, Schema)],
    label: &Label,
    payload: &Value,
    prefix: &Address,
    pairs: &mut Vec<(Address, Edge)>,
) {
    let index = declared
        .iter()
        .position(|(name, _)| name == label)
        .expect("the value is typed against the schema");
    let (_, order) = &variants[index];
    let (_, variant_schema) = &declared[index];
    pairs.push((prefix.clone(), Edge::Discriminant(*label)));
    order.observe(
        variant_schema,
        payload,
        &prefix.child(index as u32 + VARIANT_CHILD_OFFSET),
        pairs,
    );
}

impl Order {
    /// The predicted conversion cost between this order and the
    /// target: the Kendall tau distance of the two level tracks - the
    /// number of level pairs read in opposite orders, counted by
    /// merge sort in O(n log n), never by brute force on the plan
    /// path. The brute-force cross-check lives in the bench property.
    pub fn crossing(&self, target: &Order, schema: &Schema) -> Result<u64, PlanError> {
        let source_track = self.track(schema)?;
        let target_track = target.track(schema)?;
        let mut position: BTreeMap<Address, usize> = BTreeMap::new();
        for (index, address) in target_track.iter().enumerate() {
            position.insert(address.clone(), index);
        }
        let mut sequence = Vec::with_capacity(source_track.len());
        for address in &source_track {
            sequence.push(position[address]);
        }
        Ok(inversions(&sequence))
    }
}

/// The number of inversions of the sequence: the pairs read in
/// opposite orders. Counted by merge sort, O(n log n).
fn inversions(sequence: &[usize]) -> u64 {
    fn merge_count(sequence: &[usize]) -> (Vec<usize>, u64) {
        if sequence.len() <= 1 {
            return (sequence.to_vec(), 0);
        }
        let middle = sequence.len() / 2;
        let (left, left_count) = merge_count(&sequence[..middle]);
        let (right, right_count) = merge_count(&sequence[middle..]);
        let mut merged = Vec::with_capacity(sequence.len());
        let mut count = left_count + right_count;
        let mut i = 0;
        let mut j = 0;
        while i < left.len() && j < right.len() {
            if left[i] <= right[j] {
                merged.push(left[i]);
                i += 1;
            } else {
                merged.push(right[j]);
                count += (left.len() - i) as u64;
                j += 1;
            }
        }
        merged.extend_from_slice(&left[i..]);
        merged.extend_from_slice(&right[j..]);
        (merged, count)
    }
    merge_count(sequence).1
}
