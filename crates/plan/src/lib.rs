//! lisage-plan: level 2 - the representation plan (M2-10, issue
//! #22). The orders are first-class values typed against the
//! reference schemas of lisage-lang: alignment is typing, the
//! conversions between orders are predicted before they are paid,
//! the level tracks carry their tree shapes (the order view of the
//! reader, M2-9), the controller kingdoms name the typed contracts
//! whose conversions the plan predicts, and the analytical
//! profitability oracle reads the first predictive model (statement
//! C4). The planner consumes this contract downstream; the physical
//! conversion at the pool is the M2-11 work (issue #23). This crate
//! predicts, it never touches a diagram.

pub mod error;
pub mod kingdom;
pub mod order;
pub mod oracle;
pub mod vtree;

pub use error::PlanError;

/// The crate name, pinned so the skeleton test asserts crate behavior.
pub fn crate_name() -> &'static str {
    "lisage-plan"
}

#[cfg(test)]
mod tests {
    use super::crate_name;

    #[test]
    fn pins_crate_name() {
        assert_eq!(crate_name(), "lisage-plan");
    }
}
