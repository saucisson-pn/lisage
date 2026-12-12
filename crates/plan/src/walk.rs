//! The level track of an order: the addresses of its levels in the
//! order's layout, laid out by the order's block permutation.

use lisage_lang::schema::Schema;
use lisage_lang::value::Label;

use crate::error::PlanError;
use crate::order::{Address, Order};
use lisage_lang::schema::Compilation;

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
