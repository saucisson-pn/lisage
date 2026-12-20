//! Source-retaining lowered controllers and optional controller plans.

use std::convert::Infallible;
use std::marker::PhantomData;

use super::{
    ControllerOrigin, ControllerPath, LowVariable, ModelVariable, OriginError, VariableRef,
};

/// Bidirectional domain, value, and terminal transforms on each path.
///
/// Implementations must be inverse on the useful domain. The path argument
/// is explicit on every method so equal low-level values cannot accidentally
/// share an interpretation across origins.
pub trait ControllerCodec {
    /// The business domain representation.
    type ModelDomain;
    /// The lowered domain representation.
    type LowDomain;
    /// The business value representation.
    type ModelValue;
    /// The lowered value representation.
    type LowValue;
    /// The business terminal payload.
    type ModelTerminal;
    /// The lowered terminal payload.
    type LowTerminal;
    /// The typed codec error.
    type Error;

    /// Encode a domain on a path.
    fn encode_domain(
        &self,
        path: &ControllerPath,
        domain: &Self::ModelDomain,
    ) -> Result<Self::LowDomain, Self::Error>;

    /// Decode a domain on a path.
    fn decode_domain(
        &self,
        path: &ControllerPath,
        domain: &Self::LowDomain,
    ) -> Result<Self::ModelDomain, Self::Error>;

    /// Encode a value on a path.
    fn encode_value(
        &self,
        path: &ControllerPath,
        value: &Self::ModelValue,
    ) -> Result<Self::LowValue, Self::Error>;

    /// Decode a value on a path.
    fn decode_value(
        &self,
        path: &ControllerPath,
        value: &Self::LowValue,
    ) -> Result<Self::ModelValue, Self::Error>;

    /// Encode a terminal payload on a path.
    fn encode_terminal(
        &self,
        path: &ControllerPath,
        terminal: &Self::ModelTerminal,
    ) -> Result<Self::LowTerminal, Self::Error>;

    /// Decode a terminal payload on a path.
    fn decode_terminal(
        &self,
        path: &ControllerPath,
        terminal: &Self::LowTerminal,
    ) -> Result<Self::ModelTerminal, Self::Error>;
}

type IdentityCodecMarker<D, V, T> = PhantomData<fn() -> (D, V, T)>;

/// An identity codec for tests and explicitly identity lowered plans.
pub struct IdentityCodec<D, V, T> {
    _marker: IdentityCodecMarker<D, V, T>,
}

impl<D, V, T> IdentityCodec<D, V, T> {
    /// Construct an identity codec.
    pub fn new() -> Self {
        Self {
            _marker: PhantomData,
        }
    }
}

impl<D, V, T> Default for IdentityCodec<D, V, T> {
    fn default() -> Self {
        Self::new()
    }
}

impl<D: Clone, V: Clone, T: Clone> ControllerCodec for IdentityCodec<D, V, T> {
    type ModelDomain = D;
    type LowDomain = D;
    type ModelValue = V;
    type LowValue = V;
    type ModelTerminal = T;
    type LowTerminal = T;
    type Error = Infallible;

    fn encode_domain(&self, _path: &ControllerPath, domain: &D) -> Result<D, Infallible> {
        Ok(domain.clone())
    }

    fn decode_domain(&self, _path: &ControllerPath, domain: &D) -> Result<D, Infallible> {
        Ok(domain.clone())
    }

    fn encode_value(&self, _path: &ControllerPath, value: &V) -> Result<V, Infallible> {
        Ok(value.clone())
    }

    fn decode_value(&self, _path: &ControllerPath, value: &V) -> Result<V, Infallible> {
        Ok(value.clone())
    }

    fn encode_terminal(&self, _path: &ControllerPath, terminal: &T) -> Result<T, Infallible> {
        Ok(terminal.clone())
    }

    fn decode_terminal(&self, _path: &ControllerPath, terminal: &T) -> Result<T, Infallible> {
        Ok(terminal.clone())
    }
}

/// A lowered controller that retains its source and both transform directions.
pub struct LoweredController<S, L, C> {
    source: S,
    target: L,
    origin: ControllerOrigin,
    codec: C,
}

impl<S, L, C> LoweredController<S, L, C> {
    /// Build a lowered controller from its source, target, origin, and codec.
    pub fn new(source: S, target: L, origin: ControllerOrigin, codec: C) -> Self {
        Self {
            source,
            target,
            origin,
            codec,
        }
    }

    /// The unmodified business controller.
    pub fn source(&self) -> &S {
        &self.source
    }

    /// The low-level controller.
    pub fn target(&self) -> &L {
        &self.target
    }

    /// The path-aware variable origins and inverses.
    pub fn origin(&self) -> &ControllerOrigin {
        &self.origin
    }

    /// The domain, value, and terminal codec.
    pub fn codec(&self) -> &C {
        &self.codec
    }

    /// Consume the controller and return all retained components.
    pub fn into_parts(self) -> (S, L, ControllerOrigin, C) {
        (self.source, self.target, self.origin, self.codec)
    }

    /// Encode a variable through the path-aware origin map.
    pub fn encode_variable(
        &self,
        path: &ControllerPath,
        variable: ModelVariable,
    ) -> Result<LowVariable, OriginError> {
        self.origin.encode(path, variable)
    }

    /// Decode a variable through its path-aware reference.
    pub fn decode_variable(&self, reference: &VariableRef) -> Result<ModelVariable, OriginError> {
        self.origin.decode(reference)
    }
}

impl<S, L, C: ControllerCodec> LoweredController<S, L, C> {
    /// Encode a domain through the retained codec.
    pub fn encode_domain(
        &self,
        path: &ControllerPath,
        domain: &C::ModelDomain,
    ) -> Result<C::LowDomain, C::Error> {
        self.codec.encode_domain(path, domain)
    }

    /// Decode a domain through the retained codec.
    pub fn decode_domain(
        &self,
        path: &ControllerPath,
        domain: &C::LowDomain,
    ) -> Result<C::ModelDomain, C::Error> {
        self.codec.decode_domain(path, domain)
    }

    /// Encode a value through the retained codec.
    pub fn encode_value(
        &self,
        path: &ControllerPath,
        value: &C::ModelValue,
    ) -> Result<C::LowValue, C::Error> {
        self.codec.encode_value(path, value)
    }

    /// Decode a value through the retained codec.
    pub fn decode_value(
        &self,
        path: &ControllerPath,
        value: &C::LowValue,
    ) -> Result<C::ModelValue, C::Error> {
        self.codec.decode_value(path, value)
    }

    /// Encode a terminal payload through the retained codec.
    pub fn encode_terminal(
        &self,
        path: &ControllerPath,
        terminal: &C::ModelTerminal,
    ) -> Result<C::LowTerminal, C::Error> {
        self.codec.encode_terminal(path, terminal)
    }

    /// Decode a terminal payload through the retained codec.
    pub fn decode_terminal(
        &self,
        path: &ControllerPath,
        terminal: &C::LowTerminal,
    ) -> Result<C::ModelTerminal, C::Error> {
        self.codec.decode_terminal(path, terminal)
    }
}

/// An optional controller plan. Identity is the existing execution path.
pub enum ControllerPlan<S, L, C> {
    /// The unchanged source controller.
    Identity(S),
    /// A source-retaining lowered controller.
    Lowered(LoweredController<S, L, C>),
}

impl<S, L, C> ControllerPlan<S, L, C> {
    /// Construct the identity plan explicitly.
    pub fn identity(source: S) -> Self {
        Self::Identity(source)
    }

    /// Whether this plan is the unchanged identity path.
    pub fn is_identity(&self) -> bool {
        matches!(self, Self::Identity(_))
    }

    /// The source controller in either variant.
    pub fn source(&self) -> &S {
        match self {
            Self::Identity(source) => source,
            Self::Lowered(lowered) => lowered.source(),
        }
    }

    /// The lowered controller, or `None` on the identity path.
    pub fn lowered(&self) -> Option<&LoweredController<S, L, C>> {
        match self {
            Self::Identity(_) => None,
            Self::Lowered(lowered) => Some(lowered),
        }
    }
}

impl<S: Default, L, C> Default for ControllerPlan<S, L, C> {
    fn default() -> Self {
        Self::Identity(S::default())
    }
}

/// The opt-in switch for controller optimization.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum LoweringMode {
    /// Preserve the existing controller and execution path.
    #[default]
    Disabled,
    /// Allow explicit candidate selection.
    Enabled,
}
