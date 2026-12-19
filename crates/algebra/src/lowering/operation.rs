//! Compilation of model operations into path-aware low-level operations.
//!
//! Compilation is a separate phase. Execution consumes the compiled
//! values; it never has to rediscover a variable origin or a domain
//! transform while applying a read or a write.

use std::collections::{BTreeMap, BTreeSet};

use super::{
    ControllerCodec, ControllerPath, LoweredController, ModelVariable, OriginError, VariableRef,
};

/// A failure while compiling a model operation.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum CompileError<O, T> {
    /// A variable has no valid origin binding on its path.
    Origin(O),
    /// A domain, value, or terminal transform failed.
    Transform(T),
}

/// A model-side read declaration.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct ModelRead<V> {
    /// The path on which the variable and value are interpreted.
    pub path: ControllerPath,
    /// The business variable being read.
    pub variable: ModelVariable,
    /// The accepted business value.
    pub value: V,
}

impl<V> ModelRead<V> {
    /// Declare a model-side read.
    pub fn new(path: ControllerPath, variable: ModelVariable, value: V) -> Self {
        Self {
            path,
            variable,
            value,
        }
    }
}

/// A compiled read. Its variable reference retains the full path.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct CompiledRead<V> {
    /// The path-aware low variable.
    pub reference: VariableRef,
    /// The encoded accepted value.
    pub value: V,
}

impl<V> CompiledRead<V> {
    /// Build an already compiled read.
    pub fn new(reference: VariableRef, value: V) -> Self {
        Self { reference, value }
    }
}

/// A model-side write declaration.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct ModelWrite<V> {
    /// The path on which the variable and value are interpreted.
    pub path: ControllerPath,
    /// The business variable being written.
    pub variable: ModelVariable,
    /// The business value assigned by the write.
    pub value: V,
}

impl<V> ModelWrite<V> {
    /// Declare a model-side write.
    pub fn new(path: ControllerPath, variable: ModelVariable, value: V) -> Self {
        Self {
            path,
            variable,
            value,
        }
    }
}

/// A compiled write. Its variable reference retains the full path.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct CompiledWrite<V> {
    /// The path-aware low variable.
    pub reference: VariableRef,
    /// The encoded assigned value.
    pub value: V,
}

impl<V> CompiledWrite<V> {
    /// Build an already compiled write.
    pub fn new(reference: VariableRef, value: V) -> Self {
        Self { reference, value }
    }
}

/// Compile one read before execution.
pub fn compile_read<S, L, C>(
    controller: &LoweredController<S, L, C>,
    read: &ModelRead<C::ModelValue>,
) -> Result<CompiledRead<C::LowValue>, CompileError<OriginError, C::Error>>
where
    C: ControllerCodec,
{
    let low = controller
        .encode_variable(&read.path, read.variable)
        .map_err(CompileError::Origin)?;
    let value = controller
        .encode_value(&read.path, &read.value)
        .map_err(CompileError::Transform)?;
    Ok(CompiledRead::new(
        VariableRef::new(read.path.clone(), low),
        value,
    ))
}

/// Decode a compiled read for differential checks and observers.
pub fn decode_read<S, L, C>(
    controller: &LoweredController<S, L, C>,
    read: &CompiledRead<C::LowValue>,
) -> Result<ModelRead<C::ModelValue>, CompileError<OriginError, C::Error>>
where
    C: ControllerCodec,
{
    let variable = controller
        .decode_variable(&read.reference)
        .map_err(CompileError::Origin)?;
    let path = read.reference.path.clone();
    let value = controller
        .decode_value(&path, &read.value)
        .map_err(CompileError::Transform)?;
    Ok(ModelRead::new(path, variable, value))
}

/// Compile one write before execution.
pub fn compile_write<S, L, C>(
    controller: &LoweredController<S, L, C>,
    write: &ModelWrite<C::ModelValue>,
) -> Result<CompiledWrite<C::LowValue>, CompileError<OriginError, C::Error>>
where
    C: ControllerCodec,
{
    let low = controller
        .encode_variable(&write.path, write.variable)
        .map_err(CompileError::Origin)?;
    let value = controller
        .encode_value(&write.path, &write.value)
        .map_err(CompileError::Transform)?;
    Ok(CompiledWrite::new(
        VariableRef::new(write.path.clone(), low),
        value,
    ))
}

/// Decode a compiled write for differential checks and observers.
pub fn decode_write<S, L, C>(
    controller: &LoweredController<S, L, C>,
    write: &CompiledWrite<C::LowValue>,
) -> Result<ModelWrite<C::ModelValue>, CompileError<OriginError, C::Error>>
where
    C: ControllerCodec,
{
    let variable = controller
        .decode_variable(&write.reference)
        .map_err(CompileError::Origin)?;
    let path = write.reference.path.clone();
    let value = controller
        .decode_value(&path, &write.value)
        .map_err(CompileError::Transform)?;
    Ok(ModelWrite::new(path, variable, value))
}

/// The model variables in an operation's support.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct ModelSupport {
    /// Path and business variable pairs, sorted for deterministic compilation.
    pub variables: BTreeSet<(ControllerPath, ModelVariable)>,
}

impl ModelSupport {
    /// Create an empty support.
    pub fn new() -> Self {
        Self::default()
    }

    /// Add one path-aware model variable.
    pub fn insert(&mut self, path: ControllerPath, variable: ModelVariable) {
        self.variables.insert((path, variable));
    }

    /// The number of distinct path-aware variables.
    pub fn len(&self) -> usize {
        self.variables.len()
    }

    /// Whether the support is empty.
    pub fn is_empty(&self) -> bool {
        self.variables.is_empty()
    }
}

/// The compiled support, keyed by path-aware low variable references.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct CompiledSupport {
    /// The low variable references in deterministic order.
    pub variables: BTreeSet<VariableRef>,
}

impl CompiledSupport {
    /// The number of distinct compiled references.
    pub fn len(&self) -> usize {
        self.variables.len()
    }

    /// Whether the compiled support is empty.
    pub fn is_empty(&self) -> bool {
        self.variables.is_empty()
    }
}

/// Compile every support entry through its own path origin.
pub fn compile_support<S, L, C>(
    controller: &LoweredController<S, L, C>,
    support: &ModelSupport,
) -> Result<CompiledSupport, OriginError> {
    let mut variables = BTreeSet::new();
    for (path, variable) in &support.variables {
        let low = controller.encode_variable(path, *variable)?;
        variables.insert(VariableRef::new(path.clone(), low));
    }
    Ok(CompiledSupport { variables })
}

/// A model-side top-cell domain declaration.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct ModelTopCell<D> {
    /// The path of the top cell.
    pub path: ControllerPath,
    /// The business domain at that cell.
    pub domain: D,
}

impl<D> ModelTopCell<D> {
    /// Declare a model top cell.
    pub fn new(path: ControllerPath, domain: D) -> Self {
        Self { path, domain }
    }
}

/// A compiled top-cell domain declaration.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct CompiledTopCell<D> {
    /// The path of the top cell.
    pub path: ControllerPath,
    /// The encoded low-level domain.
    pub domain: D,
}

/// Compile the domain of a top cell.
pub fn compile_top_cell<S, L, C>(
    controller: &LoweredController<S, L, C>,
    top_cell: &ModelTopCell<C::ModelDomain>,
) -> Result<CompiledTopCell<C::LowDomain>, CompileError<OriginError, C::Error>>
where
    C: ControllerCodec,
{
    let domain = controller
        .encode_domain(&top_cell.path, &top_cell.domain)
        .map_err(CompileError::Transform)?;
    Ok(CompiledTopCell {
        path: top_cell.path.clone(),
        domain,
    })
}

/// Decode a compiled top-cell domain.
pub fn decode_top_cell<S, L, C>(
    controller: &LoweredController<S, L, C>,
    top_cell: &CompiledTopCell<C::LowDomain>,
) -> Result<ModelTopCell<C::ModelDomain>, CompileError<OriginError, C::Error>>
where
    C: ControllerCodec,
{
    let domain = controller
        .decode_domain(&top_cell.path, &top_cell.domain)
        .map_err(CompileError::Transform)?;
    Ok(ModelTopCell::new(top_cell.path.clone(), domain))
}

/// An initial marking indexed by path-aware business variables.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct ModelInitialMarking<V> {
    /// The business assignments.
    pub assignments: BTreeMap<(ControllerPath, ModelVariable), V>,
}

impl<V> Default for ModelInitialMarking<V> {
    fn default() -> Self {
        Self {
            assignments: BTreeMap::new(),
        }
    }
}

impl<V> ModelInitialMarking<V> {
    /// Create an empty initial marking.
    pub fn new() -> Self {
        Self::default()
    }

    /// Add or replace one business assignment.
    pub fn insert(&mut self, path: ControllerPath, variable: ModelVariable, value: V) {
        self.assignments.insert((path, variable), value);
    }

    /// The number of assignments.
    pub fn len(&self) -> usize {
        self.assignments.len()
    }

    /// Whether there are no assignments.
    pub fn is_empty(&self) -> bool {
        self.assignments.is_empty()
    }
}

/// An initial marking indexed by compiled variable references.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct CompiledInitialMarking<V> {
    /// The encoded assignments.
    pub assignments: BTreeMap<VariableRef, V>,
}

impl<V> Default for CompiledInitialMarking<V> {
    fn default() -> Self {
        Self {
            assignments: BTreeMap::new(),
        }
    }
}

impl<V> CompiledInitialMarking<V> {
    /// Create an empty compiled marking.
    pub fn new() -> Self {
        Self::default()
    }

    /// The number of compiled assignments.
    pub fn len(&self) -> usize {
        self.assignments.len()
    }

    /// Whether there are no compiled assignments.
    pub fn is_empty(&self) -> bool {
        self.assignments.is_empty()
    }
}

/// Compile all initial assignments before execution.
pub fn compile_initial_marking<S, L, C>(
    controller: &LoweredController<S, L, C>,
    marking: &ModelInitialMarking<C::ModelValue>,
) -> Result<CompiledInitialMarking<C::LowValue>, CompileError<OriginError, C::Error>>
where
    C: ControllerCodec,
{
    let mut assignments = BTreeMap::new();
    for ((path, variable), value) in &marking.assignments {
        let low = controller
            .encode_variable(path, *variable)
            .map_err(CompileError::Origin)?;
        let reference = VariableRef::new(path.clone(), low);
        let value = controller
            .encode_value(path, value)
            .map_err(CompileError::Transform)?;
        if assignments.insert(reference.clone(), value).is_some() {
            return Err(CompileError::Origin(OriginError::ConflictingLowBinding {
                reference,
            }));
        }
    }
    Ok(CompiledInitialMarking { assignments })
}

/// Decode all initial assignments for differential checks.
pub fn decode_initial_marking<S, L, C>(
    controller: &LoweredController<S, L, C>,
    marking: &CompiledInitialMarking<C::LowValue>,
) -> Result<ModelInitialMarking<C::ModelValue>, CompileError<OriginError, C::Error>>
where
    C: ControllerCodec,
{
    let mut assignments = BTreeMap::new();
    for (reference, value) in &marking.assignments {
        let variable = controller
            .decode_variable(reference)
            .map_err(CompileError::Origin)?;
        let path = reference.path.clone();
        let value = controller
            .decode_value(&path, value)
            .map_err(CompileError::Transform)?;
        if assignments
            .insert((path.clone(), variable), value)
            .is_some()
        {
            return Err(CompileError::Origin(OriginError::ConflictingModelBinding {
                path,
                variable,
            }));
        }
    }
    Ok(ModelInitialMarking { assignments })
}

/// A model-side terminal result.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct ModelTerminalResult<T> {
    /// The path at which the terminal is interpreted.
    pub path: ControllerPath,
    /// The business terminal payload.
    pub terminal: T,
}

impl<T> ModelTerminalResult<T> {
    /// Declare a model terminal result.
    pub fn new(path: ControllerPath, terminal: T) -> Self {
        Self { path, terminal }
    }
}

/// A compiled terminal result.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct CompiledTerminalResult<T> {
    /// The path at which the terminal is interpreted.
    pub path: ControllerPath,
    /// The encoded terminal payload.
    pub terminal: T,
}

/// Compile a terminal result before execution.
pub fn compile_terminal_result<S, L, C>(
    controller: &LoweredController<S, L, C>,
    result: &ModelTerminalResult<C::ModelTerminal>,
) -> Result<CompiledTerminalResult<C::LowTerminal>, CompileError<OriginError, C::Error>>
where
    C: ControllerCodec,
{
    let terminal = controller
        .encode_terminal(&result.path, &result.terminal)
        .map_err(CompileError::Transform)?;
    Ok(CompiledTerminalResult {
        path: result.path.clone(),
        terminal,
    })
}

/// Decode a compiled terminal result.
pub fn decode_terminal_result<S, L, C>(
    controller: &LoweredController<S, L, C>,
    result: &CompiledTerminalResult<C::LowTerminal>,
) -> Result<ModelTerminalResult<C::ModelTerminal>, CompileError<OriginError, C::Error>>
where
    C: ControllerCodec,
{
    let terminal = controller
        .decode_terminal(&result.path, &result.terminal)
        .map_err(CompileError::Transform)?;
    Ok(ModelTerminalResult::new(result.path.clone(), terminal))
}

/// Finite samples used to check every codec direction on one path.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct PathSamples<D, V, T> {
    /// Model domains to roundtrip.
    pub domains: Vec<D>,
    /// Model values to roundtrip.
    pub values: Vec<V>,
    /// Model terminal payloads to roundtrip.
    pub terminals: Vec<T>,
}

impl<D, V, T> PathSamples<D, V, T> {
    /// Build a finite path sample set.
    pub fn new(domains: Vec<D>, values: Vec<V>, terminals: Vec<T>) -> Self {
        Self {
            domains,
            values,
            terminals,
        }
    }
}

/// A failed path roundtrip, including the mismatching sample index.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum PathRoundtripError<O, T> {
    /// Variable origin encoding or decoding failed.
    Origin(O),
    /// A domain, value, or terminal transform failed.
    Transform(T),
    /// The variable origin did not roundtrip.
    VariableMismatch,
    /// A domain did not roundtrip.
    DomainMismatch {
        /// The sample index.
        index: usize,
    },
    /// A value did not roundtrip.
    ValueMismatch {
        /// The sample index.
        index: usize,
    },
    /// A terminal payload did not roundtrip.
    TerminalMismatch {
        /// The sample index.
        index: usize,
    },
}

/// Check variable, domain, value, and terminal roundtrips on one path.
pub fn check_path_roundtrip<S, L, C>(
    controller: &LoweredController<S, L, C>,
    path: &ControllerPath,
    variable: ModelVariable,
    samples: &PathSamples<C::ModelDomain, C::ModelValue, C::ModelTerminal>,
) -> Result<(), PathRoundtripError<OriginError, C::Error>>
where
    C: ControllerCodec,
    C::ModelDomain: PartialEq,
    C::ModelValue: PartialEq,
    C::ModelTerminal: PartialEq,
{
    let low = controller
        .encode_variable(path, variable)
        .map_err(PathRoundtripError::Origin)?;
    let reference = VariableRef::new(path.clone(), low);
    let decoded = controller
        .decode_variable(&reference)
        .map_err(PathRoundtripError::Origin)?;
    if decoded != variable {
        return Err(PathRoundtripError::VariableMismatch);
    }

    for (index, domain) in samples.domains.iter().enumerate() {
        let low = controller
            .encode_domain(path, domain)
            .map_err(PathRoundtripError::Transform)?;
        let decoded = controller
            .decode_domain(path, &low)
            .map_err(PathRoundtripError::Transform)?;
        if &decoded != domain {
            return Err(PathRoundtripError::DomainMismatch { index });
        }
    }
    for (index, value) in samples.values.iter().enumerate() {
        let low = controller
            .encode_value(path, value)
            .map_err(PathRoundtripError::Transform)?;
        let decoded = controller
            .decode_value(path, &low)
            .map_err(PathRoundtripError::Transform)?;
        if &decoded != value {
            return Err(PathRoundtripError::ValueMismatch { index });
        }
    }
    for (index, terminal) in samples.terminals.iter().enumerate() {
        let low = controller
            .encode_terminal(path, terminal)
            .map_err(PathRoundtripError::Transform)?;
        let decoded = controller
            .decode_terminal(path, &low)
            .map_err(PathRoundtripError::Transform)?;
        if &decoded != terminal {
            return Err(PathRoundtripError::TerminalMismatch { index });
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empty_model_support_reports_empty() {
        // Kills the is_empty -> false mutant: an empty support must
        // report empty, not the opposite.
        let support = ModelSupport::new();
        assert!(support.is_empty());
        assert_eq!(support.len(), 0);
        let mut support = ModelSupport::new();
        support.insert(ControllerPath::new(), ModelVariable(0));
        assert!(!support.is_empty());
        assert_eq!(support.len(), 1);
    }

    #[test]
    fn initial_marking_len_counts_assignments() {
        // Kills the len -> 1 mutant: empty is 0, two inserts are 2.
        let mut marking = ModelInitialMarking::<u64>::new();
        assert_eq!(marking.len(), 0);
        assert!(marking.is_empty());
        marking.insert(ControllerPath::new(), ModelVariable(0), 1);
        assert_eq!(marking.len(), 1);
        marking.insert(ControllerPath::new(), ModelVariable(1), 2);
        assert_eq!(marking.len(), 2);
        assert!(!marking.is_empty());
    }
}
