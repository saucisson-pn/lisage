//! Orders as first-class values (M2-10, issue #22, proposal section
//! 3.1): an order is a value typed against a reference schema of
//! M2-6, alignment is typing - two operands compose only under a
//! common order, the compiler introduces the conversion explicitly.
//! Every constructor of the type algebra carries its block
//! permutation: the atom's permutation reorders the edge enumeration
//! (never the levels), the compound constructors reorder their blocks
//! (a key block, a position block, a variant block), the enumeration
//! unfolds dynamically and carries no static permutation. The level
//! track of an order is its linear layout; the vtree (the order view
//! of the reader, M2-9) is its tree shape. A conversion between two
//! orders is predicted before it is paid: the crossing count of the
//! two tracks (statement C3; the physical conversion at the pool is
//! the M2-11 work, issue #23).

use std::collections::BTreeMap;

use lisage_lang::schema::{Compilation, Edge, Schema};
use lisage_lang::value::{Label, Value};

use crate::error::PlanError;
use crate::vtree::Vtree;

/// The canonical address of one level: the child steps from the root
/// of the decomposition. Two steps per key or position block (the
/// presence level, then the value or element subtree), one step per
/// presence or occurrence level, one step past the discriminant per
/// variant.
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub struct Address(Vec<u32>);

impl Address {
    /// The address of a root level.
    pub fn root() -> Address {
        Address(Vec::new())
    }

    /// The address of a child level, one step down.
    pub fn child(&self, step: u32) -> Address {
        let mut steps = self.0.clone();
        steps.push(step);
        Address(steps)
    }

    /// The child steps of the address, root first.
    pub fn steps(&self) -> &[u32] {
        &self.0
    }
}

/// The order of the levels of a schema: one variant per constructor of
/// the reference algebra, each carrying the permutation of its blocks
/// (the v1 combinators at the block grain). The bounded instance only
/// (T5): every track is finite, computed from the declaration.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Order {
    /// The single level of an atom domain: the permutation reorders
    /// the edge enumeration, never the levels.
    Atom {
        /// The permutation of the domain enumeration.
        permutation: Vec<u32>,
    },
    /// One presence level per element of the element universe, in the
    /// permuted block order (the element's own decomposition stays
    /// folded under its presence level; the v1 sweep pins the
    /// canonical element enumeration of M2-6).
    Set {
        /// The permutation of the presence levels.
        permutation: Vec<u32>,
    },
    /// One key block per key of the key universe: the presence level,
    /// then the value levels under it.
    Map {
        /// The permutation of the key blocks.
        permutation: Vec<u32>,
        /// The order of the value levels, under every key block.
        values: Box<Order>,
    },
    /// One position block per position of the bound (the end marker's
    /// block included): the position level, then the element levels
    /// under it. The static skeleton of the positional compilation.
    Positions {
        /// The permutation of the position blocks.
        permutation: Vec<u32>,
        /// The order of the element levels, under every position
        /// block.
        element: Box<Order>,
    },
    /// One occurrence level per occurrence of the bound: the
    /// unfolding is dynamic (bounded by the length, T5), no static
    /// permutation; each occurrence hosts the reference decomposition
    /// of its element.
    Enumeration,
    /// The discriminant level, then one block per variant: the
    /// variant's levels, one step past the discriminant.
    Tag {
        /// The permutation of the variant blocks.
        permutation: Vec<u32>,
        /// The orders of the variants, in the declared label order.
        variants: Vec<(Label, Order)>,
    },
}

impl Order {
    /// An atom order over the permuted domain enumeration.
    pub fn atom(permutation: Vec<u32>) -> Order {
        Order::Atom { permutation }
    }

    /// A set order over the permuted presence levels.
    pub fn set(permutation: Vec<u32>) -> Order {
        Order::Set { permutation }
    }

    /// A map order over the permuted key blocks.
    pub fn map(permutation: Vec<u32>, values: Order) -> Order {
        Order::Map {
            permutation,
            values: Box::new(values),
        }
    }

    /// A positions order over the permuted position blocks.
    pub fn positions(permutation: Vec<u32>, element: Order) -> Order {
        Order::Positions {
            permutation,
            element: Box::new(element),
        }
    }

    /// An enumeration order: the dynamic unfolding carries no static
    /// permutation.
    pub fn enumeration() -> Order {
        Order::Enumeration
    }

    /// A tag order over the permuted variant blocks.
    pub fn tag(permutation: Vec<u32>, variants: Vec<(Label, Order)>) -> Order {
        Order::Tag { permutation, variants }
    }

    /// The declared order of a schema: the identity permutation
    /// everywhere - the canonical reading of M2-6.
    pub fn canonical(schema: &Schema) -> Order {
        match schema {
            Schema::Atom(domain) => {
                Order::Atom { permutation: (0..domain.size()).collect() }
            }
            Schema::Set(element) => {
                Order::Set {
                    permutation: (0..element.universe().len() as u32).collect(),
                }
            }
            Schema::Map(keys, values) => Order::Map {
                permutation: (0..keys.universe().len() as u32).collect(),
                values: Box::new(Order::canonical(values)),
            },
            Schema::Seq { bound, element, compilation } => match compilation {
                Compilation::Positions => Order::Positions {
                    permutation: (0..=*bound).collect(),
                    element: Box::new(Order::canonical(element)),
                },
                Compilation::Enumeration => Order::Enumeration,
            },
            Schema::Tag(variants) => Order::Tag {
                permutation: (0..variants.len() as u32).collect(),
                variants: variants
                    .iter()
                    .map(|(label, schema)| (*label, Order::canonical(schema)))
                    .collect(),
            },
        }
    }

    /// Whether the order reads through the schema: every permutation
    /// is a permutation of the declared blocks, every variant label is
    /// declared, the compilations match. Typing is checked here,
    /// assumed by the layouts and the walks below.
    pub fn typed_against(&self, schema: &Schema) -> bool {
        let declared =
            |permutation: &[u32], size: usize| permutation.len() == size && {
                let mut sorted = permutation.to_vec();
                sorted.sort_unstable();
                (0..size as u32).eq(sorted.iter().copied())
            };
        match (self, schema) {
            (Order::Atom { permutation }, Schema::Atom(domain)) => {
                declared(permutation, domain.size() as usize)
            }
            (Order::Set { permutation }, Schema::Set(element)) => {
                declared(permutation, element.universe().len())
            }
            (Order::Map { permutation, values }, Schema::Map(keys, value_schema)) => {
                declared(permutation, keys.universe().len())
                    && values.typed_against(value_schema)
            }
            (
                Order::Positions { permutation, element },
                Schema::Seq {
                    bound,
                    element: element_schema,
                    compilation: Compilation::Positions,
                },
            ) => declared(permutation, *bound as usize + 1)
                && element.typed_against(element_schema),
            (Order::Enumeration, Schema::Seq {
                compilation: Compilation::Enumeration,
                ..
            }) => true,
            (Order::Tag { permutation, variants }, Schema::Tag(declared_variants)) => {
                declared(permutation, declared_variants.len())
                    && variants.len() == declared_variants.len()
                    && variants
                        .iter()
                        .zip(declared_variants)
                        .all(|((label, order), (name, schema))| {
                            label == name && order.typed_against(schema)
                        })
            }
            _ => false,
        }
    }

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
                for step in permutation {
                    track.push(prefix.child(*step));
                }
            }
            (Order::Map { permutation, values }, Schema::Map(_, value_schema)) => {
                for step in permutation {
                    track.push(prefix.child(2 * step));
                    values.lay(value_schema, &prefix.child(2 * step + 1), track);
                }
            }
            (
                Order::Positions { permutation, element },
                Schema::Seq {
                    element: element_schema,
                    compilation: Compilation::Positions,
                    ..
                },
            ) => {
                for step in permutation {
                    track.push(prefix.child(2 * step));
                    element.lay(element_schema, &prefix.child(2 * step + 1), track);
                }
            }
            (Order::Enumeration, Schema::Seq { bound, .. }) => {
                for step in 0..=*bound {
                    track.push(prefix.child(step));
                }
            }
            (Order::Tag { permutation, variants }, Schema::Tag(declared)) => {
                track.push(prefix.clone());
                for step in permutation {
                    let (_, order) = &variants[*step as usize];
                    let (_, variant_schema) = &declared[*step as usize];
                    order.lay(variant_schema, &prefix.child(step + 1), track);
                }
            }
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
            (
                Order::Map { permutation, values },
                Schema::Map(keys, value_schema),
                Value::Map(map),
            ) => {
                let universe = keys.universe();
                for step in permutation {
                    match map.get(&universe[*step as usize]) {
                        Some(entry) => {
                            pairs.push((prefix.child(2 * step), Edge::Present));
                            values.observe(
                                value_schema,
                                entry,
                                &prefix.child(2 * step + 1),
                                pairs,
                            );
                        }
                        None => pairs.push((prefix.child(2 * step), Edge::Absent)),
                    }
                }
            }
            (
                Order::Positions { permutation, element },
                Schema::Seq {
                    element: element_schema,
                    compilation: Compilation::Positions,
                    ..
                },
                Value::Seq(items),
            ) => {
                for step in permutation {
                    let position = *step as usize;
                    if position < items.len() {
                        pairs.push((prefix.child(*step), Edge::Present));
                        element.observe(
                            element_schema,
                            &items[position],
                            &prefix.child(2 * step + 1),
                            pairs,
                        );
                    } else if position == items.len() {
                        pairs.push((prefix.child(*step), Edge::Present));
                        pairs.push((prefix.child(2 * step + 1), Edge::End));
                    } else {
                        pairs.push((prefix.child(*step), Edge::Absent));
                    }
                }
            }
            (
                Order::Enumeration,
                Schema::Seq {
                    element: element_schema,
                    compilation: Compilation::Enumeration,
                    ..
                },
                Value::Seq(items),
            ) => {
                let canonical_element = Order::canonical(element_schema);
                for (index, item) in items.iter().enumerate() {
                    canonical_element.observe(
                        element_schema,
                        item,
                        &prefix.child(index as u32),
                        pairs,
                    );
                }
                pairs.push((prefix.child(items.len() as u32), Edge::End));
            }
            (
                Order::Tag { variants, .. },
                Schema::Tag(declared),
                Value::Tag(label, payload),
            ) => {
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
                    &prefix.child(index as u32 + 1),
                    pairs,
                );
            }
            _ => unreachable!("the value is typed against the schema"),
        }
    }

    /// Whether two orders are aligned: the same order value. Typing
    /// against a common schema is the caller's contract; alignment
    /// alone gates the composition.
    pub fn aligned(&self, other: &Order) -> bool {
        self == other
    }

    /// The composition of two aligned orders: alignment is typing,
    /// two operands without a common order do not compose, they fail
    /// typed at the boundary.
    pub fn compose(&self, other: &Order) -> Result<Order, PlanError> {
        if self.aligned(other) {
            Ok(self.clone())
        } else {
            Err(PlanError::MisalignedOrders)
        }
    }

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

    /// The tree shape of the level track: the balanced fold. The
    /// reader's order view (M2-9) embeds it, the front never
    /// recomputes the layout.
    pub fn vtree(&self, schema: &Schema) -> Result<Vtree, PlanError> {
        Ok(Vtree::balanced(&self.track(schema)?))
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

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use lisage_lang::schema::{Compilation, Edge, Schema};
    use lisage_lang::value::{Atom, Label, Value};

    use super::Order;
    use crate::error::PlanError;

    fn transfer() -> Schema {
        Schema::map(Schema::atom("left", 2), Schema::atom("right", 2))
    }

    /// The reversal conversion: every block permutation reversed.
    fn reversed(order: &Order) -> Order {
        match order {
            Order::Atom { permutation } => Order::Atom {
                permutation: permutation.iter().rev().copied().collect(),
            },
            Order::Set { permutation } => Order::Set {
                permutation: permutation.iter().rev().copied().collect(),
            },
            Order::Map { permutation, values } => Order::Map {
                permutation: permutation.iter().rev().copied().collect(),
                values: Box::new(reversed(values)),
            },
            Order::Positions { permutation, element } => Order::Positions {
                permutation: permutation.iter().rev().copied().collect(),
                element: Box::new(reversed(element)),
            },
            Order::Enumeration => Order::Enumeration,
            Order::Tag { permutation, variants } => Order::Tag {
                permutation: permutation.iter().rev().copied().collect(),
                variants: variants
                    .iter()
                    .map(|(label, order)| (*label, reversed(order)))
                    .collect(),
            },
        }
    }

    #[test]
    fn test_the_canonical_order_walks_the_reference_path() {
        let schema = transfer();
        let canonical = Order::canonical(&schema);
        assert!(canonical.typed_against(&schema), "the declared order is typed");
        for value in schema.universe() {
            let pairs =
                canonical.decompose(&schema, &value).expect("the walk decomposes");
            let walked: Vec<&Edge> = pairs.iter().map(|(_, edge)| edge).collect();
            let path = schema.path(&value).expect("the value is typed");
            assert_eq!(
                walked,
                path.iter().collect::<Vec<_>>(),
                "the identity order walks exactly the reference path"
            );
        }
    }

    #[test]
    fn test_the_track_lengths_pin() {
        let cases: Vec<(Schema, usize)> = vec![
            (Schema::atom("bits", 2), 1),
            (Schema::set(Schema::atom("bits", 2)), 2),
            (transfer(), 4),
            (
                Schema::seq(2, Schema::atom("bits", 2), Compilation::Positions),
                6,
            ),
            (
                Schema::seq(2, Schema::atom("bits", 2), Compilation::Enumeration),
                3,
            ),
            (
                Schema::tag(vec![
                    (Label("idle"), Schema::atom("phase", 3)),
                    (Label("pair"), transfer()),
                ]),
                6,
            ),
        ];
        for (schema, expected) in cases {
            let canonical = Order::canonical(&schema);
            assert!(canonical.typed_against(&schema), "the order is typed");
            assert_eq!(
                canonical.track(&schema).expect("the track lays").len(),
                expected,
                "the level count pins"
            );
        }
    }

    #[test]
    fn test_the_conversion_preserves_the_reading() {
        let schema = transfer();
        let canonical = Order::canonical(&schema);
        let converted = Order::Map {
            permutation: vec![1, 0],
            values: Box::new(Order::Atom { permutation: vec![0, 1] }),
        };
        assert!(converted.typed_against(&schema), "the converted order is typed");
        for value in schema.universe() {
            let mut mine =
                canonical.decompose(&schema, &value).expect("the canonical walk");
            let mut theirs =
                converted.decompose(&schema, &value).expect("the converted walk");
            mine.sort_by(|left, right| left.0.cmp(&right.0));
            theirs.sort_by(|left, right| left.0.cmp(&right.0));
            assert_eq!(
                mine, theirs,
                "converting reorders the levels, never the reading"
            );
        }
    }

    #[test]
    fn test_the_walk_follows_the_converted_track() {
        let schema = Schema::seq(2, Schema::atom("bits", 2), Compilation::Positions);
        let canonical = Order::canonical(&schema);
        let converted = reversed(&canonical);
        let track = converted.track(&schema).expect("the converted track lays");
        let mut positions: BTreeMap<crate::order::Address, usize> = BTreeMap::new();
        for (index, address) in track.iter().enumerate() {
            positions.insert(address.clone(), index);
        }
        for value in schema.universe() {
            let pairs =
                converted.decompose(&schema, &value).expect("the converted walk");
            let mut previous: Option<usize> = None;
            for (address, _) in &pairs {
                let at = positions[address];
                assert!(
                    previous.map_or(true, |before| at > before),
                    "the walk follows the converted track"
                );
                previous = Some(at);
            }
        }
    }

    #[test]
    fn test_the_marker_closes_the_full_walk_at_the_bound() {
        let schema = Schema::seq(2, Schema::atom("bits", 2), Compilation::Positions);
        let canonical = Order::canonical(&schema);
        let full = Value::Seq(vec![Value::Atom(Atom(0)), Value::Atom(Atom(1))]);
        let pairs = canonical.decompose(&schema, &full).expect("the walk decomposes");
        let (address, edge) = pairs.last().expect("the walk closes");
        assert_eq!(*edge, Edge::End, "the marker closes the walk");
        assert_eq!(address.steps(), &[5u32][..], "the marker sits at the bound");
    }

    #[test]
    fn test_typed_against_rejects_the_malformed_orders() {
        let bits = Schema::atom("bits", 2);
        assert!(
            !Order::Atom { permutation: vec![0] }.typed_against(&bits),
            "the wrong length is rejected"
        );
        assert!(
            !Order::Atom { permutation: vec![0, 0] }.typed_against(&bits),
            "the repeated entry is rejected"
        );
        let tagged = Schema::tag(vec![(Label("idle"), Schema::atom("phase", 3))]);
        let foreign = Order::Tag {
            permutation: vec![0],
            variants: vec![(
                Label("other"),
                Order::Atom { permutation: vec![0, 1, 2] },
            )],
        };
        assert!(
            !foreign.typed_against(&tagged),
            "the foreign variant label is rejected"
        );
        let enumeration =
            Schema::seq(2, bits.clone(), Compilation::Enumeration);
        let positions = Order::Positions {
            permutation: vec![0, 1, 2],
            element: Box::new(Order::canonical(&bits)),
        };
        assert!(
            !positions.typed_against(&enumeration),
            "the positions order does not read an enumeration"
        );
        assert!(
            !Order::Enumeration.typed_against(
                &Schema::seq(2, bits.clone(), Compilation::Positions)
            ),
            "the enumeration order does not read a positions schema"
        );
    }

    #[test]
    fn test_the_crossing_pins_and_stays_symmetric() {
        let schema = transfer();
        let canonical = Order::canonical(&schema);
        let swapped = Order::Map {
            permutation: vec![1, 0],
            values: Box::new(Order::Atom { permutation: vec![0, 1] }),
        };
        assert_eq!(
            canonical.crossing(&swapped, &schema),
            Ok(4),
            "the swap of two key blocks crosses four level pairs"
        );
        assert_eq!(
            swapped.crossing(&canonical, &schema),
            Ok(4),
            "the crossing is symmetric"
        );
        assert_eq!(
            canonical.crossing(&canonical, &schema),
            Ok(0),
            "the identity crossing is free"
        );
        let positions = Schema::seq(2, Schema::atom("bits", 2), Compilation::Positions);
        let position_order = Order::canonical(&positions);
        let reversed_positions = reversed(&position_order);
        assert_eq!(
            position_order.crossing(&reversed_positions, &positions),
            Ok(12),
            "the reversed positions cross twelve level pairs"
        );
    }

    #[test]
    fn test_the_atom_permutation_never_crosses_levels() {
        let schema = Schema::atom("bits", 2);
        let canonical = Order::canonical(&schema);
        let flipped = Order::Atom { permutation: vec![1, 0] };
        assert!(!canonical.aligned(&flipped), "the edge enumeration differs");
        assert_eq!(
            canonical.crossing(&flipped, &schema),
            Ok(0),
            "the levels never cross: the atom permutation reorders edges"
        );
        assert_eq!(
            canonical.compose(&flipped),
            Err(PlanError::MisalignedOrders),
            "the distinct orders do not compose"
        );
        assert_eq!(
            canonical.compose(&canonical),
            Ok(canonical.clone()),
            "a common order composes"
        );
        let untyped = Order::Atom { permutation: vec![0, 1, 2] };
        assert_eq!(
            untyped.track(&schema),
            Err(PlanError::UntypedOrder),
            "an untyped order carries no track"
        );
    }
}
