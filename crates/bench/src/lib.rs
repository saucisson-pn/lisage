//! lisage-bench: differential harness, PBT, corpus benches, BDD witnesses.

pub mod forms;
pub mod philosophers;
pub mod window;

/// The crate name, pinned so the skeleton test asserts crate behavior.
pub fn crate_name() -> &'static str {
    "lisage-bench"
}

#[cfg(test)]
mod tests {
    use super::crate_name;

    #[test]
    fn pins_crate_name() {
        assert_eq!(crate_name(), "lisage-bench");
    }
}
