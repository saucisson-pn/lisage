use lisage_algebra::lowering::{ControllerCodec, ControllerPath};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum TestError {
    Rejected,
}

#[derive(Clone, Copy, Debug, Default)]
struct XorCodec;

fn codec_mask(path: &ControllerPath) -> u64 {
    path.segments().iter().fold(0x5a, |mask, segment| {
        mask.rotate_left(1) ^ segment.origin.0 ^ segment.low.0
    })
}

fn encode_test(path: &ControllerPath, value: &u64) -> Result<u64, TestError> {
    if *value == 99 {
        return Err(TestError::Rejected);
    }
    Ok(*value ^ codec_mask(path))
}

fn decode_test(path: &ControllerPath, value: &u64) -> Result<u64, TestError> {
    if *value == 99 {
        return Err(TestError::Rejected);
    }
    Ok(*value ^ codec_mask(path))
}

impl ControllerCodec for XorCodec {
    type ModelDomain = u64;
    type LowDomain = u64;
    type ModelValue = u64;
    type LowValue = u64;
    type ModelTerminal = u64;
    type LowTerminal = u64;
    type Error = TestError;

    fn encode_domain(&self, path: &ControllerPath, domain: &u64) -> Result<u64, TestError> {
        encode_test(path, domain)
    }

    fn decode_domain(&self, path: &ControllerPath, domain: &u64) -> Result<u64, TestError> {
        decode_test(path, domain)
    }

    fn encode_value(&self, path: &ControllerPath, value: &u64) -> Result<u64, TestError> {
        encode_test(path, value)
    }

    fn decode_value(&self, path: &ControllerPath, value: &u64) -> Result<u64, TestError> {
        decode_test(path, value)
    }

    fn encode_terminal(&self, path: &ControllerPath, terminal: &u64) -> Result<u64, TestError> {
        encode_test(path, terminal)
    }

    fn decode_terminal(&self, path: &ControllerPath, terminal: &u64) -> Result<u64, TestError> {
        decode_test(path, terminal)
    }
}

mod origin_tests {
    use lisage_algebra::lowering::{
        ControllerOrigin, ControllerPath, LowVariable, ModelVariable, OriginError, PathSegment,
        VariableRef,
    };

    fn path(origin: u64) -> ControllerPath {
        ControllerPath::from_segments(vec![PathSegment::new(
            ModelVariable(origin),
            LowVariable(0),
        )])
    }

    #[test]
    fn inverse_lookup_is_path_aware() {
        let first = path(10);
        let second = path(20);
        let mut origin = ControllerOrigin::new();
        origin
            .bind(first.clone(), ModelVariable(10), LowVariable(0))
            .expect("the first binding is valid");
        origin
            .bind(second.clone(), ModelVariable(20), LowVariable(0))
            .expect("the same low variable is valid on another path");

        assert_eq!(
            origin.decode(&VariableRef::new(first, LowVariable(0))),
            Ok(ModelVariable(10))
        );
        assert_eq!(
            origin.decode(&VariableRef::new(second, LowVariable(0))),
            Ok(ModelVariable(20))
        );
        assert_eq!(origin.len(), 2);
    }

    #[test]
    fn conflicting_and_unknown_bindings_are_typed_errors() {
        let path = path(10);
        let mut origin = ControllerOrigin::new();
        origin
            .bind(path.clone(), ModelVariable(10), LowVariable(0))
            .expect("the first binding is valid");
        assert_eq!(
            origin.bind(path.clone(), ModelVariable(11), LowVariable(0)),
            Err(OriginError::ConflictingLowBinding {
                reference: VariableRef::new(path.clone(), LowVariable(0)),
            })
        );
        assert_eq!(
            origin.bind(path.clone(), ModelVariable(10), LowVariable(1)),
            Err(OriginError::ConflictingModelBinding {
                path: path.clone(),
                variable: ModelVariable(10),
            })
        );
        assert_eq!(
            origin.encode(&path, ModelVariable(99)),
            Err(OriginError::UnknownModelBinding {
                path: path.clone(),
                variable: ModelVariable(99),
            })
        );
        let unknown = VariableRef::new(path.clone(), LowVariable(9));
        assert_eq!(
            origin.decode(&unknown),
            Err(OriginError::UnknownLowBinding { reference: unknown })
        );
        assert_eq!(origin.encode(&path, ModelVariable(10)), Ok(LowVariable(0)));
        assert_eq!(origin.len(), 1);
    }
}

mod operation_tests {
    use super::{TestError, XorCodec, codec_mask};
    use lisage_algebra::lowering::{
        CompileError, CompiledInitialMarking, ControllerOrigin, ControllerPath, LowVariable,
        LoweredController, ModelInitialMarking, ModelRead, ModelSupport, ModelTerminalResult,
        ModelTopCell, ModelVariable, ModelWrite, OriginError, PathRoundtripError, PathSamples,
        PathSegment, VariableRef, check_path_roundtrip, compile_initial_marking, compile_read,
        compile_support, compile_terminal_result, compile_top_cell, compile_write,
        decode_initial_marking, decode_read, decode_terminal_result, decode_top_cell, decode_write,
    };

    fn path(origin: u64) -> ControllerPath {
        ControllerPath::from_segments(vec![PathSegment::new(
            ModelVariable(origin),
            LowVariable(0),
        )])
    }

    fn controller() -> LoweredController<&'static str, &'static str, XorCodec> {
        let mut origin = ControllerOrigin::new();
        for variable in [10, 20] {
            origin
                .bind(path(variable), ModelVariable(variable), LowVariable(0))
                .expect("the path binding is valid");
        }
        LoweredController::new("business", "low", origin, XorCodec)
    }

    #[test]
    fn reads_and_writes_are_compiled_before_execution() {
        let controller = controller();
        let path = path(10);
        let read = ModelRead::new(path.clone(), ModelVariable(10), 7);
        let compiled_read = compile_read(&controller, &read).expect("the read compiles");
        assert_eq!(
            compiled_read.reference,
            VariableRef::new(path.clone(), LowVariable(0))
        );
        assert_eq!(compiled_read.value, 7 ^ codec_mask(&path));
        assert_eq!(decode_read(&controller, &compiled_read), Ok(read));

        let write = ModelWrite::new(path.clone(), ModelVariable(10), 8);
        let compiled_write = compile_write(&controller, &write).expect("the write compiles");
        assert_eq!(
            compiled_write.reference,
            VariableRef::new(path.clone(), LowVariable(0))
        );
        assert_eq!(compiled_write.value, 8 ^ codec_mask(&path));
        assert_eq!(decode_write(&controller, &compiled_write), Ok(write));
    }

    #[test]
    fn support_and_initial_marking_keep_path_context() {
        let controller = controller();
        let empty_support = ModelSupport::new();
        assert_eq!(empty_support.len(), 0);
        assert!(empty_support.is_empty());
        let compiled_empty_support =
            compile_support(&controller, &empty_support).expect("empty support compiles");
        assert_eq!(compiled_empty_support.len(), 0);
        assert!(compiled_empty_support.is_empty());

        let mut support = ModelSupport::new();
        support.insert(path(10), ModelVariable(10));
        support.insert(path(20), ModelVariable(20));
        assert_eq!(support.len(), 2);
        assert!(!support.is_empty());
        let compiled_support = compile_support(&controller, &support).expect("support compiles");
        assert_eq!(compiled_support.len(), 2);
        assert!(!compiled_support.is_empty());
        assert!(
            compiled_support
                .variables
                .contains(&VariableRef::new(path(10), LowVariable(0)))
        );
        assert!(
            compiled_support
                .variables
                .contains(&VariableRef::new(path(20), LowVariable(0)))
        );

        let empty_marking = ModelInitialMarking::<u64>::new();
        assert_eq!(empty_marking.len(), 0);
        assert!(empty_marking.is_empty());
        let mut marking = ModelInitialMarking::new();
        marking.insert(path(10), ModelVariable(10), 7);
        marking.insert(path(20), ModelVariable(20), 8);
        assert_eq!(marking.len(), 2);
        assert!(!marking.is_empty());
        let compiled =
            compile_initial_marking(&controller, &marking).expect("the initial marking compiles");
        assert_eq!(compiled.len(), 2);
        assert!(!compiled.is_empty());
        assert_eq!(decode_initial_marking(&controller, &compiled), Ok(marking));
        let empty = CompiledInitialMarking::<u64>::new();
        assert_eq!(empty.len(), 0);
        assert!(empty.is_empty());
    }

    #[test]
    fn domains_top_cells_and_terminals_have_compiled_counterparts() {
        let controller = controller();
        let path = path(10);
        let top_cell = ModelTopCell::new(path.clone(), 11);
        let compiled = compile_top_cell(&controller, &top_cell).expect("the top cell compiles");
        assert_eq!(compiled.domain, 11 ^ codec_mask(&path));
        assert_eq!(decode_top_cell(&controller, &compiled), Ok(top_cell));

        let terminal = ModelTerminalResult::new(path.clone(), 12);
        let compiled =
            compile_terminal_result(&controller, &terminal).expect("the terminal result compiles");
        assert_eq!(compiled.terminal, 12 ^ codec_mask(&path));
        assert_eq!(decode_terminal_result(&controller, &compiled), Ok(terminal));
    }

    #[test]
    fn compile_errors_preserve_origin_and_transform_causes() {
        let controller = controller();
        let path = path(10);
        let unknown = ModelRead::new(path.clone(), ModelVariable(99), 1);
        assert!(matches!(
            compile_read(&controller, &unknown),
            Err(CompileError::Origin(
                OriginError::UnknownModelBinding { .. }
            ))
        ));
        let rejected = ModelWrite::new(path.clone(), ModelVariable(10), 99);
        assert_eq!(
            compile_write(&controller, &rejected),
            Err(CompileError::Transform(TestError::Rejected))
        );
    }

    #[test]
    fn path_roundtrip_checks_all_codec_boundaries() {
        let controller = controller();
        let path = path(10);
        let samples = PathSamples::new(vec![1, 2], vec![3, 4], vec![5, 6]);
        assert_eq!(
            check_path_roundtrip(&controller, &path, ModelVariable(10), &samples),
            Ok(())
        );
        let rejected = PathSamples::new(vec![], vec![99], vec![]);
        assert_eq!(
            check_path_roundtrip(&controller, &path, ModelVariable(10), &rejected),
            Err(PathRoundtripError::Transform(TestError::Rejected))
        );
        assert_eq!(
            check_path_roundtrip(&controller, &path, ModelVariable(99), &samples),
            Err(PathRoundtripError::Origin(
                OriginError::UnknownModelBinding {
                    path: path.clone(),
                    variable: ModelVariable(99),
                }
            ))
        );
    }
}

mod computation_tests {
    use std::cell::Cell;

    use super::{TestError, XorCodec};
    use lisage_algebra::lowering::{
        CommutationError, ControllerOrigin, ControllerPath, LowVariable, LoweredController,
        ModelComputation, ModelObserver, ModelVariable, OperationError, PathSegment,
        check_commutation, compile_computation, compile_observer,
    };

    fn path() -> ControllerPath {
        ControllerPath::from_segments(vec![PathSegment::new(ModelVariable(10), LowVariable(0))])
    }

    fn controller() -> LoweredController<&'static str, &'static str, XorCodec> {
        let mut origin = ControllerOrigin::new();
        origin
            .bind(path(), ModelVariable(10), LowVariable(0))
            .expect("the binding is valid");
        LoweredController::new("business", "low", origin, XorCodec)
    }

    struct AddOne;

    impl ModelComputation for AddOne {
        type Value = u64;
        type Error = TestError;

        fn compute(&self, value: &u64) -> Result<u64, TestError> {
            if *value == 98 {
                return Err(TestError::Rejected);
            }
            Ok(*value + 1)
        }
    }

    struct FlipFlopping {
        calls: Cell<u64>,
    }

    impl ModelComputation for FlipFlopping {
        type Value = u64;
        type Error = TestError;

        fn compute(&self, value: &u64) -> Result<u64, TestError> {
            self.calls.set(self.calls.get() + 1);
            Ok(*value + self.calls.get())
        }
    }

    struct ObservePlusOne;

    impl ModelObserver for ObservePlusOne {
        type Value = u64;
        type Output = u64;
        type Error = TestError;

        fn observe(&self, value: &u64) -> Result<u64, TestError> {
            if *value == 98 {
                return Err(TestError::Rejected);
            }
            Ok(*value + 1)
        }
    }

    #[test]
    fn computations_commute_with_the_codec() {
        let controller = controller();
        let path = path();
        let compiled = compile_computation(&controller, path.clone(), AddOne);
        let encoded = controller.encode_value(&path, &1).expect("encoding works");
        let expected = controller.encode_value(&path, &2).expect("encoding works");
        assert_eq!(compiled.execute(&encoded), Ok(expected));
        assert_eq!(compiled.path(), &path);
        assert_eq!(compiled.computation().compute(&1), Ok(2));
        assert_eq!(check_commutation(&compiled, &[0, 1, 2]), Ok(()));
    }

    #[test]
    fn computation_errors_keep_their_boundary() {
        let controller = controller();
        let path = path();
        let compiled = compile_computation(&controller, path.clone(), AddOne);
        assert_eq!(
            compiled.execute(&99),
            Err(OperationError::Codec(TestError::Rejected))
        );
        let encoded = controller.encode_value(&path, &98).expect("encoding works");
        assert_eq!(
            compiled.execute(&encoded),
            Err(OperationError::Computation(TestError::Rejected))
        );
        assert_eq!(
            check_commutation(&compiled, &[98]),
            Err(CommutationError::Computation(TestError::Rejected))
        );
        assert_eq!(
            check_commutation(&compiled, &[99]),
            Err(CommutationError::Codec(TestError::Rejected))
        );
    }

    #[test]
    fn commutation_rejects_a_non_deterministic_model_operation() {
        let controller = controller();
        let compiled = compile_computation(
            &controller,
            path(),
            FlipFlopping {
                calls: Cell::new(0),
            },
        );
        assert_eq!(
            check_commutation(&compiled, &[1]),
            Err(CommutationError::Mismatch { index: 0 })
        );
    }

    #[test]
    fn observers_decode_before_observing() {
        let controller = controller();
        let path = path();
        let compiled = compile_observer(&controller, path.clone(), ObservePlusOne);
        let encoded = controller.encode_value(&path, &4).expect("encoding works");
        assert_eq!(compiled.observe(&encoded), Ok(5));
        assert_eq!(compiled.path(), &path);
        assert_eq!(compiled.observer().observe(&4), Ok(5));
        assert_eq!(
            compiled.observe(&99),
            Err(OperationError::Codec(TestError::Rejected))
        );
        let encoded = controller.encode_value(&path, &98).expect("encoding works");
        assert_eq!(
            compiled.observe(&encoded),
            Err(OperationError::Computation(TestError::Rejected))
        );
    }
}

mod optimize_tests {
    use std::cell::Cell;

    use super::{TestError, XorCodec};
    use lisage_algebra::lowering::{
        ControllerCandidate, ControllerOrigin, LiveNodes, LoweredController, LoweringMode,
        OptimizationError, SharingMetric, UniqueTableHits, select_candidate,
    };

    type TestController = LoweredController<&'static str, &'static str, XorCodec>;

    fn controller(target: &'static str) -> TestController {
        LoweredController::new("business", target, ControllerOrigin::new(), XorCodec)
    }

    fn candidate(
        rank: usize,
        target: &'static str,
    ) -> ControllerCandidate<&'static str, &'static str, XorCodec> {
        ControllerCandidate::new(rank, controller(target))
    }

    struct TargetMetric {
        calls: Cell<usize>,
    }

    impl SharingMetric<&'static str, &'static str, XorCodec> for TargetMetric {
        type Score = LiveNodes;
        type Error = TestError;

        fn measure(&self, candidate: &TestController) -> Result<LiveNodes, TestError> {
            self.calls.set(self.calls.get() + 1);
            match *candidate.target() {
                "error" => Err(TestError::Rejected),
                "canonical" => Ok(LiveNodes(5)),
                _ => Ok(LiveNodes(1)),
            }
        }
    }

    #[test]
    fn disabled_returns_canonical_without_reading_candidates_or_metric() {
        let metric = TargetMetric {
            calls: Cell::new(0),
        };
        let selected = select_candidate(
            LoweringMode::Disabled,
            controller("canonical"),
            vec![candidate(0, "duplicate"), candidate(0, "duplicate")],
            &metric,
        )
        .expect("disabled mode cannot fail");
        assert_eq!(selected.target(), &"canonical");
        assert_eq!(metric.calls.get(), 0);
    }

    #[test]
    fn enabled_breaks_score_ties_by_rank() {
        let metric = TargetMetric {
            calls: Cell::new(0),
        };
        let first = candidate(1, "first");
        assert_eq!(first.rank(), 1);
        assert_eq!(first.controller().target(), &"first");
        let selected = select_candidate(
            LoweringMode::Enabled,
            controller("canonical"),
            vec![candidate(2, "second"), first],
            &metric,
        )
        .expect("the candidates have distinct ranks");
        assert_eq!(selected.target(), &"first");
        assert_eq!(metric.calls.get(), 3);
        assert!(UniqueTableHits(1) < UniqueTableHits(2));
    }

    #[test]
    fn duplicate_ranks_are_rejected_before_measurement() {
        let metric = TargetMetric {
            calls: Cell::new(0),
        };
        let result = select_candidate(
            LoweringMode::Enabled,
            controller("canonical"),
            vec![candidate(0, "duplicate")],
            &metric,
        );
        assert_eq!(
            result.err(),
            Some(OptimizationError::DuplicateRank { rank: 0 })
        );
        assert_eq!(metric.calls.get(), 0);
    }

    #[test]
    fn metric_failures_are_preserved() {
        let metric = TargetMetric {
            calls: Cell::new(0),
        };
        let result = select_candidate(
            LoweringMode::Enabled,
            controller("canonical"),
            vec![candidate(1, "error")],
            &metric,
        );
        assert_eq!(
            result.err(),
            Some(OptimizationError::Metric(TestError::Rejected))
        );
        assert_eq!(metric.calls.get(), 2);
    }
}

mod plan_tests {
    use lisage_algebra::lowering::{
        ControllerCodec, ControllerOrigin, ControllerPath, ControllerPlan, IdentityCodec,
        LowVariable, LoweredController, LoweringMode, ModelVariable, PathSegment, VariableRef,
    };

    fn path() -> ControllerPath {
        ControllerPath::from_segments(vec![PathSegment::new(ModelVariable(10), LowVariable(0))])
    }

    fn lowered() -> LoweredController<&'static str, &'static str, IdentityCodec<u64, u64, u64>> {
        let mut origin = ControllerOrigin::new();
        origin
            .bind(path(), ModelVariable(10), LowVariable(0))
            .expect("the binding is valid");
        LoweredController::new("business", "low", origin, IdentityCodec::new())
    }

    #[test]
    fn lowered_controller_retains_source_target_and_codec() {
        let path = path();
        let lowered = lowered();
        assert_eq!(lowered.source(), &"business");
        assert_eq!(lowered.target(), &"low");
        assert_eq!(lowered.origin().len(), 1);
        assert_eq!(
            lowered.encode_variable(&path, ModelVariable(10)),
            Ok(LowVariable(0))
        );
        assert_eq!(
            lowered.decode_variable(&VariableRef::new(path.clone(), LowVariable(0))),
            Ok(ModelVariable(10))
        );
        assert_eq!(lowered.encode_domain(&path, &7), Ok(7));
        assert_eq!(lowered.decode_domain(&path, &7), Ok(7));
        assert_eq!(lowered.encode_value(&path, &7), Ok(7));
        assert_eq!(lowered.decode_value(&path, &7), Ok(7));
        assert_eq!(lowered.encode_terminal(&path, &3), Ok(3));
        assert_eq!(lowered.decode_terminal(&path, &3), Ok(3));

        let (source, target, origin, codec) = lowered.into_parts();
        assert_eq!(source, "business");
        assert_eq!(target, "low");
        assert_eq!(origin.len(), 1);
        assert_eq!(codec.encode_value(&path, &7), Ok(7));
    }

    #[test]
    fn identity_and_disabled_are_the_defaults() {
        let plan: ControllerPlan<u64, u64, IdentityCodec<u64, u64, u64>> =
            ControllerPlan::default();
        assert!(plan.is_identity());
        assert_eq!(plan.source(), &0);
        assert!(plan.lowered().is_none());
        assert_eq!(LoweringMode::default(), LoweringMode::Disabled);

        let identity = ControllerPlan::<u64, u64, IdentityCodec<u64, u64, u64>>::identity(7);
        assert_eq!(identity.source(), &7);
        let lowered = ControllerPlan::Lowered(lowered());
        assert!(!lowered.is_identity());
        assert_eq!(lowered.source(), &"business");
        assert!(lowered.lowered().is_some());
    }
}
