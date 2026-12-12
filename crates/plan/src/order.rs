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

use lisage_lang::schema::{Compilation, Schema};
use lisage_lang::value::Label;

use crate::error::PlanError;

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

/// Whether a permutation is exact: the right length and every index
/// of the declared size exactly once.
fn permutation_is_exact(permutation: &[u32], size: usize) -> bool {
    permutation.len() == size && {
        let mut sorted = permutation.to_vec();
        sorted.sort_unstable();
        (0..size as u32).eq(sorted.iter().copied())
    }
}

/// The map order is typed when its permutation is exact and its value
/// order types against the value schema.
fn map_typed_against(
    permutation: &[u32],
    keys: &Schema,
    values: &Order,
    value_schema: &Schema,
) -> bool {
    permutation_is_exact(permutation, keys.universe().len()) && values.typed_against(value_schema)
}

/// The positions order is typed when its permutation covers the bound
/// plus the end marker and its element types against the element schema.
fn positions_typed_against(
    permutation: &[u32],
    bound: u32,
    element: &Order,
    element_schema: &Schema,
) -> bool {
    permutation_is_exact(permutation, bound as usize + 1) && element.typed_against(element_schema)
}

/// The tag order is typed when its permutation is exact and every
/// variant labels and types its declared schema.
fn tag_typed_against(
    permutation: &[u32],
    variants: &[(Label, Order)],
    declared_variants: &[(Label, Schema)],
) -> bool {
    permutation_is_exact(permutation, declared_variants.len())
        && variants.len() == declared_variants.len()
        && variants
            .iter()
            .zip(declared_variants)
            .all(|((label, order), (name, schema))| label == name && order.typed_against(schema))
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
        Order::Tag {
            permutation,
            variants,
        }
    }

    /// The declared order of a schema: the identity permutation
    /// everywhere - the canonical reading of M2-6.
    pub fn canonical(schema: &Schema) -> Order {
        match schema {
            Schema::Atom(domain) => Order::Atom {
                permutation: (0..domain.size()).collect(),
            },
            Schema::Set(element) => Order::Set {
                permutation: (0..element.universe().len() as u32).collect(),
            },
            Schema::Map(keys, values) => Order::Map {
                permutation: (0..keys.universe().len() as u32).collect(),
                values: Box::new(Order::canonical(values)),
            },
            Schema::Seq {
                bound,
                element,
                compilation,
            } => match compilation {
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
        match (self, schema) {
            (Order::Atom { permutation }, Schema::Atom(domain)) => {
                permutation_is_exact(permutation, domain.size() as usize)
            }
            (Order::Set { permutation }, Schema::Set(element)) => {
                permutation_is_exact(permutation, element.universe().len())
            }
            (
                Order::Map {
                    permutation,
                    values,
                },
                Schema::Map(keys, value_schema),
            ) => map_typed_against(permutation, keys, values, value_schema),
            (
                Order::Positions {
                    permutation,
                    element,
                },
                Schema::Seq {
                    bound,
                    element: element_schema,
                    compilation: Compilation::Positions,
                },
            ) => positions_typed_against(permutation, *bound, element, element_schema),
            (
                Order::Enumeration,
                Schema::Seq {
                    compilation: Compilation::Enumeration,
                    ..
                },
            ) => true,
            (
                Order::Tag {
                    permutation,
                    variants,
                },
                Schema::Tag(declared_variants),
            ) => tag_typed_against(permutation, variants, declared_variants),
            _ => false,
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
}
