//! Path-aware, source-retaining controller lowering.
//!
//! A low variable is meaningful only together with its controller path.
//! The origin map therefore has no global `LowVariable -> ModelVariable`
//! inverse. Paths are ordered from a terminal toward the root, which makes
//! the reference variable zero the variable immediately above a terminal.

mod computation;
mod operation;
mod optimize;
mod plan;

pub use computation::*;
pub use operation::*;
pub use optimize::*;
pub use plan::*;

use std::collections::BTreeMap;

/// A variable in the business controller.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub struct ModelVariable(pub u64);

/// A variable in the lowered controller.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub struct LowVariable(pub u64);

/// One path segment, retaining both sides of a variable renaming.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub struct PathSegment {
    /// The business variable from which this segment originates.
    pub origin: ModelVariable,
    /// The variable used by the lowered controller on this path.
    pub low: LowVariable,
}

impl PathSegment {
    /// Build a path segment from its origin and lowered variable.
    pub fn new(origin: ModelVariable, low: LowVariable) -> Self {
        Self { origin, low }
    }
}

/// A controller path ordered from a terminal toward the root.
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Debug, Default)]
pub struct ControllerPath {
    segments: Vec<PathSegment>,
}

impl ControllerPath {
    /// The empty path, used at a terminal with no enclosing segment.
    pub fn new() -> Self {
        Self::default()
    }

    /// Build a path from terminal-to-root segments.
    pub fn from_segments(segments: Vec<PathSegment>) -> Self {
        Self { segments }
    }

    /// Append a segment farther from the terminal.
    pub fn push(&mut self, segment: PathSegment) {
        self.segments.push(segment);
    }

    /// The terminal-to-root segments.
    pub fn segments(&self) -> &[PathSegment] {
        &self.segments
    }

    /// The number of segments in the path.
    pub fn len(&self) -> usize {
        self.segments.len()
    }

    /// Whether the path has no segment.
    pub fn is_empty(&self) -> bool {
        self.segments.is_empty()
    }
}

impl FromIterator<PathSegment> for ControllerPath {
    fn from_iter<T: IntoIterator<Item = PathSegment>>(iter: T) -> Self {
        Self::from_segments(iter.into_iter().collect())
    }
}

/// A low variable together with the path that gives it meaning.
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub struct VariableRef {
    /// The terminal-to-root path of the reference.
    pub path: ControllerPath,
    /// The variable relative to that path.
    pub variable: LowVariable,
}

impl VariableRef {
    /// Build a path-aware variable reference.
    pub fn new(path: ControllerPath, variable: LowVariable) -> Self {
        Self { path, variable }
    }
}

/// Typed failures of the bidirectional variable origin map.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum OriginError {
    /// One path and model variable were bound to two low variables.
    ConflictingModelBinding {
        /// The path of the conflicting binding.
        path: ControllerPath,
        /// The model variable of the conflicting binding.
        variable: ModelVariable,
    },
    /// One path and low variable were bound to two model variables.
    ConflictingLowBinding {
        /// The path-aware low reference of the conflicting binding.
        reference: VariableRef,
    },
    /// No forward binding exists for the requested model variable.
    UnknownModelBinding {
        /// The path of the requested binding.
        path: ControllerPath,
        /// The requested model variable.
        variable: ModelVariable,
    },
    /// No inverse binding exists for the requested low reference.
    UnknownLowBinding {
        /// The requested path-aware low reference.
        reference: VariableRef,
    },
}

/// The forward and inverse variable bindings of a lowered controller.
///
/// Both maps are keyed by path. Equal low variables on different paths are
/// valid and remain distinct during inverse lookup.
#[derive(Clone, Debug, Default)]
pub struct ControllerOrigin {
    forward: BTreeMap<(ControllerPath, ModelVariable), LowVariable>,
    reverse: BTreeMap<VariableRef, ModelVariable>,
}

impl ControllerOrigin {
    /// Create an empty origin map.
    pub fn new() -> Self {
        Self::default()
    }

    /// Add one bijective binding on one path.
    pub fn bind(
        &mut self,
        path: ControllerPath,
        model: ModelVariable,
        low: LowVariable,
    ) -> Result<(), OriginError> {
        let forward_key = (path.clone(), model);
        if let Some(existing) = self.forward.get(&forward_key) {
            if *existing != low {
                return Err(OriginError::ConflictingModelBinding {
                    path: path.clone(),
                    variable: model,
                });
            }
        }

        let reference = VariableRef::new(path.clone(), low);
        if let Some(existing) = self.reverse.get(&reference) {
            if *existing != model {
                return Err(OriginError::ConflictingLowBinding {
                    reference: reference.clone(),
                });
            }
        }

        self.forward.insert(forward_key, low);
        self.reverse.insert(reference, model);
        Ok(())
    }

    /// Encode a model variable on a particular path.
    pub fn encode(
        &self,
        path: &ControllerPath,
        model: ModelVariable,
    ) -> Result<LowVariable, OriginError> {
        self.forward
            .get(&(path.clone(), model))
            .copied()
            .ok_or_else(|| OriginError::UnknownModelBinding {
                path: path.clone(),
                variable: model,
            })
    }

    /// Decode a low variable using its path, never a global inverse.
    pub fn decode(&self, reference: &VariableRef) -> Result<ModelVariable, OriginError> {
        self.reverse
            .get(reference)
            .copied()
            .ok_or_else(|| OriginError::UnknownLowBinding {
                reference: reference.clone(),
            })
    }

    /// The number of path-specific forward bindings.
    pub fn len(&self) -> usize {
        self.forward.len()
    }

    /// Whether no variable binding is declared.
    pub fn is_empty(&self) -> bool {
        self.forward.is_empty()
    }
}
