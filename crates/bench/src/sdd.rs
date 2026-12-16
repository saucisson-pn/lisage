//! Sentential installation through the vtree (M2-16, issue #28,
//! statement C6): the completeness test of the framework - sentential
//! SDDs install over the pool as a tower of local diagrams, one local
//! anchor per vtree node in the same pool, without any ad hoc
//! extension of the kernel. The vtree (re-exported from
//! `lisage-algebra`) is the structured order: every variable of the
//! left subtree precedes every variable of the right subtree; the
//! tower is the instance pattern of the proposal - the unique table
//! keys on (controller, anchor, form), so a local diagram is canonical
//! within its anchor and the C1 hash-consing stays modular across the
//! tower.
//!
//! The corpus encoding is the map schema of the attributed
//! transductions (M2-7, issue #19): one presence level and one value
//! level per variable, the couple (2v, 2v + 1) of the variable ordinal
//! v, a shared value universe derived from the corpus. The corpus
//! words are total assignments indexed by the variable ordinal. A
//! local diagram is the trie of the projected words over the
//! subtree's variables, hash-consed by the pool; its cardinality is
//! the counting fold over its local axis.
//!
//! Re-carried from the original repository (its SDD installation):
//! the claim carried is the installation itself - the tower assembles
//! schema, anchors, hash-consing and fold around the blind pool - not
//! the prime normalization of the literal SDD algebra; that reading
//! stays with the sentential chapters of the specification and is not
//! carried over here.

use std::collections::{BTreeMap, BTreeSet};

use lisage_core::arena::Arena;
use lisage_core::interface::{
    Anchor, ArcRun, Controller, ControllerId, Fingerprint, Form, KeyAlgebra, Level, NodeId, Pool,
};
use lisage_core::observer::NoOperationObserver;
use lisage_core::transduction::{MapAxis, MapKeyAxis, count};
use lisage_core::vtree::{ErrorVtree, Vtree};

/// Nominal identity of the sentential reading: data of the pool
/// instance, never the computed fingerprint.
pub const CONTROLLER_ID_SDD: ControllerId = ControllerId(0x5344_4444);

/// Couple stride of the presence/value schema: the variable of
/// ordinal v lives at the levels 2v (presence) and 2v + 1 (value).
const COUPLE_STRIDE: u32 = 2;

/// Absent spelling of a presence level (the zero key).
const ABSENT: u8 = 0;
/// Present spelling of a presence level (the one key).
const PRESENT: u8 = 1;

/// Typed error of the sentential installation (causes preserved).
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum ErrorSdd {
    /// Invalid vtree (duplicated variable).
    Vtree(ErrorVtree),
    /// The vtree holds more variables than the couple addressing
    /// serves: the levels are 2v and 2v + 1.
    TooManyVariables {
        /// The offending count.
        number: usize,
    },
    /// A variable of the vtree sits outside the range the corpus
    /// addresses: the variables must be exactly 0..n - 1.
    VariableOutOfRange {
        /// The offending variable.
        variable: u64,
        /// The number of variables of the vtree.
        number_variables: u32,
    },
    /// A corpus word does not cover the vtree: its length differs.
    WordLength {
        /// The length the vtree addresses.
        expected: usize,
        /// The length found.
        got: usize,
    },
    /// A corpus value sits beyond the u8 key domain of the schema.
    ValueBeyondKey {
        /// The offending value.
        value: u64,
    },
}

impl std::fmt::Display for ErrorSdd {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ErrorSdd::Vtree(error) => write!(formatter, "invalid vtree: {error}"),
            ErrorSdd::TooManyVariables { number } => write!(
                formatter,
                "the vtree holds {number} variables, beyond the couple addressing"
            ),
            ErrorSdd::VariableOutOfRange {
                variable,
                number_variables,
            } => write!(
                formatter,
                "variable {variable} outside the range 0..{number_variables} of the corpus"
            ),
            ErrorSdd::WordLength { expected, got } => write!(
                formatter,
                "a corpus word covers {got} variables, the vtree wants {expected}"
            ),
            ErrorSdd::ValueBeyondKey { value } => {
                write!(
                    formatter,
                    "the corpus value {value} sits beyond the u8 key domain"
                )
            }
        }
    }
}

impl std::error::Error for ErrorSdd {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            ErrorSdd::Vtree(error) => Some(error),
            _ => None,
        }
    }
}

impl From<ErrorVtree> for ErrorSdd {
    fn from(error: ErrorVtree) -> Self {
        ErrorSdd::Vtree(error)
    }
}

/// Key algebra of the sentential schema: the presence levels hold the
/// two edge spellings (absent 0, present 1), the value levels the
/// shared value universe in its declared order, the couple (2v,
/// 2v + 1) per variable ordinal v. The designated default of a
/// presence level is the absent edge, the designated default of a
/// value level the first declared value.
#[derive(Clone)]
pub struct SddKeys {
    /// Shared value universe, canonical order.
    values: Vec<u8>,
    /// Number of variables of the corpus.
    number_variables: u32,
}

impl SddKeys {
    /// Shared value universe of the corpus.
    pub fn values(&self) -> &[u8] {
        &self.values
    }
}

impl KeyAlgebra for SddKeys {
    type Key = u8;

    fn normal_form(&self, key: &u8) -> u8 {
        *key
    }

    fn cardinality(&self, level: Level) -> u64 {
        if level.0.is_multiple_of(COUPLE_STRIDE) {
            u64::from(COUPLE_STRIDE)
        } else {
            self.values.len() as u64
        }
    }

    fn default(&self, level: Level) -> u8 {
        if level.0.is_multiple_of(COUPLE_STRIDE) {
            ABSENT
        } else {
            self.values[0]
        }
    }

    fn rank(&self, level: Level, key: &u8) -> Option<u64> {
        if level.0.is_multiple_of(COUPLE_STRIDE) {
            match *key {
                ABSENT | PRESENT => Some(u64::from(*key)),
                _ => None,
            }
        } else {
            self.values
                .iter()
                .position(|value| value == key)
                .map(|index| index as u64)
        }
    }

    fn unrank(&self, level: Level, rank: u64) -> Option<u8> {
        if level.0.is_multiple_of(COUPLE_STRIDE) {
            (rank < u64::from(COUPLE_STRIDE)).then_some(rank as u8)
        } else {
            self.values.get(usize::try_from(rank).ok()?).copied()
        }
    }

    fn sweep_levels(&self) -> u32 {
        COUPLE_STRIDE * self.number_variables
    }
}

/// Reading controller of the sentential installation: the
/// conventional corpus reading of M2-7 over the sentential keys -
/// R-transparent and R-default active, no designated group, no
/// generalized absorption (the ZDD instance of M2-16, issue #28,
/// exercises that profile).
#[derive(Clone)]
pub struct SddReading {
    /// Key algebra of the sentential schema.
    keys: SddKeys,
}

impl SddReading {
    /// Controller over the sentential keys.
    pub fn new(keys: SddKeys) -> Self {
        SddReading { keys }
    }
}

impl Controller for SddReading {
    type Key = u8;
    type Payload = bool;
    type Argument = ();
    type Keys = SddKeys;

    fn fingerprint(&self) -> Fingerprint {
        // The designation axis codes the corpus's own default: the
        // first declared value of the shared universe.
        let collapse_active = true;
        let default_active = true;
        let generalized_absorption = false;
        Fingerprint::compose(
            collapse_active,
            default_active,
            generalized_absorption,
            None,
            u64::from(self.keys.values[0]),
            None,
        )
    }

    fn keys(&self) -> &SddKeys {
        &self.keys
    }

    fn default_payload(&self) -> bool {
        false
    }

    fn collapse_active(&self) -> bool {
        true
    }

    fn default_active(&self) -> bool {
        true
    }
}

/// One level of the tower: the local diagram of a vtree node.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct LevelSdd {
    /// Local anchor of the vtree node (anchors in pre-order).
    pub anchor: Anchor,
    /// Variables of the subtree, in the vtree order.
    pub variables: Vec<u64>,
    /// Root of the local diagram - the projection installed under
    /// the local anchor.
    pub root: NodeId,
    /// Cardinality of the local diagram: the counting fold over its
    /// local axis.
    pub cardinality: u64,
}

/// Pool for a sentential installation: the controller carries the
/// shared value universe derived from the corpus (the maximum value
/// observed - one domain for every level, so the local axes and the
/// controller schema agree). The vtree variables must be exactly
/// 0..n - 1 and the corpus words total assignments of that length.
pub fn pool_for_sdd(
    vtree: &Vtree,
    set: &BTreeSet<Vec<u64>>,
) -> Result<Arena<SddReading>, ErrorSdd> {
    vtree.validate()?;
    let number = vtree.number_variables();
    if number > (u32::MAX as usize) / (COUPLE_STRIDE as usize) {
        return Err(ErrorSdd::TooManyVariables { number });
    }
    let number_variables = number as u32;
    for variable in vtree.order_flat() {
        if variable >= u64::from(number_variables) {
            return Err(ErrorSdd::VariableOutOfRange {
                variable,
                number_variables,
            });
        }
    }
    for word in set {
        if word.len() != number {
            return Err(ErrorSdd::WordLength {
                expected: number,
                got: word.len(),
            });
        }
    }
    let maximum = set.iter().flatten().max().copied().unwrap_or(0);
    if maximum > u64::from(u8::MAX) {
        return Err(ErrorSdd::ValueBeyondKey { value: maximum });
    }
    let values: Vec<u8> = (0..=u8::try_from(maximum).expect("checked above")).collect();
    let keys = SddKeys {
        values,
        number_variables,
    };
    Ok(Arena::new(
        CONTROLLER_ID_SDD,
        SddReading::new(keys),
        Box::new(NoOperationObserver),
    ))
}

/// Complete installation: one [`LevelSdd`] per vtree node, anchors in
/// pre-order, the root first. The pool must come from [`pool_for_sdd`]
/// over the same vtree and corpus (the shared universe the local axes
/// declare is the one the controller carries).
pub fn installer_sdd(
    pool: &mut Arena<SddReading>,
    vtree: &Vtree,
    set: &BTreeSet<Vec<u64>>,
) -> Result<Vec<LevelSdd>, ErrorSdd> {
    vtree.validate()?;
    let values: Vec<u8> = pool.controller().keys().values().to_vec();
    let mut levels = Vec::new();
    let mut counter_anchors = 0u32;
    installer_level(pool, vtree, set, &values, &mut counter_anchors, &mut levels)?;
    Ok(levels)
}

/// Installs one vtree level: projection of the corpus on the
/// variables of the subtree, local diagram under the node's anchor,
/// then the recursion over the children.
fn installer_level(
    pool: &mut Arena<SddReading>,
    vtree: &Vtree,
    set: &BTreeSet<Vec<u64>>,
    values: &[u8],
    counter_anchors: &mut u32,
    levels: &mut Vec<LevelSdd>,
) -> Result<(), ErrorSdd> {
    let variables = vtree.order_flat();
    let anchor = Anchor(*counter_anchors);
    *counter_anchors += 1;
    let projection = project(set, &variables);
    let axis = local_axis(&variables, values);
    let root = compile_local(pool, anchor, &projection, &variables);
    let cardinality = count(&*pool, pool.controller(), &axis, root);
    levels.push(LevelSdd {
        anchor,
        variables,
        root,
        cardinality,
    });
    if let Vtree::Node { left, right } = vtree {
        installer_level(pool, left, set, values, counter_anchors, levels)?;
        installer_level(pool, right, set, values, counter_anchors, levels)?;
    }
    Ok(())
}

/// Projects the corpus on the variables of a subtree: the word of the
/// projection carries the values in the subtree's order. Pure
/// key-filter, like the original repository - the inter-level
/// transduction is a set operation, never a pool mechanism.
pub fn project(set: &BTreeSet<Vec<u64>>, variables: &[u64]) -> BTreeSet<Vec<u64>> {
    set.iter()
        .map(|word| {
            variables
                .iter()
                .map(|variable| word[*variable as usize])
                .collect()
        })
        .collect()
}

/// Local axis of a subtree: the presence/value couple of each of its
/// variables, in the vtree order the local paths follow.
fn local_axis(variables: &[u64], values: &[u8]) -> MapAxis<u8> {
    MapAxis::new(
        variables
            .iter()
            .map(|variable| MapKeyAxis {
                presence: Level(
                    u32::try_from(u64::from(COUPLE_STRIDE) * variable)
                        .expect("the seam checked the range"),
                ),
                present: PRESENT,
                absent: ABSENT,
                value: Level(
                    u32::try_from(u64::from(COUPLE_STRIDE) * variable + 1)
                        .expect("the seam checked the range"),
                ),
                values: values.to_vec(),
            })
            .collect(),
    )
}

/// Compiles the projection of a vtree node into its local diagram:
/// the trie of the projected words over the subtree's variables, one
/// presence arc (present) and one value arc per word step, interned
/// under the node's anchor. Hash-consing dedups the shared suffixes
/// (C1); an empty projection is the default terminal - the set the
/// words do not denote.
fn compile_local(
    pool: &mut Arena<SddReading>,
    anchor: Anchor,
    projection: &BTreeSet<Vec<u64>>,
    variables: &[u64],
) -> NodeId {
    compile_suffix(pool, anchor, projection, variables, 0)
}

/// One step of the local trie: the words grouped by their value of
/// the variable at `position`, each group compiled first, the value
/// node carrying one arc per observed value, the presence node the
/// single present arc.
fn compile_suffix(
    pool: &mut Arena<SddReading>,
    anchor: Anchor,
    projection: &BTreeSet<Vec<u64>>,
    variables: &[u64],
    position: usize,
) -> NodeId {
    if projection.is_empty() {
        return pool.default_terminal();
    }
    if position == variables.len() {
        return pool.intern(anchor, Form::Terminal(true));
    }
    let variable = u32::try_from(variables[position]).expect("the seam checked the range");
    let mut groups: BTreeMap<u8, BTreeSet<Vec<u64>>> = BTreeMap::new();
    for word in projection {
        let value = u8::try_from(word[position]).expect("the seam checked the key domain");
        groups.entry(value).or_default().insert(word.clone());
    }
    let mut arcs: BTreeMap<u8, NodeId> = BTreeMap::new();
    for (value, group) in &groups {
        let child = compile_suffix(pool, anchor, group, variables, position + 1);
        arcs.insert(*value, child);
    }
    let value_node = pool.intern(
        anchor,
        Form::Node {
            level: Level(COUPLE_STRIDE * variable + 1),
            arcs: ArcRun::from_pairs(arcs),
        },
    );
    pool.intern(
        anchor,
        Form::Node {
            level: Level(COUPLE_STRIDE * variable),
            arcs: ArcRun::from_pairs([(PRESENT, value_node)]),
        },
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use lisage_core::bdd::count_nodes;

    /// The pinned vtree of the installation: ((0, 1), (2, 3)).
    fn pinned_vtree() -> Vtree {
        Vtree::node(
            Vtree::node(Vtree::leaf(0), Vtree::leaf(1)),
            Vtree::node(Vtree::leaf(2), Vtree::leaf(3)),
        )
    }

    /// The pinned corpus: six total assignments over four variables,
    /// values 0..=2.
    fn pinned_corpus() -> BTreeSet<Vec<u64>> {
        [
            vec![0, 1, 0, 0],
            vec![0, 1, 1, 0],
            vec![0, 2, 0, 1],
            vec![1, 0, 0, 2],
            vec![1, 0, 1, 2],
            vec![2, 1, 0, 0],
        ]
        .into_iter()
        .collect()
    }

    #[test]
    fn the_root_level_counts_the_whole_corpus() {
        let vtree = pinned_vtree();
        let corpus = pinned_corpus();
        let mut pool = pool_for_sdd(&vtree, &corpus).expect("the pinned corpus installs");
        let levels = installer_sdd(&mut pool, &vtree, &corpus).expect("the tower installs");
        assert_eq!(levels.len(), 7, "one level per vtree node");
        assert_eq!(levels[0].anchor, Anchor(0), "the root is installed first");
        assert_eq!(levels[0].cardinality, corpus.len() as u64);
    }

    #[test]
    fn the_local_diagram_is_the_shared_trie_of_the_words() {
        let vtree = pinned_vtree();
        let corpus = pinned_corpus();
        let mut pool = pool_for_sdd(&vtree, &corpus).expect("the pinned corpus installs");
        let levels = installer_sdd(&mut pool, &vtree, &corpus).expect("the tower installs");
        // Six words of four variables spell 48 nodes unshared; the
        // trie shares the suffixes down to 23 (the pinned count,
        // presence and value nodes included, the true terminal
        // included, the default terminal not reached).
        assert_eq!(
            count_nodes(&pool, levels[0].root).expect("the pool resolves its own nodes"),
            23,
            "the local diagram shares its suffixes (C1)"
        );
    }

    #[test]
    fn every_level_counts_its_naive_projection() {
        let vtree = pinned_vtree();
        let corpus = pinned_corpus();
        let mut pool = pool_for_sdd(&vtree, &corpus).expect("the pinned corpus installs");
        let levels = installer_sdd(&mut pool, &vtree, &corpus).expect("the tower installs");
        for level in &levels {
            let naive = project(&corpus, &level.variables);
            assert_eq!(
                level.cardinality,
                naive.len() as u64,
                "variables {:?}",
                level.variables
            );
        }
    }

    #[test]
    fn the_reinstallation_is_a_hash_consing_hit() {
        let vtree = pinned_vtree();
        let corpus = pinned_corpus();
        let mut pool = pool_for_sdd(&vtree, &corpus).expect("the pinned corpus installs");
        let first = installer_sdd(&mut pool, &vtree, &corpus).expect("the tower installs");
        let created = pool.node_count();
        let second = installer_sdd(&mut pool, &vtree, &corpus).expect("the tower reinstalls");
        assert_eq!(first, second, "the same corpus lands on the same nodes");
        assert_eq!(pool.node_count(), created, "nothing is interned twice (C1)");
    }

    #[test]
    fn the_empty_corpus_installs_the_default_terminal() {
        let vtree = pinned_vtree();
        let corpus = BTreeSet::new();
        let mut pool = pool_for_sdd(&vtree, &corpus).expect("the empty corpus installs");
        let levels = installer_sdd(&mut pool, &vtree, &corpus).expect("the tower installs");
        assert_eq!(levels[0].root, pool.default_terminal());
        assert_eq!(levels[0].cardinality, 0);
    }

    #[test]
    fn a_duplicated_variable_is_refused() {
        let vtree = Vtree::node(Vtree::leaf(0), Vtree::leaf(0));
        let corpus: BTreeSet<Vec<u64>> = [vec![0, 1]].into_iter().collect();
        let Err(error) = pool_for_sdd(&vtree, &corpus) else {
            panic!("the vtree is validated");
        };
        assert!(matches!(
            error,
            ErrorSdd::Vtree(ErrorVtree::DuplicateVariable(0))
        ));
    }

    #[test]
    fn a_variable_outside_the_range_is_refused() {
        let vtree = Vtree::node(Vtree::leaf(0), Vtree::leaf(5));
        let corpus: BTreeSet<Vec<u64>> = [vec![0, 3]].into_iter().collect();
        let Err(error) = pool_for_sdd(&vtree, &corpus) else {
            panic!("the range is checked");
        };
        assert!(matches!(
            error,
            ErrorSdd::VariableOutOfRange {
                variable: 5,
                number_variables: 2
            }
        ));
    }

    #[test]
    fn a_short_word_is_refused() {
        let vtree = pinned_vtree();
        let corpus: BTreeSet<Vec<u64>> = [vec![0, 1, 2]].into_iter().collect();
        let Err(error) = pool_for_sdd(&vtree, &corpus) else {
            panic!("the word length is checked");
        };
        assert!(matches!(
            error,
            ErrorSdd::WordLength {
                expected: 4,
                got: 3
            }
        ));
    }

    #[test]
    fn a_value_beyond_the_key_domain_is_refused() {
        let vtree = pinned_vtree();
        let corpus: BTreeSet<Vec<u64>> = [vec![0, 300, 0, 0]].into_iter().collect();
        let Err(error) = pool_for_sdd(&vtree, &corpus) else {
            panic!("the value domain is checked");
        };
        assert!(matches!(error, ErrorSdd::ValueBeyondKey { value: 300 }));
    }
}
