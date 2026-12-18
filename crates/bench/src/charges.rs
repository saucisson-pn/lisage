//! Charge tables, parsing, loading and stdin serialization of the
//! witness confrontation (M2-15, issue #27, ADR-0107): the
//! deterministic LCG table, the DIMACS CNF parser, the truth tables,
//! and the standard stdin serialization every containerized witness
//! consumes. Split out of [`crate::confrontation`] so the tier-1
//! mutation shards stay balanced (ADR-0112): the mutant list of one
//! file no longer concentrates in a single CI shard.

use crate::confrontation::{
    Charge, ChargeError, LCG_HIGH_BIT_INDEX, LCG_INCREMENT, LCG_MULTIPLIER, MAXIMUM_REACH_PLACES,
    MAXIMUM_TRUTH_TABLE_VARIABLES, SEED_LCG, VALUES_PER_LINE_STDIN,
};
use crate::pnml::{NetworkPetri, NodeId, PnmlDocument};

/// Guard of the truth-table charges: the variable count must lie in
/// `1..=MAXIMUM_TRUTH_TABLE_VARIABLES`. Kept in the library so the binary
/// edge and the tests share one pinned check.
pub fn check_variable_count(
    charge: &crate::confrontation::Charge,
    number_variables: u32,
) -> Result<u32, crate::confrontation::ChargeError> {
    if number_variables == 0 || number_variables > MAXIMUM_TRUTH_TABLE_VARIABLES {
        return Err(crate::confrontation::ChargeError::GuardViolated {
            charge: charge.label(),
            detail: format!(
                "variable count {number_variables} outside 1..={MAXIMUM_TRUTH_TABLE_VARIABLES}"
            ),
        });
    }
    Ok(number_variables)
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

/// Pre/post masks of every transition of the net (bit i = place i).
fn transition_masks(network: &NetworkPetri) -> Result<Vec<(u64, u64)>, ChargeError> {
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
    Ok(masks)
}

/// Reads a PNML file into the parsed net.
pub fn load_pnml_network(path: &str) -> Result<NetworkPetri, ChargeError> {
    let content = std::fs::read_to_string(path).map_err(|error| ChargeError::Wrapped {
        detail: format!("PNML file {path} unreadable"),
        source: Box::new(error),
    })?;
    Ok(NetworkPetri::from_pnml(&PnmlDocument(content))?)
}

/// Reachable markings of a bounded P/T net (unit arc weights), by
/// explicit breadth-first enumeration: a marking is the token count
/// of every place, the reference of the problem-level lane (M11-8,
/// issue #167). Returns the number of reachable markings - the
/// semantic cross-check constant of the lane, pinned in CI.
pub fn reachable_count(network: &NetworkPetri) -> Result<u64, ChargeError> {
    let places = network.place_count();
    if places == 0 {
        return Err(ChargeError::InvalidInput {
            detail: "PNML net without places".to_string(),
        });
    }
    if places > MAXIMUM_REACH_PLACES {
        return Err(ChargeError::GuardViolated {
            charge: Charge::PnmlReach.label(),
            detail: format!(
                "p must stay <= {MAXIMUM_REACH_PLACES} for the marking enumeration (p={places})"
            ),
        });
    }
    let masks = transition_masks(network)?;
    let initial: Vec<u64> = network
        .places
        .iter()
        .map(|place| place.initial_marking)
        .collect();
    let mut reached: std::collections::HashSet<Vec<u64>> = std::collections::HashSet::new();
    let mut frontier: Vec<Vec<u64>> = vec![initial.clone()];
    reached.insert(initial);
    while let Some(current) = frontier.pop() {
        for (pre, post) in &masks {
            let enabled = (0..places).all(|index| current[index] >= (pre >> index) & 1);
            if !enabled {
                continue;
            }
            let mut next = current.clone();
            for (index, cell) in next.iter_mut().enumerate() {
                if (pre >> index) & 1 == 1 {
                    *cell -= 1;
                }
                if (post >> index) & 1 == 1 {
                    *cell += 1;
                }
            }
            if reached.insert(next.clone()) {
                frontier.push(next);
            }
        }
    }
    Ok(reached.len() as u64)
}

/// Reads a PNML file and computes its reachable-state count (the
/// problem-level charge's cross-check constant).
pub fn load_pnml_reach(path: &str) -> Result<u64, ChargeError> {
    let network = load_pnml_network(path)?;
    reachable_count(&network)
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
        // The problem-level lane feeds the raw model: every tool reads
        // the same PNML bytes and solves reachability in its own paradigm.
        Charge::PnmlReach => {
            Ok(
                std::fs::read_to_string(argument).map_err(|error| ChargeError::Wrapped {
                    detail: format!("PNML file {argument} unreadable"),
                    source: Box::new(error),
                })?,
            )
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
