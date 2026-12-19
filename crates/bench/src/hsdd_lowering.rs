//! Typed lowering for the four-place HSDD bench controller.
//!
//! The business places are absolute walk addresses. The lowered variable
//! is relative to the terminal end of its four-place module: zero is the
//! fork immediately above the terminal, and three is the thinking place.
//! The legacy node key is the reverse slot, so this adapter preserves the
//! existing representation instead of silently changing the fold.

use std::collections::BTreeSet;
use std::convert::Infallible;

use lisage_core::lowering::{
    CompileError, CompiledSupport, CompiledTopCell, ControllerOrigin, ControllerPath, ControllerPlan,
    IdentityCodec, LowVariable, LoweredController, ModelInitialMarking, ModelRead, ModelSupport,
    ModelTopCell, ModelVariable, ModelWrite, OriginError, PathSegment, VariableRef,
    compile_initial_marking, compile_read, compile_support, compile_top_cell, compile_write,
};

/// The number of binary places in one philosopher module.
pub const PLACES_PER_CELL: u64 = 4;

/// Reads accept sets, while writes are represented by singleton sets so
/// both directions use the same typed codec boundary.
pub type PlaceValues = BTreeSet<u64>;

/// The identity domain, value, and terminal codec of this representation.
pub type FoldCodec = IdentityCodec<u64, PlaceValues, u64>;

/// The business controller retained by the lowering.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ModelController {
    /// The number of philosopher cells.
    pub cells: u64,
}

/// The low-level controller retained by the lowering.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct LowController {
    /// The number of philosopher cells.
    pub cells: u64,
}

/// The source-retaining controller used by the bench adapter.
pub type FoldController = LoweredController<ModelController, LowController, FoldCodec>;

/// The optional plan around the same source and target controller types.
pub type FoldPlan = ControllerPlan<ModelController, LowController, FoldCodec>;

/// A failure while constructing or compiling the HSDD lowering.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum FoldError {
    /// A generic operation compiler rejected a declaration.
    Compile(CompileError<OriginError, Infallible>),
    /// A variable origin lookup failed.
    Origin(OriginError),
    /// A reference is outside the four relative module variables.
    InvalidRelativeVariable {
        /// The offending reference.
        reference: VariableRef,
    },
    /// A reference path does not belong to its decoded business place.
    PathMismatch {
        /// The offending reference.
        reference: VariableRef,
        /// The path required by the decoded place.
        expected: ControllerPath,
    },
    /// A reference does not preserve the legacy module slot.
    RepresentationMismatch {
        /// The offending reference.
        reference: VariableRef,
        /// The decoded business place.
        model: ModelVariable,
    },
    /// An operation has no declared support.
    EmptySupport,
    /// A write does not assign exactly one value.
    NonSingletonWrite {
        /// The reference of the invalid write.
        reference: VariableRef,
    },
}

impl From<CompileError<OriginError, Infallible>> for FoldError {
    fn from(error: CompileError<OriginError, Infallible>) -> Self {
        Self::Compile(error)
    }
}

impl From<OriginError> for FoldError {
    fn from(error: OriginError) -> Self {
        Self::Origin(error)
    }
}

/// Build the terminal-to-root path enclosing a cell.
///
/// The deepest segment has relative variable zero. Each following segment
/// moves one level toward the root and increments that relative variable.
pub fn cell_path(cell: u64) -> ControllerPath {
    let mut segments = Vec::new();
    for origin in (0..=cell).rev() {
        segments.push(PathSegment::new(
            ModelVariable(origin),
            LowVariable(cell - origin),
        ));
    }
    ControllerPath::from_segments(segments)
}

/// Return the legacy absolute cell of a business place.
pub fn legacy_cell(place: u64) -> u64 {
    place / PLACES_PER_CELL
}

/// Return the legacy top-down slot of a business place.
///
/// This is a compatibility address for the existing node keys, not the
/// terminal-relative variable produced by the lowering.
pub fn legacy_slot(place: u64) -> u64 {
    place % PLACES_PER_CELL
}

/// Build the path enclosing an absolute business place.
pub fn place_path(place: u64) -> ControllerPath {
    cell_path(legacy_cell(place))
}

/// Construct the bijective origin map of a philosopher controller.
pub fn controller(cells: u64) -> Result<FoldController, FoldError> {
    let mut origin = ControllerOrigin::new();
    for cell in 0..cells {
        let path = cell_path(cell);
        for offset in 0..PLACES_PER_CELL {
            let place = cell * PLACES_PER_CELL + offset;
            let low = LowVariable(PLACES_PER_CELL - 1 - offset);
            origin.bind(path.clone(), ModelVariable(place), low)?;
        }
    }
    Ok(LoweredController::new(
        ModelController { cells },
        LowController { cells },
        origin,
        IdentityCodec::new(),
    ))
}

/// A compiled absolute address and its path-aware relative reference.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct PlaceAddress {
    /// The path-aware lowered variable.
    pub reference: VariableRef,
    /// The absolute place used to walk the legacy controller.
    pub walk: u64,
    /// The absolute hierarchical cell containing the place.
    pub cell: u64,
    /// The legacy top-down slot stored in a flat node key.
    pub slot: u64,
}

impl PlaceAddress {
    /// Recover an execution address at compile time, never during a read or
    /// write. The inverse lookup includes the complete path.
    pub fn from_reference(
        controller: &FoldController,
        reference: &VariableRef,
    ) -> Result<Self, FoldError> {
        let model = controller.decode_variable(reference)?;
        let expected = place_path(model.0);
        if reference.path != expected {
            return Err(FoldError::PathMismatch {
                reference: reference.clone(),
                expected,
            });
        }
        if reference.variable.0 >= PLACES_PER_CELL {
            return Err(FoldError::InvalidRelativeVariable {
                reference: reference.clone(),
            });
        }
        let slot = PLACES_PER_CELL - 1 - reference.variable.0;
        if slot != legacy_slot(model.0) {
            return Err(FoldError::RepresentationMismatch {
                reference: reference.clone(),
                model,
            });
        }
        Ok(Self {
            reference: reference.clone(),
            walk: model.0,
            cell: legacy_cell(model.0),
            slot,
        })
    }
}

/// A read whose origin and value transforms have already been applied.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CompiledPlaceRead {
    /// The compiled execution address.
    pub address: PlaceAddress,
    /// The encoded accepted values.
    pub values: PlaceValues,
}

/// A write whose origin and value transforms have already been applied.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CompiledPlaceWrite {
    /// The compiled execution address.
    pub address: PlaceAddress,
    /// The encoded singleton assignment.
    pub values: PlaceValues,
    /// The single assigned value, validated during compilation.
    pub value: u64,
}

impl CompiledPlaceWrite {
    fn new(address: PlaceAddress, values: PlaceValues) -> Result<Self, FoldError> {
        if values.len() != 1 {
            return Err(FoldError::NonSingletonWrite {
                reference: address.reference.clone(),
            });
        }
        let value = *values.iter().next().expect("singleton checked above");
        Ok(Self {
            address,
            values,
            value,
        })
    }
}

/// An operation compiled before execution.
#[derive(Clone, Debug)]
pub struct CompiledOperation {
    /// The compiled reads, in their declared order.
    pub reads: Vec<CompiledPlaceRead>,
    /// The compiled writes, in their declared order.
    pub writes: Vec<CompiledPlaceWrite>,
    /// The path-aware compiled support.
    pub support: CompiledSupport,
    /// The same support as execution addresses, sorted by walk address.
    pub addresses: Vec<PlaceAddress>,
    /// The compiled top-cell domain.
    pub top_cell: CompiledTopCell<u64>,
    cells: u64,
}

impl CompiledOperation {
    /// Whether the compiled support spans the ring seam.
    pub fn is_wrap(&self) -> bool {
        let first = self.addresses.first().expect("non-empty support");
        let last = self.addresses.last().expect("non-empty support");
        first.cell == 0 && last.cell == self.cells - 1
    }
}

/// Compile reads, writes, support, and top cell through the retained plan.
pub fn compile_operation(
    controller: &FoldController,
    reads: &[(u64, PlaceValues)],
    writes: &[(u64, u64)],
) -> Result<CompiledOperation, FoldError> {
    let mut compiled_reads = Vec::with_capacity(reads.len());
    let mut support_model = ModelSupport::new();
    for (place, values) in reads {
        let path = place_path(*place);
        let variable = ModelVariable(*place);
        let compiled = compile_read(
            controller,
            &ModelRead::new(path.clone(), variable, values.clone()),
        )?;
        let address = PlaceAddress::from_reference(controller, &compiled.reference)?;
        compiled_reads.push(CompiledPlaceRead {
            address,
            values: compiled.value,
        });
        support_model.insert(path, variable);
    }

    let mut compiled_writes = Vec::with_capacity(writes.len());
    for (place, value) in writes {
        let path = place_path(*place);
        let variable = ModelVariable(*place);
        let compiled = compile_write(
            controller,
            &ModelWrite::new(path.clone(), variable, BTreeSet::from([*value])),
        )?;
        let address = PlaceAddress::from_reference(controller, &compiled.reference)?;
        compiled_writes.push(CompiledPlaceWrite::new(address, compiled.value)?);
        support_model.insert(path, variable);
    }

    let support = compile_support(controller, &support_model)?;
    let mut addresses = support
        .variables
        .iter()
        .map(|reference| PlaceAddress::from_reference(controller, reference))
        .collect::<Result<Vec<_>, _>>()?;
    addresses.sort_by_key(|address| address.walk);
    let top = addresses
        .iter()
        .map(|address| address.cell)
        .min()
        .ok_or(FoldError::EmptySupport)?;
    let top_cell = compile_top_cell(controller, &ModelTopCell::new(cell_path(top), top))?;
    Ok(CompiledOperation {
        reads: compiled_reads,
        writes: compiled_writes,
        support,
        addresses,
        top_cell,
        cells: controller.source().cells,
    })
}

/// The initial marking compiled into executable place addresses.
#[derive(Clone, Debug)]
pub struct CompiledMarking {
    /// One singleton write per absolute place, sorted by walk address.
    pub places: Vec<CompiledPlaceWrite>,
}

/// Compile the philosophers initial marking before execution.
pub fn initial_marking(controller: &FoldController) -> Result<CompiledMarking, FoldError> {
    let mut model = ModelInitialMarking::new();
    for cell in 0..controller.source().cells {
        for offset in 0..PLACES_PER_CELL {
            let place = cell * PLACES_PER_CELL + offset;
            let value = if offset == 0 || offset == PLACES_PER_CELL - 1 {
                1
            } else {
                0
            };
            model.insert(
                place_path(place),
                ModelVariable(place),
                BTreeSet::from([value]),
            );
        }
    }
    let compiled = compile_initial_marking(controller, &model)?;
    let mut places = compiled
        .assignments
        .into_iter()
        .map(|(reference, values)| {
            let address = PlaceAddress::from_reference(controller, &reference)?;
            CompiledPlaceWrite::new(address, values)
        })
        .collect::<Result<Vec<_>, _>>()?;
    places.sort_by_key(|place| place.address.walk);
    Ok(CompiledMarking { places })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn paths_are_terminal_to_root_and_inverse_is_path_aware() {
        let controller = controller(3).expect("valid controller");
        let first = place_path(0);
        let second = place_path(4);
        assert_eq!(first.segments().len(), 1);
        assert_eq!(second.segments().len(), 2);
        assert_eq!(
            second.segments()[0],
            PathSegment::new(ModelVariable(1), LowVariable(0))
        );
        assert_eq!(
            second.segments()[1],
            PathSegment::new(ModelVariable(0), LowVariable(1))
        );
        let first_ref = VariableRef::new(first, LowVariable(3));
        let second_ref = VariableRef::new(second, LowVariable(3));
        assert_eq!(controller.decode_variable(&first_ref), Ok(ModelVariable(0)));
        assert_eq!(
            controller.decode_variable(&second_ref),
            Ok(ModelVariable(4))
        );
    }

    #[test]
    fn relative_variables_preserve_every_legacy_slot() {
        let controller = controller(4).expect("valid controller");
        for place in 0..16 {
            let path = place_path(place);
            let low = controller
                .encode_variable(&path, ModelVariable(place))
                .expect("bound place");
            let reference = VariableRef::new(path, low);
            let address = PlaceAddress::from_reference(&controller, &reference)
                .expect("valid compiled address");
            assert_eq!(low.0, PLACES_PER_CELL - 1 - place % PLACES_PER_CELL);
            assert_eq!(address.walk, place);
            assert_eq!(address.cell, place / PLACES_PER_CELL);
            assert_eq!(address.slot, place % PLACES_PER_CELL);
        }
    }

    #[test]
    fn operations_compile_support_and_top_cell_before_execution() {
        let controller = controller(3).expect("valid controller");
        let compiled = compile_operation(
            &controller,
            &[(0, BTreeSet::from([1])), (5, BTreeSet::from([0, 1]))],
            &[(1, 0), (6, 1)],
        )
        .expect("valid operation");
        assert_eq!(compiled.reads.len(), 2);
        assert_eq!(compiled.writes.len(), 2);
        assert_eq!(compiled.support.len(), 4);
        assert_eq!(compiled.addresses.len(), 4);
        assert_eq!(compiled.top_cell.domain, 0);
        assert!(!compiled.is_wrap());
        assert_eq!(compiled.writes[0].value, 0);
        assert_eq!(compiled.writes[1].value, 1);
    }

    #[test]
    fn wrap_uses_the_compiled_absolute_addresses() {
        let controller = controller(3).expect("valid controller");
        let compiled = compile_operation(
            &controller,
            &[(0, BTreeSet::from([1])), (11, BTreeSet::from([1]))],
            &[],
        )
        .expect("valid operation");
        assert_eq!(compiled.top_cell.domain, 0);
        assert!(compiled.is_wrap());
    }

    #[test]
    fn initial_marking_is_compiled_for_every_place() {
        let controller = controller(2).expect("valid controller");
        let marking = initial_marking(&controller).expect("valid marking");
        assert_eq!(marking.places.len(), 8);
        for (index, place) in marking.places.iter().enumerate() {
            assert_eq!(place.address.walk, index as u64);
            let offset = index as u64 % PLACES_PER_CELL;
            let expected = if offset == 0 || offset == 3 { 1 } else { 0 };
            assert_eq!(place.value, expected);
            assert_eq!(place.values, BTreeSet::from([expected]));
        }
    }
}
