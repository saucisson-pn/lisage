//! Pins the "Proposed daily tests" section of the pull request template
//! (M1-11): the verdict flow is documented there, recorded through the
//! store (durable), and a refusal requires a reason plus a correction
//! issue. The test fails if the section silently vanishes from the
//! template.

use std::path::PathBuf;

const SECTION_HEADING: &str = "## Proposed daily tests";
const NEXT_HEADING: &str = "## Judgement calls";
const REQUIRED_PHRASES: [&str; 4] = [
    "Store::record_verdict",
    "Store::list_verdicts",
    "StoreError::InvalidData",
    "correction issue",
];

fn template_text() -> String {
    let root =
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../.github/PULL_REQUEST_TEMPLATE.md");
    std::fs::read_to_string(&root)
        .unwrap_or_else(|error| panic!("read {}: {error}", root.display()))
}

#[test]
fn proposed_daily_tests_section_is_present_and_names_the_store_flow() {
    let template = template_text();
    let start = template
        .find(SECTION_HEADING)
        .unwrap_or_else(|| panic!("missing {SECTION_HEADING:?} in the PR template"));
    let end = template
        .find(NEXT_HEADING)
        .unwrap_or_else(|| panic!("{SECTION_HEADING:?} is not closed by {NEXT_HEADING:?}"));
    // Match across line wraps: collapse whitespace before comparing.
    let section = template[start..end]
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    for phrase in REQUIRED_PHRASES {
        assert!(
            section.contains(phrase),
            "{phrase:?} missing from {SECTION_HEADING:?}"
        );
    }
}
