//! Codec boundaries for compiled computations and observers.
//!
//! A compiled computation decodes its input, runs the retained model
//! computation, and encodes the result. Observers only decode: their
//! output remains a model-side observation.

use super::{ControllerCodec, ControllerPath, LoweredController};

/// A failure at a compiled model-operation boundary.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum OperationError<C, E> {
    /// Domain or value decoding/encoding failed.
    Codec(C),
    /// The retained model computation or observer failed.
    Computation(E),
}

/// A deterministic model computation on one value representation.
///
/// The input and output use the same representation so the controller
/// codec can protect both boundaries without erasing their types.
pub trait ModelComputation {
    /// The business value accepted and returned by the computation.
    type Value;
    /// The computation error.
    type Error;

    /// Compute the model result.
    fn compute(&self, value: &Self::Value) -> Result<Self::Value, Self::Error>;
}

/// A model computation together with its compiled codec boundary.
pub struct CompiledComputation<'a, S, L, C, O> {
    controller: &'a LoweredController<S, L, C>,
    path: ControllerPath,
    computation: O,
}

/// Compile a computation before execution.
pub fn compile_computation<'a, S, L, C, O>(
    controller: &'a LoweredController<S, L, C>,
    path: ControllerPath,
    computation: O,
) -> CompiledComputation<'a, S, L, C, O> {
    CompiledComputation {
        controller,
        path,
        computation,
    }
}

impl<'a, S, L, C, O> CompiledComputation<'a, S, L, C, O>
where
    C: ControllerCodec,
    O: ModelComputation<Value = C::ModelValue>,
{
    /// Execute the already compiled computation on a low-level value.
    pub fn execute(
        &self,
        value: &C::LowValue,
    ) -> Result<C::LowValue, OperationError<C::Error, O::Error>> {
        let model = self
            .controller
            .decode_value(&self.path, value)
            .map_err(OperationError::Codec)?;
        let result = self
            .computation
            .compute(&model)
            .map_err(OperationError::Computation)?;
        self.controller
            .encode_value(&self.path, &result)
            .map_err(OperationError::Codec)
    }

    /// The path protecting this computation's codec boundary.
    pub fn path(&self) -> &ControllerPath {
        &self.path
    }

    /// The retained model computation.
    pub fn computation(&self) -> &O {
        &self.computation
    }
}

/// A failed commutation check.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum CommutationError<C, E> {
    /// A codec boundary failed.
    Codec(C),
    /// The model computation failed.
    Computation(E),
    /// The two sides of the commutation law differ.
    Mismatch {
        /// The sample index.
        index: usize,
    },
}

/// Check `lowered_op(encode(s)) = encode(op(s))` on finite samples.
///
/// Model computations must be deterministic: the check evaluates the
/// model side and the compiled side independently for every sample.
pub fn check_commutation<S, L, C, O>(
    compiled: &CompiledComputation<'_, S, L, C, O>,
    samples: &[C::ModelValue],
) -> Result<(), CommutationError<C::Error, O::Error>>
where
    C: ControllerCodec,
    C::LowValue: PartialEq,
    O: ModelComputation<Value = C::ModelValue>,
{
    for (index, state) in samples.iter().enumerate() {
        let model_result = compiled
            .computation
            .compute(state)
            .map_err(CommutationError::Computation)?;
        let expected = compiled
            .controller
            .encode_value(&compiled.path, &model_result)
            .map_err(CommutationError::Codec)?;
        let encoded = compiled
            .controller
            .encode_value(&compiled.path, state)
            .map_err(CommutationError::Codec)?;
        let actual = compiled.execute(&encoded).map_err(|error| match error {
            OperationError::Codec(error) => CommutationError::Codec(error),
            OperationError::Computation(error) => CommutationError::Computation(error),
        })?;
        if actual != expected {
            return Err(CommutationError::Mismatch { index });
        }
    }
    Ok(())
}

/// A model-side observer.
pub trait ModelObserver {
    /// The business value presented to the observer.
    type Value;
    /// The observation produced for the business caller.
    type Output;
    /// The observer error.
    type Error;

    /// Observe a decoded model value.
    fn observe(&self, value: &Self::Value) -> Result<Self::Output, Self::Error>;
}

/// An observer with a compiled decoding boundary.
pub struct CompiledObserver<'a, S, L, C, O> {
    controller: &'a LoweredController<S, L, C>,
    path: ControllerPath,
    observer: O,
}

/// Compile an observer before execution.
pub fn compile_observer<'a, S, L, C, O>(
    controller: &'a LoweredController<S, L, C>,
    path: ControllerPath,
    observer: O,
) -> CompiledObserver<'a, S, L, C, O> {
    CompiledObserver {
        controller,
        path,
        observer,
    }
}

impl<'a, S, L, C, O> CompiledObserver<'a, S, L, C, O>
where
    C: ControllerCodec,
    O: ModelObserver<Value = C::ModelValue>,
{
    /// Decode before observing; no low-level value reaches the model observer.
    pub fn observe(
        &self,
        value: &C::LowValue,
    ) -> Result<O::Output, OperationError<C::Error, O::Error>> {
        let model = self
            .controller
            .decode_value(&self.path, value)
            .map_err(OperationError::Codec)?;
        self.observer
            .observe(&model)
            .map_err(OperationError::Computation)
    }

    /// The path protecting this observer's decoding boundary.
    pub fn path(&self) -> &ControllerPath {
        &self.path
    }

    /// The retained model observer.
    pub fn observer(&self) -> &O {
        &self.observer
    }
}
