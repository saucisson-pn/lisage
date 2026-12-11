//! Level 1 values: bounded atoms, sets, maps, sequences, tagged unions
//! - the bounded instance of the reference (specification section 1).
//!
//! The end marker is the terminal of the sequence unfolding: a
//! required key, never an absorbable default (M2-6, issue #18).

use std::collections::{BTreeMap, BTreeSet};

/// Bounded atom of a declared finite domain: a distinct type, per the
/// repository style (domain primitives never travel as raw integers).
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub struct Atom(pub u64);

/// Label of a `Tag` variant: the explicit discriminator of the union,
/// declared once in the schema and carried by the values (the
/// discriminant is the level's reading, statement C2).
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub struct Label(pub &'static str);

/// Value of the reference language (type algebra, bounded instance).
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub enum Value {
    /// Bounded atom of a declared domain.
    Atom(Atom),
    /// Finite set of values.
    Set(BTreeSet<Value>),
    /// Finite map of values.
    Map(BTreeMap<Value, Value>),
    /// Finite sequence of values, its length bounded by the `Seq`
    /// schema that reads it.
    Seq(Vec<Value>),
    /// Tagged value of a discriminated union: the label is the
    /// discriminant, the payload reads under the variant's schema.
    Tag(Label, Box<Value>),
    /// The end marker of a sequence unfolding: the terminal of the
    /// list constructor, a required key that no default ever absorbs.
    End,
}
