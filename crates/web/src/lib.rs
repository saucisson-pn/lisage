//! lisage-web: the axum server crate (born with M1-5) and the public HTTP
//! surface. Skeleton for now: it depends on lisage-core and lisage-reader,
//! never on lisage-backend (see tests/boundary.rs).

#[cfg(test)]
mod tests {
    #[test]
    fn skeleton_compiles() {
        assert_eq!(2 + 2, 4);
    }
}
