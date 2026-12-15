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
//! re-carried here.

use std::collections::BTreeSet;

use lisage_core::arena::Arena;
use lisage_core::interface::{
    Anchor, Controller, ControllerId, Fingerprint, KeyAlgebra, Level, NodeId, Pool,
};
use lisage_core::observer::NoOperationObserver;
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
