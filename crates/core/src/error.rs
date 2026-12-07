//! Boundary error of lisage-core (M2-2, issue #14): the pool surfaces
//! its typed `PoolError`, cause preserved. Milestone variants land
//! with the implementation that can produce them: the saturation
//! kernels of M2-8 (issue #20) surface their safety bound as
//! [`CoreError::NonTermination`]; they are not pre-added (ADR-0103,
//! decision 6: asserts stay inside core/algebra where invariants hold
//! by construction, `Result` crosses toward lang).

use crate::interface::PoolError;

/// Error crossing the lisage-core boundary: a pool failure, cause
/// preserved; a saturated kernel that exceeded its safety bound.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum CoreError {
    /// The pool rejected the request: unknown identifiers.
    Pool(PoolError),
    /// A saturation kernel fired past its safety bound: statement T2
    /// bounds the closure of a bounded schema, so the bound only
    /// catches a regression (a step that keeps minting fertile
    /// rounds would spin forever).
    NonTermination { bound: u32 },
}

impl std::fmt::Display for CoreError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter) -> std::fmt::Result {
        match self {
            CoreError::Pool(cause) => write!(formatter, "core pool error: {cause}"),
            CoreError::NonTermination { bound } => {
                write!(
                    formatter,
                    "core did not terminate within {bound} iterations"
                )
            }
        }
    }
}

impl std::error::Error for CoreError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            CoreError::Pool(cause) => Some(cause),
            CoreError::NonTermination { .. } => None,
        }
    }
}

impl From<PoolError> for CoreError {
    fn from(cause: PoolError) -> Self {
        CoreError::Pool(cause)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    use crate::interface::{Anchor, ControllerId, Handle, NodeId};
    use std::error::Error as _;

    #[test]
    fn pool_errors_wrap_with_their_cause() {
        let error = CoreError::from(PoolError::UnknownNode(NodeId(9)));
        assert_eq!(
            error.to_string(),
            "core pool error: unknown node: NodeId(9)"
        );
        let source = error.source().expect("the cause is preserved");
        assert_eq!(source.to_string(), "unknown node: NodeId(9)");
    }

    #[test]
    fn handles_flow_through_the_same_cause() {
        let handle = Handle {
            controller: ControllerId(0),
            anchor: Anchor(0),
            node: NodeId(4),
        };
        let error = CoreError::from(PoolError::UnknownHandle(handle));
        assert!(error.to_string().contains("unknown handle"));
        assert!(error.source().is_some());
    }

    #[test]
    fn non_termination_names_its_bound_without_a_cause() {
        let error = CoreError::NonTermination { bound: 1_000 };
        assert_eq!(
            error.to_string(),
            "core did not terminate within 1000 iterations"
        );
        assert!(error.source().is_none(), "the bound carries no cause");
    }
}
