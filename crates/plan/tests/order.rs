use std::collections::BTreeMap;

use lisage_lang::schema::{Compilation, Edge, Schema};
use lisage_lang::value::{Atom, Label, Value};

use lisage_plan::error::PlanError;
use lisage_plan::order::Order;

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
        Order::Map {
            permutation,
            values,
        } => Order::Map {
            permutation: permutation.iter().rev().copied().collect(),
            values: Box::new(reversed(values)),
        },
        Order::Positions {
            permutation,
            element,
        } => Order::Positions {
            permutation: permutation.iter().rev().copied().collect(),
            element: Box::new(reversed(element)),
        },
        Order::Enumeration => Order::Enumeration,
        Order::Tag {
            permutation,
            variants,
        } => Order::Tag {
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
    assert!(
        canonical.typed_against(&schema),
        "the declared order is typed"
    );
    for value in schema.universe() {
        let pairs = canonical
            .decompose(&schema, &value)
            .expect("the walk decomposes");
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
        values: Box::new(Order::Atom {
            permutation: vec![0, 1],
        }),
    };
    assert!(
        converted.typed_against(&schema),
        "the converted order is typed"
    );
    for value in schema.universe() {
        let mut mine = canonical
            .decompose(&schema, &value)
            .expect("the canonical walk");
        let mut theirs = converted
            .decompose(&schema, &value)
            .expect("the converted walk");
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
    let mut positions: BTreeMap<lisage_plan::order::Address, usize> = BTreeMap::new();
    for (index, address) in track.iter().enumerate() {
        positions.insert(address.clone(), index);
    }
    for value in schema.universe() {
        let pairs = converted
            .decompose(&schema, &value)
            .expect("the converted walk");
        let mut previous: Option<usize> = None;
        for (address, _) in &pairs {
            let at = positions[address];
            assert!(
                previous.is_none_or(|before| at > before),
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
    let pairs = canonical
        .decompose(&schema, &full)
        .expect("the walk decomposes");
    let (address, edge) = pairs.last().expect("the walk closes");
    assert_eq!(*edge, Edge::End, "the marker closes the walk");
    assert_eq!(address.steps(), &[5u32][..], "the marker sits at the bound");
}

#[test]
fn test_typed_against_rejects_the_malformed_orders() {
    let bits = Schema::atom("bits", 2);
    assert!(
        !Order::Atom {
            permutation: vec![0]
        }
        .typed_against(&bits),
        "the wrong length is rejected"
    );
    assert!(
        !Order::Atom {
            permutation: vec![0, 0]
        }
        .typed_against(&bits),
        "the repeated entry is rejected"
    );
    let tagged = Schema::tag(vec![(Label("idle"), Schema::atom("phase", 3))]);
    let foreign = Order::Tag {
        permutation: vec![0],
        variants: vec![(
            Label("other"),
            Order::Atom {
                permutation: vec![0, 1, 2],
            },
        )],
    };
    assert!(
        !foreign.typed_against(&tagged),
        "the foreign variant label is rejected"
    );
    let enumeration = Schema::seq(2, bits.clone(), Compilation::Enumeration);
    let positions = Order::Positions {
        permutation: vec![0, 1, 2],
        element: Box::new(Order::canonical(&bits)),
    };
    assert!(
        !positions.typed_against(&enumeration),
        "the positions order does not read an enumeration"
    );
    assert!(
        !Order::Enumeration.typed_against(&Schema::seq(2, bits.clone(), Compilation::Positions)),
        "the enumeration order does not read a positions schema"
    );
}

#[test]
fn test_the_crossing_pins_and_stays_symmetric() {
    let schema = transfer();
    let canonical = Order::canonical(&schema);
    let swapped = Order::Map {
        permutation: vec![1, 0],
        values: Box::new(Order::Atom {
            permutation: vec![0, 1],
        }),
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
    let flipped = Order::Atom {
        permutation: vec![1, 0],
    };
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
    let untyped = Order::Atom {
        permutation: vec![0, 1, 2],
    };
    assert_eq!(
        untyped.track(&schema),
        Err(PlanError::UntypedOrder),
        "an untyped order carries no track"
    );
}
