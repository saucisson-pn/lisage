//! Typed error of the plan boundary (M2-10, issue #22): the plan
//! predicts, it never panics on data - its operations fail typed at
//! the boundary, the cause named in the variant (the lang doctrine,
//! ADR-0103 decision 6).

use std::error::Error;
use std::fmt;

/// Error of the plan operations.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum PlanError {
    /// The order does not read through the schema it is typed
    /// against: no track, no walk, no conversion exists for it.
    UntypedOrder,
    /// The value does not belong to the schema the order reads
    /// through: it carries no decomposition under this contract.
    UntypedValue,
    /// Two operands without a common order do not compose: alignment
    /// is typing, the composition fails typed instead.
    MisalignedOrders,
    /// Conversions stay inside one schema: the kingdoms are
    /// unrelated, no crossing is predicted for them.
    UnrelatedKingdoms,
}

impl fmt::Display for PlanError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            PlanError::UntypedOrder => {
                write!(f, "the order does not read through the schema")
            }
            PlanError::UntypedValue => {
                write!(f, "the value does not belong to the schema")
            }
            PlanError::MisalignedOrders => {
                write!(f, "two operands without a common order do not compose")
            }
            PlanError::UnrelatedKingdoms => {
                write!(f, "conversions stay inside one schema")
            }
        }
    }
}

impl Error for PlanError {}

#[cfg(test)]
mod tests {
    use super::PlanError;

    #[test]
    fn test_plan_error_names_its_cause() {
        assert_eq!(
            PlanError::UntypedOrder.to_string(),
            "the order does not read through the schema"
        );
        let error: &dyn std::error::Error = &PlanError::MisalignedOrders;
        assert_eq!(
            error.to_string(),
            "two operands without a common order do not compose"
        );
    }
}
