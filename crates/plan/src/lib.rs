//! lisage-plan: orders, conversions, the profitability oracle.

pub mod error;
pub mod kingdom;
pub mod order;
pub mod walk;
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
