//! Level 1 values: bounded atoms, sets and maps - the bounded instance
//! of the reference (specification section 1). `Seq`/`Tag` and the
//! reference schemas arrive at M2-6 (issue #18).

use std::collections::{BTreeMap, BTreeSet};

/// Bounded atom of a declared finite domain: a distinct type, per the
/// repository style (domain primitives never travel as raw integers).
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub struct Atom(pub u64);

/// Value of the reference language (type algebra, bounded instance).
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub enum Value {
    /// Bounded atom of a declared domain.
    Atom(Atom),
    /// Finite set of values.
    Set(BTreeSet<Value>),
    /// Finite map of values.
    Map(BTreeMap<Value, Value>),
}
