//! Charge preparation of the witness confrontation (M2-15, issue #27,
//! ADR-0107): the deterministic truth tables the containerized
//! witnesses (CUDD, Sylvan, OxiDD, libDDD) build their diagrams from,
//! and the standard stdin serialization every witness consumes - same
//! input, same diagram, same cross-check count. The lisage
//! measurement lane lands with M2-16 (issue #28): this module
//! prepares the charges only, carries no measurement, and the pinned
//! cross-check constants are enforced in CI against the internal
//! mini-BDD witness ([`crate::witness_bdd`]), which shares no code
//! with the kernel.

use crate::pnml::{NetworkPetri, NodeId, PnmlDocument, PnmlError};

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
/// Values per line in the stdin serialization of a charge (the
/// witnesses read whitespace-separated tokens, the wrapping is
/// cosmetic).
const VALUES_PER_LINE_STDIN: usize = 64;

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
}

impl Charge {
    /// Parses a charge name (the `dump-charge` binary edge); `None`
    /// if unknown.
    pub fn from_name(name: &str) -> Option<Charge> {
        match name {
            "alea-lcg" => Some(Charge::AleaLcg),
            "cnf" => Some(Charge::Cnf),
            "pnml" => Some(Charge::Pnml),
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

/// Generates the deterministic LCG truth table over `n` variables
/// (high bit of the state, one draw per entry, bit l of the index =
/// variable l). Public: the orchestrator regenerates the same table
/// from the same constants.
pub fn table_lcg(number_variables: u32) -> Vec<bool> {
    let mut state = SEED_LCG;
    (0..(1usize << number_variables))
        .map(|_| {
            state = state
                .wrapping_mul(LCG_MULTIPLIER)
                .wrapping_add(LCG_INCREMENT);
            (state >> LCG_HIGH_BIT_INDEX) == 1
        })
        .collect()
}

/// Parses a DIMACS CNF document: comment lines `c ...`, problem line
/// `p cnf <n> <m>`, then the clauses as integer literals terminated by
/// `0` (a clause may span several lines). Returns the number of
/// variables and the clauses.
pub fn parse_cnf(content: &str) -> Result<(u32, Vec<Vec<i64>>), ChargeError> {
    let mut number_variables: Option<u32> = None;
    let mut clauses: Vec<Vec<i64>> = Vec::new();
    let mut clause_current: Vec<i64> = Vec::new();
    for line in content.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('c') || line.starts_with('%') {
            continue;
        }
        if let Some(rest) = line.strip_prefix('p') {
            let mut parts = rest.split_whitespace();
            let format = parts.next();
            let declared = parts.next();
            if format != Some("cnf") || declared.is_none() {
                return Err(ChargeError::InvalidInput {
                    detail: format!("malformed DIMACS problem line: {line}"),
                });
            }
            let count = declared
                .expect("checked above")
                .parse::<u32>()
                .map_err(|_| ChargeError::InvalidInput {
                    detail: format!("unreadable variable count: {line}"),
                })?;
            number_variables = Some(count);
            continue;
        }
        for token in line.split_whitespace() {
            let literal: i64 = token.parse().map_err(|_| ChargeError::InvalidInput {
                detail: format!("unreadable literal: {token}"),
            })?;
            if literal == 0 {
                clauses.push(std::mem::take(&mut clause_current));
            } else {
                clause_current.push(literal);
            }
        }
    }
    if !clause_current.is_empty() {
        return Err(ChargeError::InvalidInput {
            detail: "DIMACS clause not terminated by 0".to_string(),
        });
    }
    let number_variables = number_variables.ok_or_else(|| ChargeError::InvalidInput {
        detail: "missing DIMACS problem line `p cnf <n> <m>`".to_string(),
    })?;
    Ok((number_variables, clauses))
}

/// Truth table of a CNF function over `n` variables (bit l of the
/// index = variable l, variable 0 at the root, the convention of the
/// mini-BDD witness). Satisfying when every clause has a true
/// literal.
pub fn table_cnf(number_variables: u32, clauses: &[Vec<i64>]) -> Vec<bool> {
    (0..(1usize << number_variables))
        .map(|index| {
            clauses.iter().all(|clause| {
                clause.iter().any(|&literal| {
                    let variable = (literal.unsigned_abs() - 1) as usize;
                    let bit = (index >> variable) & 1 == 1;
                    if literal > 0 { bit } else { !bit }
                })
            })
        })
        .collect()
}

/// Truth table of the transition relation of a P/T net (1-safe
/// models, unit arc weights) over `2p` variables: bits `0..p` =
/// current marking `x`, bits `p..2p` = next marking `x'`.
/// `T(x,x')` holds when a transition is enabled at `x` and `x'` is
/// its reached marking:
/// `T(x,x') = OR_t [ enabled(t,x) AND x' == (x AND NOT pre(t)) OR
/// post(t) ]` with `enabled(t,x) = AND_{place in pre(t)} x_place`.
pub fn table_relation(network: &NetworkPetri) -> Result<(u32, Vec<bool>), ChargeError> {
    let places = network.place_count();
    if places == 0 {
        return Err(ChargeError::InvalidInput {
            detail: "PNML net without places".to_string(),
        });
    }
    let number_variables = 2 * places as u32;
    if number_variables > MAXIMUM_TRUTH_TABLE_VARIABLES {
        return Err(ChargeError::GuardViolated {
            charge: Charge::Pnml.label(),
            detail: format!("2p must stay <= {MAXIMUM_TRUTH_TABLE_VARIABLES} (p={places})"),
        });
    }
    // Pre/post masks of each transition (bit i = place i).
    let mut masks: Vec<(u64, u64)> = Vec::with_capacity(network.transition_count());
    for transition in &network.transitions {
        let mut pre: u64 = 0;
        let mut post: u64 = 0;
        for arc in &network.arcs {
            let (identifier, target) = match (&arc.source, &arc.target) {
                (NodeId::Place(identifier), NodeId::Transition(target)) => (identifier, target),
                (NodeId::Transition(target), NodeId::Place(identifier)) => (identifier, target),
                _ => continue,
            };
            if target != &transition.identifier {
                continue;
            }
            let Some(index) = network.place_index(identifier) else {
                return Err(ChargeError::InvalidInput {
                    detail: format!("arc on unknown place {}", identifier.0),
                });
            };
            match (&arc.source, &arc.target) {
                (NodeId::Place(_), NodeId::Transition(_)) => pre |= 1 << index,
                _ => post |= 1 << index,
            }
        }
        masks.push((pre, post));
    }
    let places_mask = (1u64 << places) - 1;
    let table: Vec<bool> = (0..(1usize << number_variables))
        .map(|index| {
            let current = (index as u64) & places_mask;
            let next = (index as u64) >> places;
            masks
                .iter()
                .any(|(pre, post)| (current & pre) == *pre && next == ((current & !pre) | post))
        })
        .collect();
    Ok((number_variables, table))
}

/// Serializes a charge as a truth table in the standard stdin
/// protocol of the containerized witnesses: first line `n`, then the
/// `2^n` values `0`/`1`, [`VALUES_PER_LINE_STDIN`] per line. Every
/// witness consumes these exact bytes.
///
/// # Panics
///
/// Panics when the table does not carry exactly `2^n` values (an
/// internal invariant, never a user input).
pub fn serialize_charge_stdin(number_variables: u32, table: &[bool]) -> String {
    assert_eq!(
        table.len(),
        1usize << number_variables,
        "truth table size mismatch"
    );
    let mut output = format!("{number_variables}\n");
    for (index, value) in table.iter().enumerate() {
        if index > 0 {
            output.push(if index % VALUES_PER_LINE_STDIN == 0 {
                '\n'
            } else {
                ' '
            });
        }
        output.push(if *value { '1' } else { '0' });
    }
    output.push('\n');
    output
}

/// Reads a CNF charge file into its truth table (the versioned model
/// files live under `crates/bench/models/`).
pub fn load_cnf(path: &str) -> Result<(u32, Vec<bool>), ChargeError> {
    let content = std::fs::read_to_string(path).map_err(|error| ChargeError::Wrapped {
        detail: format!("CNF file {path} unreadable"),
        source: Box::new(error),
    })?;
    let (number_variables, clauses) = parse_cnf(&content)?;
    if number_variables == 0 || number_variables > MAXIMUM_TRUTH_TABLE_VARIABLES {
        return Err(ChargeError::GuardViolated {
            charge: Charge::Cnf.label(),
            detail: format!("n must be in 1..={MAXIMUM_TRUTH_TABLE_VARIABLES}"),
        });
    }
    let max_literal = clauses
        .iter()
        .flatten()
        .map(|literal| literal.unsigned_abs())
        .max()
        .unwrap_or(0);
    if max_literal > u64::from(number_variables) {
        return Err(ChargeError::InvalidInput {
            detail: format!("literal on variable {max_literal} > n={number_variables}"),
        });
    }
    Ok((number_variables, table_cnf(number_variables, &clauses)))
}

/// Reads a PNML charge file into the truth table of its transition
/// relation.
pub fn load_pnml(path: &str) -> Result<(u32, Vec<bool>), ChargeError> {
    let content = std::fs::read_to_string(path).map_err(|error| ChargeError::Wrapped {
        detail: format!("PNML file {path} unreadable"),
        source: Box::new(error),
    })?;
    let network = NetworkPetri::from_pnml(&PnmlDocument(content))?;
    table_relation(&network)
}

/// Serializes the charge `charge` in the standard stdin protocol: for
/// `cnf` and `pnml` the argument is the input file path, for
/// `alea-lcg` it is the number of variables. The orchestrator feeds
/// every containerized witness the returned bytes.
pub fn serialize_charge(charge: &Charge, argument: &str) -> Result<String, ChargeError> {
    match charge {
        Charge::Cnf => {
            let (number_variables, table) = load_cnf(argument)?;
            Ok(serialize_charge_stdin(number_variables, &table))
        }
        Charge::Pnml => {
            let (number_variables, table) = load_pnml(argument)?;
            Ok(serialize_charge_stdin(number_variables, &table))
        }
        Charge::AleaLcg => {
            let number_variables =
                argument
                    .parse::<u32>()
                    .map_err(|_| ChargeError::GuardViolated {
                        charge: Charge::AleaLcg.label(),
                        detail: format!("unreadable n: {argument}"),
                    })?;
            if number_variables == 0 || number_variables > MAXIMUM_TRUTH_TABLE_VARIABLES {
                return Err(ChargeError::GuardViolated {
                    charge: Charge::AleaLcg.label(),
                    detail: format!("n must be in 1..={MAXIMUM_TRUTH_TABLE_VARIABLES}"),
                });
            }
            let table = table_lcg(number_variables);
            Ok(serialize_charge_stdin(number_variables, &table))
        }
    }
}
