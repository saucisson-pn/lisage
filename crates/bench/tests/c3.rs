//! Statement C3 (M2-4, issue #16; instantiated green at M2-10,
//! issue #22): the typed order - alignment is typing (two operands
//! compose only under a common order), and converting reorders the
//! levels without ever changing the reading. The property runs over
//! the full sweep of the M2-6 schema family: the identity order
//! walks exactly the reference path, every typed conversion
//! preserves the observations (only the track permutes), the walk
//! follows the converted track, and the crossing cost is predicted,
//! symmetric and free on the identity. The orders are the typed
//! contract only: the physical conversion at the pool is the M2-11
//! work (issue #23).

use std::collections::BTreeMap;

use lisage_lang::schema::{Compilation, Edge, Schema};
use lisage_lang::value::Label;
use lisage_plan::PlanError;
use lisage_plan::kingdom::Kingdom;
use lisage_plan::order::{Address, Order};

fn family() -> Vec<Schema> {
    vec![
        Schema::atom("bits", 2),
        Schema::set(Schema::atom("bits", 2)),
        Schema::map(Schema::atom("left", 2), Schema::atom("right", 2)),
        Schema::seq(2, Schema::atom("bits", 2), Compilation::Positions),
        Schema::seq(2, Schema::atom("bits", 2), Compilation::Enumeration),
        Schema::tag(vec![
            (Label("idle"), Schema::atom("phase", 3)),
            (
                Label("pair"),
                Schema::map(Schema::atom("left", 2), Schema::atom("right", 2)),
            ),
        ]),
    ]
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

/// The first-block swap conversion: the first and last blocks of
/// every permutation swapped.
fn swapped(order: &Order) -> Order {
    let swap = |permutation: &[u32]| {
        let mut permuted = permutation.to_vec();
        let last = permuted.len() - 1;
        permuted.swap(0, last);
        permuted
    };
    match order {
        Order::Atom { permutation } => Order::Atom {
            permutation: swap(permutation),
        },
        Order::Set { permutation } => Order::Set {
            permutation: swap(permutation),
        },
        Order::Map {
            permutation,
            values,
        } => Order::Map {
            permutation: swap(permutation),
            values: Box::new(swapped(values)),
        },
        Order::Positions {
            permutation,
            element,
        } => Order::Positions {
            permutation: swap(permutation),
            element: Box::new(swapped(element)),
        },
        Order::Enumeration => Order::Enumeration,
        Order::Tag {
            permutation,
            variants,
        } => Order::Tag {
            permutation: swap(permutation),
            variants: variants
                .iter()
                .map(|(label, order)| (*label, swapped(order)))
                .collect(),
        },
    }
}

#[test]
fn test_c3_conversions_preserve_semantics() {
    for schema in family() {
        let canonical = Order::canonical(&schema);
        assert!(
            canonical.typed_against(&schema),
            "the declared order is typed against its schema"
        );
        let track = canonical.track(&schema).expect("the canonical track lays");
        assert_eq!(
            canonical.crossing(&canonical, &schema),
            Ok(0),
            "the identity crossing is free"
        );
        for value in schema.universe() {
            let pairs = canonical
                .decompose(&schema, &value)
                .expect("the identity walk decomposes");
            let edges: Vec<&Edge> = pairs.iter().map(|(_, edge)| edge).collect();
            let path = schema.path(&value).expect("the value is typed");
            assert_eq!(
                edges,
                path.iter().collect::<Vec<_>>(),
                "the identity order walks exactly the reference path"
            );
        }
        for converted in [reversed(&canonical), swapped(&canonical)] {
            if converted == canonical {
                continue;
            }
            assert!(
                converted.typed_against(&schema),
                "the converted order stays typed"
            );
            let converted_track = converted.track(&schema).expect("the converted track lays");
            let mut mine = track.clone();
            mine.sort();
            let mut theirs = converted_track.clone();
            theirs.sort();
            assert_eq!(
                mine, theirs,
                "the conversion permutes the track, it never adds levels"
            );
            let forward = canonical
                .crossing(&converted, &schema)
                .expect("the forward crossing counts");
            let backward = converted
                .crossing(&canonical, &schema)
                .expect("the backward crossing counts");
            assert_eq!(forward, backward, "the crossing is symmetric");
            if track == converted_track {
                assert_eq!(
                    forward, 0,
                    "the atom permutation reorders edges, never levels"
                );
            } else {
                assert!(forward > 0, "a real conversion crosses levels");
            }
            let mut positions: BTreeMap<Address, usize> = BTreeMap::new();
            for (index, address) in converted_track.iter().enumerate() {
                positions.insert(address.clone(), index);
            }
            for value in schema.universe() {
                let mine = canonical
                    .decompose(&schema, &value)
                    .expect("the canonical walk decomposes");
                let walked = converted
                    .decompose(&schema, &value)
                    .expect("the converted walk decomposes");
                let mut previous: Option<usize> = None;
                for (address, _) in &walked {
                    let at = positions[address];
                    assert!(
                        previous.is_none_or(|before| at > before),
                        "the walk follows the converted track"
                    );
                    previous = Some(at);
                }
                let mut sorted_mine = mine;
                let mut sorted_walked = walked;
                sorted_mine.sort_by(|left, right| left.0.cmp(&right.0));
                sorted_walked.sort_by(|left, right| left.0.cmp(&right.0));
                assert_eq!(
                    sorted_mine, sorted_walked,
                    "converting reorders the levels, never the reading"
                );
            }
        }
    }

    // Alignment is typing: composition requires a common order.
    let transfer = Schema::map(Schema::atom("left", 2), Schema::atom("right", 2));
    let canonical = Order::canonical(&transfer);
    let other = Order::map(vec![1, 0], Order::atom(vec![0, 1]));
    assert!(canonical.aligned(&canonical), "an order aligns with itself");
    assert!(!canonical.aligned(&other), "distinct orders do not align");
    assert_eq!(
        canonical.compose(&other),
        Err(PlanError::MisalignedOrders),
        "two operands without a common order do not compose"
    );
    assert_eq!(
        canonical.compose(&canonical),
        Ok(canonical.clone()),
        "a common order composes"
    );

    // The kingdoms: the conversion carries the predicted cost.
    let reference = Kingdom::new("reference", transfer.clone(), canonical.clone())
        .expect("the reference kingdom is typed");
    let neighbor =
        Kingdom::new("neighbor", transfer.clone(), other).expect("the neighbor kingdom is typed");
    let conversion = reference.convert(&neighbor).expect("the kingdoms convert");
    assert_eq!(
        conversion.crossing, 4,
        "the swap of two key blocks crosses four level pairs"
    );
    let identity = reference
        .convert(&reference)
        .expect("the identity converts");
    assert_eq!(identity.crossing, 0, "the identity conversion is free");
    let sets = Schema::set(Schema::atom("bits", 2));
    let foreign = Kingdom::new("sets", sets.clone(), Order::canonical(&sets))
        .expect("the set kingdom is typed");
    assert_eq!(
        reference.convert(&foreign),
        Err(PlanError::UnrelatedKingdoms),
        "unrelated schemas do not convert"
    );
}
