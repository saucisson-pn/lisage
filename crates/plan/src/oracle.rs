//! The analytical profitability oracle (M2-10, issue #22, proposal
//! section 4): the first predictive model, deliberately coarse - the
//! expected cost of the representation against the concrete
//! alternative plus the value of the downstream queries (statement
//! C4). Every verdict computes in the open: the diagram cost is the
//! encoding cost times the domain times the expected density, the
//! alternative is the concrete chain minus its saturated
//! construction plus the downstream value. The falsifier is the bench
//! differential: if the measured harness (M2-15, issue #27)
//! contradicts a pinned verdict, the statement is falsified, never
//! weakened.

/// The scale of the expected density: parts per million.
pub const DENSITY_SCALE: u128 = 1_000_000;

/// The pinned profile of one decision: the domain size, the expected
/// density of the represented subset, the encoding cost per
/// represented state, the concrete costs of the alternatives, the
/// construction cost of the representation, and the downstream
/// queries with their value.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Profile {
    /// The size of the domain the decision ranges over.
    pub domain: u64,
    /// The expected density of the represented subset, in parts per
    /// million.
    pub density: u32,
    /// The encoding cost of one represented state.
    pub encoding_cost: u64,
    /// The concrete cost of each alternative encoding.
    pub concrete_costs: Vec<u64>,
    /// The construction cost of the representation, saturated at the
    /// concrete chain (never a negative alternative).
    pub construction_cost: u64,
    /// The number of downstream queries the decision feeds.
    pub downstream_queries: u64,
    /// The value of one downstream query.
    pub downstream_value: u64,
}

/// The verdict of the oracle on one profile: the two costs, computed
/// in the open, and the reading of the comparison.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Verdict {
    /// The representation wins: its expected diagram cost stays under
    /// the concrete alternative.
    Represent {
        /// The expected cost of the representation.
        diagram: u128,
        /// The cost of the concrete alternative, downstream value
        /// included.
        alternative: u128,
    },
    /// The concrete alternative wins: the representation never pays.
    Concrete {
        /// The expected cost of the representation.
        diagram: u128,
        /// The cost of the concrete alternative, downstream value
        /// included.
        alternative: u128,
    },
}

impl Verdict {
    /// The expected cost of the representation.
    pub fn diagram(&self) -> u128 {
        match self {
            Verdict::Represent { diagram, .. } | Verdict::Concrete { diagram, .. } => *diagram,
        }
    }

    /// The cost of the concrete alternative, downstream value
    /// included.
    pub fn alternative(&self) -> u128 {
        match self {
            Verdict::Represent { alternative, .. } | Verdict::Concrete { alternative, .. } => {
                *alternative
            }
        }
    }

    /// Whether the oracle advises a representation.
    pub fn represents(&self) -> bool {
        matches!(self, Verdict::Represent { .. })
    }
}

/// The verdict of the coarse model on one profile: profitable iff the
/// expected diagram cost stays strictly under the concrete
/// alternative. The arithmetic is integer, in the open, on u128.
pub fn profitable(profile: &Profile) -> Verdict {
    let diagram = profile.encoding_cost as u128 * profile.domain as u128 * profile.density as u128
        / DENSITY_SCALE;
    let concrete: u128 = profile
        .concrete_costs
        .iter()
        .map(|cost| *cost as u128)
        .sum();
    let alternative = concrete - (profile.construction_cost as u128).min(concrete)
        + profile.downstream_queries as u128 * profile.downstream_value as u128;
    if diagram < alternative {
        Verdict::Represent {
            diagram,
            alternative,
        }
    } else {
        Verdict::Concrete {
            diagram,
            alternative,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{DENSITY_SCALE, Profile, Verdict, profitable};

    #[test]
    fn test_the_oracle_pins_its_arithmetic() {
        let pinned = Profile {
            domain: 1_000_000,
            density: 250_000,
            encoding_cost: 4,
            concrete_costs: vec![10_000],
            construction_cost: 2_000,
            downstream_queries: 3,
            downstream_value: 1_000,
        };
        assert_eq!(
            DENSITY_SCALE, 1_000_000,
            "the density reads in parts per million"
        );
        // diagram = 4 x 1_000_000 x 250_000 / 1_000_000 = 1_000_000;
        // alternative = 10_000 - 2_000 + 3 x 1_000 = 11_000.
        assert_eq!(
            profitable(&pinned),
            Verdict::Concrete {
                diagram: 1_000_000,
                alternative: 11_000
            },
            "the coarse model computes in the open"
        );
    }

    #[test]
    fn test_the_construction_saturates_at_the_concrete_chain() {
        let pinned = Profile {
            domain: 16,
            density: 250_000,
            encoding_cost: 10,
            concrete_costs: vec![16],
            construction_cost: 160,
            downstream_queries: 0,
            downstream_value: 0,
        };
        assert_eq!(
            profitable(&pinned),
            Verdict::Concrete {
                diagram: 40,
                alternative: 0
            },
            "the construction saturates: the alternative never goes negative"
        );
    }

    #[test]
    fn test_the_downstream_value_decides() {
        let mut pinned = Profile {
            domain: 1_024,
            density: 500_000,
            encoding_cost: 10,
            concrete_costs: vec![1_024; 3],
            construction_cost: 40,
            downstream_queries: 0,
            downstream_value: 0,
        };
        assert!(
            !profitable(&pinned).represents(),
            "without queries the concrete chain wins"
        );
        pinned.downstream_queries = 64;
        pinned.downstream_value = 1_000;
        let verdict = profitable(&pinned);
        assert!(
            verdict.represents(),
            "the queries amortize the construction"
        );
        assert_eq!(verdict.diagram(), 5_120, "the diagram cost pins");
        assert_eq!(verdict.alternative(), 67_032, "the downstream value pins");
    }
}
