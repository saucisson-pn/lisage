//! lisage-reader: the wire, replay and SVG kernel of the trace
//! (M2-9, issue #21). The wire module writes and reads the English
//! v1 format, one JSON object per line; its gate rejects the foreign
//! French family (v0 to v7) by name (ADR-0104, draft). The replay
//! kernel rebuilds the spans, the fires and the memory states under
//! the invariants: the S channel (one Synthesized per completed
//! visit, memo hits included) and the span discipline. The SVG
//! renderer draws the timeline deterministically from the replay:
//! the front embeds this SVG, it never redoes the layout.

pub mod json;
pub mod replay;
pub mod svg;
pub mod wire;

/// The crate name, pinned so the skeleton test asserts crate behavior.
pub fn crate_name() -> &'static str {
    "lisage-reader"
}

#[cfg(test)]
mod tests {
    use super::crate_name;

    #[test]
    fn pins_crate_name() {
        assert_eq!(crate_name(), "lisage-reader");
    }
}
