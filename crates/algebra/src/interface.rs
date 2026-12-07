//! Core interface (M2-2, issue #14): the contract seen by `algebra` from the
//! `core` pool - blind canonical storage, forms and handles. The
//! `Send`/`Sync` bounds are frozen from here on (ADR-0103, draft).
//!
//! Re-carried from the original repository (adr-0100, issue #6), adapted
//! to this workspace: the contract lives in `lisage-algebra`,
//! `lisage-core` implements the `Pool` port (arena at M2-5) and re-exports
//! these types.

use std::collections::BTreeMap;

/// Node identifier in the pool, in creation order, never moved
/// (ADR-0103, decision 2).
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub struct NodeId(pub u32);

/// Anchor: absolute position of the root (absolute encoding at this
/// grain).
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub struct Anchor(pub u32);

/// Nominal controller identity (proposal section 1.2): several
/// controllers coexist in the same pool; the computed `Fingerprint`
/// carries their reading configuration (issue #412 hazard).
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub struct ControllerId(pub u64);

/// Decomposition level: a key of the swept universe, ordered.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub struct Level(pub u32);

/// Handle = (controller, anchor, node): canonicity migrates from the
/// node to the handle (specification section 2.4.3, statement C1).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct Handle {
    /// Owning controller (nominal identity).
    pub controller: ControllerId,
    /// Absolute position of the root.
    pub anchor: Anchor,
    /// Interned node.
    pub node: NodeId,
}

/// Form of a node: terminal with payload, or node with explicit arcs.
/// The default edge is stored like the others (R-absorb makes it
/// implicit later); no edge term ever enters the form: the channel term
/// lives on the incoming edge, carried by the caller (ADR-0103, the
/// pool stays blind).
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum Form<Key, Payload> {
    /// Terminal carrying its payload.
    Terminal(Payload),
    /// Explicit node: one arc per stored key.
    Node {
        /// Level of the node.
        level: Level,
        /// Arcs by key, ordered.
        arcs: BTreeMap<Key, NodeId>,
    },
}

/// Typed error of the pool port: unknown identifiers, cause preserved
/// (ADR-0103, decision 6).
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum PoolError {
    /// The node identifier is not interned in this pool.
    UnknownNode(NodeId),
    /// The handle is not canonical in this pool.
    UnknownHandle(Handle),
}

impl std::fmt::Display for PoolError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter) -> std::fmt::Result {
        match self {
            PoolError::UnknownNode(node) => {
                write!(formatter, "unknown node: {node:?}")
            }
            PoolError::UnknownHandle(handle) => {
                write!(formatter, "unknown handle: {handle:?}")
            }
        }
    }
}

impl std::error::Error for PoolError {}

#[cfg(test)]
mod error_impl_tests {
    use super::*;

    #[test]
    fn pool_error_display_names_the_cause() {
        assert_eq!(
            PoolError::UnknownNode(NodeId(3)).to_string(),
            "unknown node: NodeId(3)"
        );
        let handle = Handle {
            controller: ControllerId(0),
            anchor: Anchor(0),
            node: NodeId(3),
        };
        assert_eq!(
            PoolError::UnknownHandle(handle).to_string(),
            concat!(
                "unknown handle: Handle { controller: ControllerId(0), ",
                "anchor: Anchor(0), node: NodeId(3) }"
            )
        );
    }

    #[test]
    fn pool_error_source_is_none() {
        let error = PoolError::UnknownNode(NodeId(3));
        assert!(std::error::Error::source(&error).is_none());
    }
}
