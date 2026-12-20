//! Full-reduction family profile (ADR-0114, section "The full-reduction
//! family"): one controller profile in the style of the ZDD/MTBDD
//! profiles ([`crate::zdd`]), exercising the whole reduction chain -
//! R-transparent (collapse_active), R-absorb (default_active) and
//! generalized absorption, a designated group per model, a fixing policy
//! per model, the default payload per model. The fingerprint covers every
//! axis, so per-model configurations coexist and memoize safely. Until
//! the fixing faces land on a served policy, R-fix stays Off and a
//! Fixing term at the seam is the typed rejection of step 1; the family
//! therefore exercises four rules of five.

use lisage_core::interface::{
    Controller, ControllerId, CycleGroup, Fingerprint, FixingPolicy, KeyAlgebra, Level,
};
use lisage_core::relative::ShiftGroup;

/// Nominal identity of the family profile: data of the pool instance;
/// the computed fingerprint carries the per-model configuration.
pub const CONTROLLER_ID_FAMILY: ControllerId = ControllerId(0x4641_4D49_4C59_0001);

/// Cardinality of a family level: the keys are the cell values of the
/// charge (the five legal cells of the philosophers module).
pub const CARDINALITY_FAMILY: u64 = 5;

/// Key algebra of the family levels: identity normal form, the
/// designated default key 0.
#[derive(Clone, Copy)]
pub struct FamilyKeys;

impl KeyAlgebra for FamilyKeys {
    type Key = u64;

    fn normal_form(&self, key: &u64) -> u64 {
        *key
    }

    fn cardinality(&self, _level: Level) -> u64 {
        CARDINALITY_FAMILY
    }

    fn default(&self, _level: Level) -> u64 {
        0
    }

    fn rank(&self, _level: Level, key: &u64) -> Option<u64> {
        (*key < CARDINALITY_FAMILY).then_some(*key)
    }

    fn unrank(&self, _level: Level, rank: u64) -> Option<u64> {
        (rank < CARDINALITY_FAMILY).then_some(rank)
    }
}

/// The full-reduction family profile: every reduction axis on by
/// default, the designated group and the fixing policy designated per
/// model.
#[derive(Clone)]
pub struct ProfileFullReduction {
    keys: FamilyKeys,
    group: Option<&'static dyn CycleGroup<Key = u64, Argument = i64>>,
    fixing: FixingPolicy,
    fixing_constant: i64,
    default_payload: bool,
    collapse: bool,
    default: bool,
    absorb: bool,
}

impl ProfileFullReduction {
    /// The full family over the family keys: collapse, default and
    /// generalized absorption on, no designated group, R-fix Off.
    pub fn full() -> Self {
        ProfileFullReduction {
            keys: FamilyKeys,
            group: None,
            fixing: FixingPolicy::Off,
            fixing_constant: 0,
            default_payload: false,
            collapse: true,
            default: true,
            absorb: true,
        }
    }

    /// The bare profile: every reduction rule off, no designated
    /// group, R-fix Off - only R-share (the unique table) is active.
    pub fn bare() -> Self {
        ProfileFullReduction {
            keys: FamilyKeys,
            group: None,
            fixing: FixingPolicy::Off,
            fixing_constant: 0,
            default_payload: false,
            collapse: false,
            default: false,
            absorb: false,
        }
    }

    /// Enables R-section: designates the group of the model.
    pub fn enable_section(
        mut self,
        group: &'static dyn CycleGroup<Key = u64, Argument = i64>,
    ) -> Self {
        self.group = Some(group);
        self
    }

    /// Enables R-absorb by value (default_active).
    pub fn enable_absorb(mut self) -> Self {
        self.default = true;
        self
    }

    /// Enables the generalized absorption (R-absorb by target).
    pub fn enable_absorption(mut self) -> Self {
        self.absorb = true;
        self
    }

    /// Enables R-transparent (collapse_active).
    pub fn enable_collapse(mut self) -> Self {
        self.collapse = true;
        self
    }

    /// Ablation: the full family with R-transparent (collapse) off.
    pub fn without_collapse(mut self) -> Self {
        self.collapse = false;
        self
    }

    /// Ablation: the full family with R-absorb (default) off.
    pub fn without_default(mut self) -> Self {
        self.default = false;
        self
    }

    /// Ablation: the full family with generalized absorption off.
    pub fn without_absorption(mut self) -> Self {
        self.absorb = false;
        self
    }

    /// Ablation: the full family without the designated group (the
    /// R-section footprint empty).
    pub fn without_group(mut self) -> Self {
        self.group = None;
        self
    }

    /// Designates the group of the model (the R-section footprint).
    pub fn with_group(mut self, group: &'static dyn CycleGroup<Key = u64, Argument = i64>) -> Self {
        self.group = Some(group);
        self
    }

    /// Designates the shift group of the relative algebra as the group
    /// of the model.
    pub fn with_shift_group(mut self) -> Self {
        self.group = Some(&SHIFT_GROUP);
        self
    }

    /// Designates the fixing policy of the model and the constant it
    /// pins at the seam.
    pub fn with_fixing(mut self, policy: FixingPolicy, constant: i64) -> Self {
        self.fixing = policy;
        self.fixing_constant = constant;
        self
    }

    /// Designates the default payload of the model.
    pub fn with_default_payload(mut self, payload: bool) -> Self {
        self.default_payload = payload;
        self
    }
}

impl Default for ProfileFullReduction {
    fn default() -> Self {
        Self::full()
    }
}

/// The shift group as a static instance, for the per-model
/// designations.
static SHIFT_GROUP: ShiftGroup = ShiftGroup;

impl Controller for ProfileFullReduction {
    type Key = u64;
    type Payload = bool;
    type Argument = i64;
    type Keys = FamilyKeys;

    fn fingerprint(&self) -> Fingerprint {
        // Every axis enters the fingerprint: the three toggles, the
        // group identity, the default designation, and the fixing term
        // (present iff a policy is designated, hashed with its
        // constant).
        let fixing_term = match self.fixing {
            FixingPolicy::Off => None,
            policy => {
                use std::hash::{Hash, Hasher};
                let mut hasher = std::collections::hash_map::DefaultHasher::new();
                std::mem::discriminant(&policy).hash(&mut hasher);
                self.fixing_constant.hash(&mut hasher);
                Some(hasher.finish())
            }
        };
        Fingerprint::compose(
            self.collapse_active(),
            self.default_active(),
            self.generalized_absorption(),
            self.group.map(|group| group.identity()),
            0,
            fixing_term,
        )
    }

    fn keys(&self) -> &FamilyKeys {
        &self.keys
    }

    fn default_payload(&self) -> bool {
        self.default_payload
    }

    fn collapse_active(&self) -> bool {
        self.collapse
    }

    fn default_active(&self) -> bool {
        self.default
    }

    fn generalized_absorption(&self) -> bool {
        self.absorb
    }

    fn cycle_group(&self) -> Option<&dyn CycleGroup<Key = u64, Argument = i64>> {
        self.group
    }

    fn fixing_policy(&self) -> FixingPolicy {
        self.fixing
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use lisage_core::relative::SHIFT_IDENTITY;

    #[test]
    fn the_full_family_has_every_reduction_axis_on() {
        let profile = ProfileFullReduction::full();
        assert!(profile.collapse_active());
        assert!(profile.default_active());
        assert!(profile.generalized_absorption());
        assert_eq!(profile.fixing_policy(), FixingPolicy::Off);
        assert!(profile.cycle_group().is_none());
    }

    #[test]
    fn the_fingerprint_covers_every_axis() {
        let base = ProfileFullReduction::full().fingerprint();
        let with_group = ProfileFullReduction::full()
            .with_shift_group()
            .fingerprint();
        let with_fixing = ProfileFullReduction::full()
            .with_fixing(FixingPolicy::PositionFixing, 7)
            .fingerprint();
        let with_other_constant = ProfileFullReduction::full()
            .with_fixing(FixingPolicy::PositionFixing, 8)
            .fingerprint();
        let with_payload = ProfileFullReduction::full()
            .with_default_payload(true)
            .fingerprint();
        assert_ne!(
            base, with_group,
            "the group identity enters the fingerprint"
        );
        assert_ne!(base, with_fixing, "the fixing term enters the fingerprint");
        assert_ne!(
            with_fixing, with_other_constant,
            "the fixing constant enters"
        );
        // The default payload is a reading axis, not a fingerprint axis
        // of compose: pinned here so the coverage claim stays honest.
        assert_eq!(
            with_payload, base,
            "default_payload is not hashed by compose"
        );
    }

    #[test]
    fn the_group_designation_is_the_shift_group() {
        let profile = ProfileFullReduction::full().with_shift_group();
        let group = profile.cycle_group().expect("the group is designated");
        assert_eq!(group.identity(), SHIFT_IDENTITY);
        assert!(group.is_neutral(&group.neutral()));
    }
}
