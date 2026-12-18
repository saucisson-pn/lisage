//! Charge preparation of the witness confrontation (M2-15, issue #27,
//! ADR-0107): the deterministic truth tables the containerized
//! witnesses (CUDD, Sylvan, OxiDD, libDDD) build their diagrams from,
//! and the standard stdin serialization every witness consumes - same
//! input, same diagram, same cross-check count. The measurement
//! lane of M2-16 (issue #28) reads these same generators: the
//! confrontation binary compiles the pool's classic BDD instance
//! from the table they build, so the lisage lane measures the same
//! input the witnesses receive. The pinned cross-check constants
//! are enforced in CI against the internal mini-BDD witness
//! ([`crate::witness_bdd`]), which shares no code with the kernel.

use crate::pnml::PnmlError;

/// Seed of the deterministic LCG of the `alea-lcg` charge: the
/// randomized charge stays reproducible by construction.
pub const SEED_LCG: u64 = 0x9E37_79B9_7F4A_7C15;
/// LCG multiplier (Knuth).
pub const LCG_MULTIPLIER: u64 = 6_364_136_223_846_793_005;
/// LCG increment.
pub const LCG_INCREMENT: u64 = 1_442_695_040_888_963_407;
/// Bit index of the drawn bit: the high bit of the `u64` LCG state,
/// one draw per table entry.
pub const LCG_HIGH_BIT_INDEX: u32 = 63;
/// Maximum number of variables of a truth-table charge (guard: the
/// table is `2^n` entries in memory; the heavy Erk charge sits at
/// 22).
pub const MAXIMUM_TRUTH_TABLE_VARIABLES: u32 = 24;
/// Maximum place count of a pnml-reach charge (guard: one `u64` mask
/// per transition, one bit per place).
pub const MAXIMUM_REACH_PLACES: usize = 64;
/// Values per line in the stdin serialization of a charge (the
/// witnesses read whitespace-separated tokens, the wrapping is
/// cosmetic).
pub(crate) const VALUES_PER_LINE_STDIN: usize = 64;

/// Charge of the confrontation (closed set, ADR-0006): what every
/// witness builds its diagram from. The `philosophers` and
/// `window` pilot charges of the original repository are not
/// re-carried: the rebuild confronts the external BDD libraries on
/// Boolean truth tables.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Charge {
    /// Deterministic LCG truth table, no input file (reproducible from
    /// [`SEED_LCG`]).
    AleaLcg,
    /// Real CNF load (DIMACS file): truth table of the CNF function.
    Cnf,
    /// Real Petri-net load (PNML file): truth table of the transition
    /// relation over `2p` variables.
    Pnml,
    /// Problem-level load (PNML file, M11-8, issue #167): the raw model
    /// on stdin, the reachable-state space as the cross-check constant.
    PnmlReach,
}

/// Cross-check of the symbolic lane against the explicit oracle: a
/// divergence is a protocol failure, never a reported number.
pub fn cross_check_symbolic_oracle(
    charge: &Charge,
    symbolic_states: u64,
    oracle_states: u64,
) -> Result<(), ChargeError> {
    if symbolic_states == oracle_states {
        Ok(())
    } else {
        Err(ChargeError::GuardViolated {
            charge: charge.label(),
            detail: format!(
                "symbolic lane counted {symbolic_states} reachable markings, the explicit oracle counts {oracle_states}"
            ),
        })
    }
}

/// Thread budget of the measured lane, parsed from its environment value:
/// a positive integer wins, anything else falls back to the default. In the
/// library so the binary edge and the tests share one pinned parse.
pub fn lane_threads_from(raw: Option<String>, default_budget: usize) -> usize {
    raw.and_then(|value| value.parse::<usize>().ok())
        .filter(|threads| *threads > 0)
        .unwrap_or(default_budget)
}

/// Wall-clock duration in milliseconds, as reported in the witness protocol
/// line. In the library so the binary edge and the tests share one pinned
/// conversion.
pub fn milliseconds(duration: std::time::Duration) -> f64 {
    duration.as_secs_f64() * 1000.0
}

impl Charge {
    /// Parses a charge name (the `dump-charge` binary edge); `None`
    /// if unknown.
    pub fn from_name(name: &str) -> Option<Charge> {
        match name {
            "alea-lcg" => Some(Charge::AleaLcg),
            "cnf" => Some(Charge::Cnf),
            "pnml" => Some(Charge::Pnml),
            "pnml-reach" => Some(Charge::PnmlReach),
            _ => None,
        }
    }

    /// Protocol label (the JSON protocol of the orchestrator and the
    /// README of a run).
    pub fn label(&self) -> &'static str {
        match self {
            Charge::AleaLcg => "alea-lcg",
            Charge::Cnf => "cnf",
            Charge::Pnml => "pnml",
            Charge::PnmlReach => "pnml-reach",
        }
    }

    /// Protocol variant of the charge: the problem-level lane reports
    /// `reach`, the construction-level lanes `bdd`.
    pub fn variant(&self) -> &'static str {
        match self {
            Charge::PnmlReach => "reach",
            Charge::AleaLcg | Charge::Cnf | Charge::Pnml => "bdd",
        }
    }
}

/// Typed error of the charge preparation. A wrapped typed cause
/// (the PNML reader error, or the filesystem error of an
/// unreadable charge file) is preserved in [`ChargeError::Wrapped`],
/// never flattened into a detail string.
#[derive(Debug)]
pub enum ChargeError {
    /// Malformed input (bad DIMACS or PNML content), no deeper cause.
    InvalidInput {
        /// The detail of the invalidity.
        detail: String,
    },
    /// A charge parameter outside its guard (for instance more than
    /// [`MAXIMUM_TRUTH_TABLE_VARIABLES`] truth-table variables).
    GuardViolated {
        /// The charge concerned.
        charge: &'static str,
        /// The detail of the violation.
        detail: String,
    },
    /// A wrapped typed cause: the PNML reader error or the filesystem
    /// error of an unreadable charge file, preserved for `source()`.
    Wrapped {
        /// The detail of the failure.
        detail: String,
        /// The preserved cause.
        source: Box<dyn std::error::Error + Send + Sync>,
    },
}

impl std::fmt::Display for ChargeError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ChargeError::InvalidInput { detail } => {
                write!(formatter, "invalid input: {detail}")
            }
            ChargeError::GuardViolated { charge, detail } => {
                write!(formatter, "guard violated for {charge}: {detail}")
            }
            ChargeError::Wrapped { detail, source } => {
                write!(formatter, "{detail}: {source}")
            }
        }
    }
}

impl std::error::Error for ChargeError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            ChargeError::InvalidInput { .. } | ChargeError::GuardViolated { .. } => None,
            ChargeError::Wrapped { source, .. } => Some(source.as_ref()),
        }
    }
}

impl From<PnmlError> for ChargeError {
    fn from(source: PnmlError) -> Self {
        ChargeError::Wrapped {
            detail: "malformed PNML charge".to_string(),
            source: Box::new(source),
        }
    }
}

pub use crate::charges::{
    load_cnf, load_pnml, load_pnml_network, load_pnml_reach, parse_cnf, reachable_count,
    serialize_charge, serialize_charge_stdin, table_cnf, table_lcg, table_relation,
};

#[cfg(test)]
mod tests {
    use super::lane_threads_from;

    /// The lane thread budget parse is pinned against mutants: a
    /// positive value wins, while zero, garbage and a missing value
    /// all fall back to the default budget.
    #[test]
    fn lane_threads_parse_pins_positive_and_fallback() {
        assert_eq!(lane_threads_from(Some("4".to_string()), 2), 4);
        assert_eq!(lane_threads_from(Some("0".to_string()), 2), 2);
        assert_eq!(lane_threads_from(Some("many".to_string()), 2), 2);
        assert_eq!(lane_threads_from(None, 2), 2);
    }
}
