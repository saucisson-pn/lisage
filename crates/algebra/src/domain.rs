//! Typed domain and value boundaries for optional controller lowering.
//!
//! The model side is deliberately generic: a business controller keeps
//! its own domain and value types. The low side provides a closed set of
//! reference domains and values. The wrappers are distinct types, not
//! aliases, so a model value cannot accidentally be passed to a low-level
//! operation. HSDD set valuations stay recursive: `HsddSet` carries an
//! opaque diagram handle, while the deepest finite level uses `Set`.

use std::collections::{BTreeMap, BTreeSet};
use std::convert::Infallible;
use std::marker::PhantomData;

/// A natural number in a reference domain.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub struct Natural(pub u64);

/// A relative integer in a reference domain.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub struct RelativeInteger(pub i64);

/// An inclusive interval of relative integers.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub struct Interval {
    lower: RelativeInteger,
    upper: RelativeInteger,
}

impl Interval {
    /// Build an inclusive interval, rejecting an inverted bound.
    pub fn new(lower: RelativeInteger, upper: RelativeInteger) -> Result<Self, DomainError> {
        if lower > upper {
            return Err(DomainError::InvalidInterval {
                lower: lower.0,
                upper: upper.0,
            });
        }
        Ok(Self { lower, upper })
    }

    /// The inclusive lower bound.
    pub fn lower(&self) -> RelativeInteger {
        self.lower
    }

    /// The inclusive upper bound.
    pub fn upper(&self) -> RelativeInteger {
        self.upper
    }

    /// Whether `value` belongs to the interval.
    pub fn contains(&self, value: RelativeInteger) -> bool {
        self.lower <= value && value <= self.upper
    }
}

/// The exclusive upper bound of a finite natural domain.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub struct NaturalBounds {
    upper_exclusive: Natural,
}

impl NaturalBounds {
    /// Build a non-empty natural domain `[0, upper_exclusive)`.
    pub fn new(upper_exclusive: Natural) -> Result<Self, DomainError> {
        if upper_exclusive.0 == 0 {
            return Err(DomainError::EmptyNaturalDomain);
        }
        Ok(Self { upper_exclusive })
    }

    /// The exclusive upper bound.
    pub fn upper_exclusive(&self) -> Natural {
        self.upper_exclusive
    }

    /// Whether `value` belongs to the domain.
    pub fn contains(&self, value: Natural) -> bool {
        value < self.upper_exclusive
    }
}

/// A model-side domain, parameterized by the business representation.
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub struct ModelDomain<D>(pub D);

/// A model-side value, parameterized by the business representation.
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub struct ModelValue<V>(pub V);

/// A model-side terminal payload.
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub struct ModelTerminal<T>(pub T);

/// A low-level terminal payload, distinct from its model counterpart.
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub struct LowTerminal<T>(pub T);

/// Reference domains available to a lowered controller.
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub enum LowDomain {
    /// The two Boolean values.
    Boolean,
    /// A finite natural domain `[0, upper_exclusive)`.
    Natural(NaturalBounds),
    /// Relative integers in an inclusive interval.
    Integer(Interval),
    /// Interval-valued data.
    Interval,
    /// A finite set whose elements have the nested domain.
    Set(Box<LowDomain>),
    /// A hierarchical set valuation represented by an HSDD handle.
    HsddSet(Box<LowDomain>),
}

/// Reference values available to a lowered controller.
///
/// `H` is the controller's HSDD handle type. It remains opaque here:
/// only the controller that owns the handle can resolve it.
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub enum LowValue<H> {
    /// A Boolean value.
    Boolean(bool),
    /// A natural value.
    Natural(Natural),
    /// A relative integer value.
    Integer(RelativeInteger),
    /// An interval value.
    Interval(Interval),
    /// A finite set at the deepest representation level.
    Set(BTreeSet<LowValue<H>>),
    /// A hierarchical set valuation represented by an HSDD handle.
    HsddSet(H),
}

impl LowDomain {
    /// Whether a value has the shape and bounds declared by this domain.
    /// HSDD handles are opaque, so their internal validity is checked by
    /// the owning controller rather than by this structural check.
    pub fn contains<H>(&self, value: &LowValue<H>) -> bool {
        match (self, value) {
            (LowDomain::Boolean, LowValue::Boolean(_)) => true,
            (LowDomain::Natural(bounds), LowValue::Natural(value)) => bounds.contains(*value),
            (LowDomain::Integer(bounds), LowValue::Integer(value)) => bounds.contains(*value),
            (LowDomain::Interval, LowValue::Interval(_)) => true,
            (LowDomain::Set(element), LowValue::Set(values)) => values
                .iter()
                .all(|value| element.contains(value)),
            (LowDomain::HsddSet(_), LowValue::HsddSet(_)) => true,
            _ => false,
        }
    }
}

/// Errors produced while constructing or applying a domain transform.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum DomainError {
    /// An interval had its lower bound above its upper bound.
    InvalidInterval { lower: i64, upper: i64 },
    /// A natural domain had an exclusive upper bound of zero.
    EmptyNaturalDomain,
    /// Two model values were assigned to one transform entry.
    DuplicateModelValue,
    /// Two model values were assigned to the same low value. Accepting
    /// this would make the inverse non-injective and change semantics.
    DuplicateLowValue,
    /// No forward entry exists for the supplied model value.
    UnmappedModelValue,
    /// No inverse entry exists for the supplied low value.
    UnmappedLowValue,
}

/// A forward transform and its inverse on the useful domain.
///
/// Implementations must satisfy `decode(encode(value)) == value` for
/// every model value accepted by the controller. Non-injective quotients
/// are intentionally not represented by this trait.
pub trait InverseTransform {
    /// The model-side representation.
    type Model;
    /// The low-level representation.
    type Low;
    /// The typed transform error.
    type Error;

    /// Encode a model value into its low-level representation.
    fn encode(&self, value: &Self::Model) -> Result<Self::Low, Self::Error>;

    /// Decode a low-level value into its model representation.
    fn decode(&self, value: &Self::Low) -> Result<Self::Model, Self::Error>;
}

/// The identity transform, used by the default disabled path.
pub struct IdentityTransform<T> {
    _marker: PhantomData<fn() -> T>,
}

impl<T> IdentityTransform<T> {
    /// Construct an identity transform.
    pub fn new() -> Self {
        Self {
            _marker: PhantomData,
        }
    }
}

impl<T> Default for IdentityTransform<T> {
    fn default() -> Self {
        Self::new()
    }
}

impl<T: Clone> InverseTransform for IdentityTransform<T> {
    type Model = T;
    type Low = T;
    type Error = Infallible;

    fn encode(&self, value: &T) -> Result<T, Infallible> {
        Ok(value.clone())
    }

    fn decode(&self, value: &T) -> Result<T, Infallible> {
        Ok(value.clone())
    }
}

/// A finite bijective transform between two ordered representations.
///
/// Both directions are stored explicitly. Duplicate model values and
/// duplicate low values are rejected at construction, so every accepted
/// transform has an inverse on its declared finite domain.
#[derive(Clone, Debug)]
pub struct FiniteMapTransform<M, L> {
    forward: BTreeMap<M, L>,
    reverse: BTreeMap<L, M>,
}

impl<M, L> FiniteMapTransform<M, L>
where
    M: Ord + Clone,
    L: Ord + Clone,
{
    /// Build a bijective finite transform from explicit entries.
    pub fn new(entries: impl IntoIterator<Item = (M, L)>) -> Result<Self, DomainError> {
        let mut forward = BTreeMap::new();
        let mut reverse = BTreeMap::new();
        for (model, low) in entries {
            if forward.contains_key(&model) {
                return Err(DomainError::DuplicateModelValue);
            }
            if reverse.contains_key(&low) {
                return Err(DomainError::DuplicateLowValue);
            }
            forward.insert(model.clone(), low.clone());
            reverse.insert(low, model);
        }
        Ok(Self { forward, reverse })
    }

    /// The number of entries in the finite domain.
    pub fn len(&self) -> usize {
        self.forward.len()
    }

    /// Whether the finite domain is empty.
    pub fn is_empty(&self) -> bool {
        self.forward.is_empty()
    }
}

impl<M, L> InverseTransform for FiniteMapTransform<M, L>
where
    M: Ord + Clone,
    L: Ord + Clone,
{
    type Model = M;
    type Low = L;
    type Error = DomainError;

    fn encode(&self, value: &M) -> Result<L, DomainError> {
        self.forward
            .get(value)
            .cloned()
            .ok_or(DomainError::UnmappedModelValue)
    }

    fn decode(&self, value: &L) -> Result<M, DomainError> {
        self.reverse
            .get(value)
            .cloned()
            .ok_or(DomainError::UnmappedLowValue)
    }
}

/// A roundtrip failure, preserving the direction that failed.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum RoundtripError<E> {
    /// Encoding failed.
    Encode(E),
    /// Decoding failed.
    Decode(E),
    /// Encoding and decoding succeeded but did not return the input.
    Mismatch,
}

/// Check the roundtrip law on an explicit finite sample.
pub fn check_roundtrip<T>(
    transform: &T,
    samples: &[T::Model],
) -> Result<(), RoundtripError<T::Error>>
where
    T: InverseTransform,
    T::Model: PartialEq,
{
    for sample in samples {
        let low = transform.encode(sample).map_err(RoundtripError::Encode)?;
        let decoded = transform.decode(&low).map_err(RoundtripError::Decode)?;
        if &decoded != sample {
            return Err(RoundtripError::Mismatch);
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
    enum BusinessState {
        Thinking,
        Hungry,
        Eating,
    }

    fn natural_value(value: u64) -> LowValue<()> {
        LowValue::Natural(Natural(value))
    }

    fn integer_value(value: i64) -> LowValue<()> {
        LowValue::Integer(RelativeInteger(value))
    }

    fn state_transform() -> FiniteMapTransform<ModelValue<BusinessState>, LowValue<()>> {
        FiniteMapTransform::new([
            (
                ModelValue(BusinessState::Thinking),
                LowValue::Natural(Natural(0)),
            ),
            (
                ModelValue(BusinessState::Hungry),
                LowValue::Natural(Natural(1)),
            ),
            (
                ModelValue(BusinessState::Eating),
                LowValue::Natural(Natural(2)),
            ),
        ])
        .expect("the state map is bijective")
    }

    #[test]
    fn finite_values_and_terminals_roundtrip() {
        let transform = state_transform();
        let samples = [
            ModelValue(BusinessState::Thinking),
            ModelValue(BusinessState::Hungry),
            ModelValue(BusinessState::Eating),
        ];
        assert_eq!(check_roundtrip(&transform, &samples), Ok(()));

        let terminal_transform = FiniteMapTransform::new([(
            ModelTerminal(BusinessState::Thinking),
            LowTerminal(LowValue::<()>::Natural(Natural(0))),
        )])
        .expect("the terminal map is bijective");
        assert_eq!(
            check_roundtrip(&terminal_transform, &[ModelTerminal(BusinessState::Thinking)]),
            Ok(())
        );
    }

    #[test]
    fn a_non_injective_map_is_rejected() {
        let result = FiniteMapTransform::new([
            (
                ModelValue(BusinessState::Thinking),
                LowValue::<()>::Natural(Natural(0)),
            ),
            (
                ModelValue(BusinessState::Hungry),
                LowValue::<()>::Natural(Natural(0)),
            ),
        ]);
        assert_eq!(result.err(), Some(DomainError::DuplicateLowValue));
    }

    #[test]
    fn reference_domains_check_values_recursively() {
        let bounds = Interval::new(RelativeInteger(-2), RelativeInteger(2))
            .expect("the interval is ordered");
        let domain = LowDomain::Set(Box::new(LowDomain::Integer(bounds)));
        let member = LowValue::<()>::Set(BTreeSet::from([LowValue::Integer(
            RelativeInteger(-1),
        )]));
        let outsider = LowValue::<()>::Set(BTreeSet::from([LowValue::Integer(
            RelativeInteger(3),
        )]));
        assert!(domain.contains(&member));
        assert!(!domain.contains(&outsider));

        let hierarchical = LowDomain::HsddSet(Box::new(LowDomain::Boolean));
        assert!(hierarchical.contains(&LowValue::HsddSet(17u64)));
    }

    #[test]
    fn every_reference_domain_checks_its_own_membership() {
        let boolean = LowDomain::Boolean;
        assert!(boolean.contains(&LowValue::<()>::Boolean(false)));
        assert!(!boolean.contains(&natural_value(0)));

        let natural_bounds =
            NaturalBounds::new(Natural(2)).expect("the natural domain is non-empty");
        let natural = LowDomain::Natural(natural_bounds);
        assert!(natural.contains(&natural_value(0)));
        assert!(natural.contains(&natural_value(1)));
        assert!(!natural.contains(&natural_value(2)));
        assert!(!natural.contains(&LowValue::<()>::Boolean(true)));

        let bounds = Interval::new(RelativeInteger(-2), RelativeInteger(2))
            .expect("the interval is ordered");
        let integer = LowDomain::Integer(bounds);
        assert!(integer.contains(&integer_value(-2)));
        assert!(integer.contains(&integer_value(2)));
        assert!(!integer.contains(&integer_value(-3)));
        assert!(!integer.contains(&integer_value(3)));
        assert!(!integer.contains(&natural_value(0)));

        let interval = LowDomain::Interval;
        assert!(interval.contains(&LowValue::<()>::Interval(bounds)));
        assert!(!interval.contains(&integer_value(0)));

        let set = LowDomain::Set(Box::new(LowDomain::Boolean));
        let members = BTreeSet::from([LowValue::<()>::Boolean(true)]);
        let member = LowValue::Set(members);
        assert!(set.contains(&member));
        let outsiders = BTreeSet::from([natural_value(0)]);
        let outsider = LowValue::Set(outsiders);
        assert!(!set.contains(&outsider));
        assert!(!set.contains(&LowValue::<()>::Boolean(true)));

        let hierarchical = LowDomain::HsddSet(Box::new(LowDomain::Boolean));
        assert!(hierarchical.contains(&LowValue::HsddSet(17u64)));
        let empty = LowValue::<()>::Set(BTreeSet::new());
        assert!(!hierarchical.contains(&empty));
    }

    #[test]
    fn invalid_reference_domains_are_typed_errors() {
        assert_eq!(
            Interval::new(RelativeInteger(2), RelativeInteger(-2)).err(),
            Some(DomainError::InvalidInterval {
                lower: 2,
                upper: -2,
            })
        );
        assert_eq!(
            NaturalBounds::new(Natural(0)).err(),
            Some(DomainError::EmptyNaturalDomain)
        );
    }

    #[test]
    fn identity_is_the_default_transform() {
        let transform = IdentityTransform::<ModelValue<u64>>::default();
        let samples = [ModelValue(0), ModelValue(7)];
        assert_eq!(check_roundtrip(&transform, &samples), Ok(()));
    }
}
