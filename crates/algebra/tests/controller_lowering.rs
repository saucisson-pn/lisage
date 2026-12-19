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
            Err(OriginError::UnknownLowBinding {
                reference: unknown,
            })
        );
        assert_eq!(origin.encode(&path, ModelVariable(10)), Ok(LowVariable(0)));
        assert_eq!(origin.len(), 1);
    }
}

mod plan_tests {
    use lisage_algebra::lowering::{
        ControllerCodec, ControllerOrigin, ControllerPath, ControllerPlan, IdentityCodec,
        LowVariable, LoweredController, LoweringMode, ModelVariable, PathSegment, VariableRef,
    };

    fn path() -> ControllerPath {
        ControllerPath::from_segments(vec![PathSegment::new(
            ModelVariable(10),
            LowVariable(0),
        )])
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
