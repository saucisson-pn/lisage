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
