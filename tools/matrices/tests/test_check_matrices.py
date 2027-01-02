"""Tests of the matrix CI control (stdlib unittest).

Fixtures are small matrix documents written in temporary directories:
one valid pair (green), and one deliberately broken variant per rule
(missing field, empty value, bad status, duplicate identifier,
malformed canonical identifier, malformed section header, missing
file) - each must fail closed.
"""

from __future__ import annotations

import sys
import tempfile
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[3]))

from tools.matrices.src.check_matrices import (
    FAMILY_HEADER_PATTERN,
    REQUIRED_INITIAL_COUNTEREXAMPLE_IDENTIFIERS,
    REQUIRED_INITIAL_COVERAGE_IDENTIFIERS,
    MatrixError,
    check_matrices,
    main,
    parse_matrix,
)

# Deliberately independent of the production tuples: removing a production
# field must not silently remove it from these fixtures and their tests.
TEST_COVERAGE_FIELDS = (
    "Representation",
    "Reduction",
    "Reconstruction",
    "Canonicity",
    "Contexts",
    "Source",
    "Counterexample",
    "Status",
)
TEST_REDUCTION_FIELDS = (
    "Semantic condition",
    "Family or controller",
    "Representation",
    "Reconstruction",
    "Canonicity",
    "Context and propagation",
    "Implementation",
    "Positive test",
    "Negative test",
    "Counterexample",
    "Mutation",
    "Trace",
    "Parameter functions",
    "Reversibility",
    "Operations",
    "Measurements",
    "Status",
)

VALID_FAMILY_REFERENCE = "binary decision diagram (`bdd__reference_to_be_verified`)"

VALID_COVERAGE = """# Structural coverage matrix

Preamble prose, ignored by the parser.

## Family: binary decision diagram (`bdd__reference_to_be_verified`)

- **Representation**: nodes and arcs explicit.
- **Reduction**: ordered instantiation.
- **Reconstruction**: recoverable initial data.
- **Canonicity**: proved in all contexts.
- **Contexts**: variable order.
- **Source**: https://example.invalid/paper.pdf
- **Counterexample**: rule-pair tests.
- **Status**: to-be-specified
"""

VALID_REDUCTION = f"""# Reduction matrix

## Reduction: sharing

- **Semantic condition**: denotation preserved.
- **Family or controller**: {VALID_FAMILY_REFERENCE}.
- **Representation**: isomorphic subgraphs shared.
- **Reconstruction**: recoverable.
- **Canonicity**: sharing correctness in all contexts.
- **Context and propagation**: shared roots.
- **Implementation**: tools example.
- **Positive test**: catalog case.
- **Negative test**: catalog case.
- **Counterexample**: boundary case.
- **Mutation**: test fails when disabled.
- **Trace**: before/after event.
- **Parameter functions**: signatures and versions.
- **Reversibility**: static and dynamic control.
- **Operations**: adapted path and fallback.
- **Measurements**: cost/benefit record.
- **Status**: to-be-specified
"""


def coverage_document(
    *,
    status: str = "to-be-specified",
    identifier: str = "bdd__reference_to_be_verified",
    omit_field: str | None = None,
) -> str:
    """Build a coverage document, optionally broken in one precise way."""
    lines = ["# Structural coverage matrix", ""]
    lines.append(f"## Family: binary decision diagram (`{identifier}`)")
    lines.append("")
    for name in TEST_COVERAGE_FIELDS:
        if name == omit_field:
            continue
        value = status if name == "Status" else f"value of {name}"
        lines.append(f"- **{name}**: {value}")
    return "\n".join(lines) + "\n"


def reduction_document(
    *, omit_field: str | None = None, status: str = "to-be-specified"
) -> str:
    """Build a reduction document, optionally missing one field."""
    lines = ["# Reduction matrix", "", "## Reduction: sharing", ""]
    for name in TEST_REDUCTION_FIELDS:
        if name == omit_field:
            continue
        if name == "Status":
            value = status
        elif name == "Family or controller":
            value = VALID_FAMILY_REFERENCE
        else:
            value = f"value of {name}"
        lines.append(f"- **{name}**: {value}")
    return "\n".join(lines) + "\n"


class MatrixControlTest(unittest.TestCase):
    """Every rule of the control, exercised on fixture documents."""

    def setUp(self) -> None:
        self.temporary_directory = tempfile.TemporaryDirectory()
        self.addCleanup(self.temporary_directory.cleanup)
        self.root = Path(self.temporary_directory.name)
        self.coverage = self.root / "structural-coverage-matrix.md"
        self.reduction = self.root / "reduction-matrix.md"

    def write_pair(self, *, coverage: str, reduction: str) -> None:
        self.coverage.write_text(coverage, encoding="utf-8")
        self.reduction.write_text(reduction, encoding="utf-8")

    def errors(self) -> list[str]:
        return check_matrices(
            coverage_path=self.coverage,
            reduction_path=self.reduction,
            required_coverage_identifiers=frozenset(),
        )

    def test_accepts_a_valid_pair(self) -> None:
        self.write_pair(coverage=VALID_COVERAGE, reduction=VALID_REDUCTION)
        self.assertEqual(self.errors(), [])

    def test_accepts_multi_line_field_values(self) -> None:
        self.write_pair(
            coverage=VALID_COVERAGE.replace(
                "- **Representation**: nodes and arcs explicit.",
                "- **Representation**: nodes and arcs\n  explicit, continued.",
            ),
            reduction=VALID_REDUCTION,
        )
        self.assertEqual(self.errors(), [])

    def test_rejects_a_missing_required_field(self) -> None:
        self.write_pair(
            coverage=coverage_document(omit_field="Canonicity"),
            reduction=VALID_REDUCTION,
        )
        self.assertTrue(any("Canonicity" in error for error in self.errors()))

    def test_every_required_field_is_individually_required(self) -> None:
        for field in TEST_COVERAGE_FIELDS:
            with self.subTest(matrix="coverage", field=field):
                self.write_pair(
                    coverage=coverage_document(omit_field=field),
                    reduction=VALID_REDUCTION,
                )
                self.assertTrue(
                    any(
                        f"missing or empty field {field!r}" in error
                        for error in self.errors()
                    )
                )
        for field in TEST_REDUCTION_FIELDS:
            with self.subTest(matrix="reduction", field=field):
                self.write_pair(
                    coverage=VALID_COVERAGE,
                    reduction=reduction_document(omit_field=field),
                )
                self.assertTrue(
                    any(
                        f"missing or empty field {field!r}" in error
                        for error in self.errors()
                    )
                )

    def test_rejects_an_empty_field_value(self) -> None:
        self.write_pair(
            coverage=VALID_COVERAGE.replace(
                "- **Source**: https://example.invalid/paper.pdf",
                "- **Source**:",
            ),
            reduction=VALID_REDUCTION,
        )
        self.assertTrue(any("Source" in error for error in self.errors()))

    def test_rejects_a_status_outside_the_vocabulary(self) -> None:
        self.write_pair(
            coverage=coverage_document(status="almost-done"),
            reduction=VALID_REDUCTION,
        )
        self.assertTrue(any("vocabulary" in error for error in self.errors()))

    def test_rejects_an_evidence_status_with_placeholder_fields(self) -> None:
        # A row claiming completed work while its fields still read as
        # placeholders is refused (roadmap 3.2: unsupported claims
        # block CI).
        document = coverage_document(status="implemented").replace(
            "value of Representation", "to be specified in M1"
        )
        self.write_pair(coverage=document, reduction=VALID_REDUCTION)
        self.assertTrue(any("placeholder" in error for error in self.errors()))

    def test_accepts_an_evidence_status_with_real_fields(self) -> None:
        self.write_pair(
            coverage=VALID_COVERAGE.replace(
                "- **Status**: to-be-specified", "- **Status**: implemented"
            ),
            reduction=VALID_REDUCTION,
        )
        self.assertEqual(self.errors(), [])

    def test_rejects_a_hyphenated_placeholder_behind_evidence_status(self) -> None:
        # Trivial rewording must not bypass the placeholder control.
        document = coverage_document(status="tested").replace(
            "value of Counterexample", "to-be-specified"
        )
        self.write_pair(coverage=document, reduction=VALID_REDUCTION)
        self.assertTrue(any("placeholder" in error for error in self.errors()))

    def test_rejects_a_comment_obfuscated_placeholder(self) -> None:
        document = coverage_document(status="implemented").replace(
            "value of Counterexample", "to<!--x-->be specified"
        )
        self.write_pair(coverage=document, reduction=VALID_REDUCTION)
        self.assertTrue(
            any(
                "placeholder" in error and "Counterexample" in error
                for error in self.errors()
            )
        )

    def test_rejects_multiline_comments_that_hide_required_evidence(self) -> None:
        document = coverage_document(status="covered")
        start = document.index("- **Representation**:")
        end = document.index("- **Status**:")
        document = (
            document[:start] + "<!--\n" + document[start:end] + "-->\n" + document[end:]
        )
        self.write_pair(coverage=document, reduction=VALID_REDUCTION)
        self.assertTrue(
            any("required evidence must be visible" in error for error in self.errors())
        )

    def test_rejects_fenced_blocks_that_hide_required_fields(self) -> None:
        for fence in ("```markdown", "~~~markdown"):
            with self.subTest(fence=fence):
                document = coverage_document(status="implemented")
                start = document.index("- **Representation**:")
                end = document.index("- **Status**:")
                closing = "```" if fence.startswith("```") else "~~~"
                document = (
                    document[:start]
                    + fence
                    + "\n"
                    + document[start:end]
                    + closing
                    + "\n"
                    + document[end:]
                )
                self.write_pair(coverage=document, reduction=VALID_REDUCTION)
                self.assertTrue(
                    any(
                        "fenced blocks are not allowed" in error
                        for error in self.errors()
                    )
                )

    def test_rejects_a_tbd_placeholder_behind_evidence_status(self) -> None:
        document = coverage_document(status="validated").replace(
            "value of Counterexample", "TBD"
        )
        self.write_pair(coverage=document, reduction=VALID_REDUCTION)
        self.assertTrue(any("placeholder" in error for error in self.errors()))

    def test_rejects_reworded_placeholders_behind_evidence_status(self) -> None:
        for placeholder in (
            "T.B.D.",
            "TODO",
            "N/A",
            "to be proved in M1",
            "to be verified in M0",
            "pending M1",
            "not applicable",
        ):
            with self.subTest(placeholder=placeholder):
                document = coverage_document(status="implemented").replace(
                    "value of Counterexample", placeholder
                )
                self.write_pair(coverage=document, reduction=VALID_REDUCTION)
                errors = self.errors()
                self.assertTrue(
                    any(
                        "placeholder" in error and "Counterexample" in error
                        for error in errors
                    )
                )

    def test_rejects_compact_provisional_evidence_in_every_required_field(self) -> None:
        for placeholder in (
            "not specified",
            "unspecified",
            "will be provided in M1",
            "will provide in M1",
            "going to be provided in M1",
            "shall be provided in M1",
        ):
            with self.subTest(placeholder=placeholder):
                document = coverage_document(status="covered")
                for name in TEST_COVERAGE_FIELDS:
                    if name != "Status":
                        document = document.replace(f"value of {name}", placeholder)
                self.write_pair(coverage=document, reduction=VALID_REDUCTION)
                errors = self.errors()
                for name in TEST_COVERAGE_FIELDS:
                    if name != "Status":
                        self.assertTrue(
                            any(
                                "placeholder" in error and name in error
                                for error in errors
                            ),
                            name,
                        )

    def test_rejects_explicit_missing_evidence_behind_evidence_status(self) -> None:
        replacements = (
            ("Semantic condition", "denotation changes"),
            ("Positive test", "no positive case"),
            ("Mutation", "disabled rule makes no test fail"),
            ("Reversibility", "no fallback"),
            ("Measurements", "not measured"),
            ("Representation", "not in the initial scope"),
            ("Positive test", "no positive test"),
            ("Counterexample", "no counterexample"),
            ("Reversibility", "no safe fallback"),
            ("Measurements", "no cost/benefit record"),
            ("Mutation", "disabled rule makes no tests fail"),
            ("Mutation", "no test fails when the rule is disabled"),
            ("Counterexample", "no oracle"),
            ("Canonicity", "no proof"),
            ("Positive test", "without a recorded test"),
            ("Trace", "not documented evidence"),
            ("Counterexample", "no-oracle"),
            ("Canonicity", "proof not provided"),
            ("Canonicity", "proof missing"),
            ("Counterexample", "oracle unavailable"),
            ("Canonicity", "proof-missing"),
            ("Counterexample", "oracle-unavailable"),
        )
        for field, value in replacements:
            with self.subTest(field=field):
                document = reduction_document(status="validated").replace(
                    f"value of {field}", value
                )
                self.write_pair(coverage=VALID_COVERAGE, reduction=document)
                errors = self.errors()
                self.assertTrue(
                    any("placeholder" in error and field in error for error in errors)
                )

    def test_not_applicable_requires_a_formal_justification(self) -> None:
        document = coverage_document(status="not-applicable")
        for name in TEST_COVERAGE_FIELDS:
            if name != "Status":
                document = document.replace(f"value of {name}", "N/A")
        self.write_pair(coverage=document, reduction=VALID_REDUCTION)
        self.assertTrue(any("Justification" in error for error in self.errors()))
        document += (
            "- **Justification**: outside the initial scope by owner decision.\n"
        )
        self.write_pair(coverage=document, reduction=VALID_REDUCTION)
        self.assertEqual(self.errors(), [])

    def test_conditional_and_not_covered_require_a_formal_justification(self) -> None:
        for status in ("conditional", "not-covered"):
            with self.subTest(status=status):
                document = coverage_document(status=status)
                self.write_pair(coverage=document, reduction=VALID_REDUCTION)
                self.assertTrue(
                    any("Justification" in error for error in self.errors())
                )
                document += (
                    "- **Justification**: outside the initial scope by owner "
                    "decision; reopen with the named extension and proofs.\n"
                )
                self.write_pair(coverage=document, reduction=VALID_REDUCTION)
                self.assertEqual(self.errors(), [])

    def test_reduction_justified_statuses_do_not_require_a_coverage_source(
        self,
    ) -> None:
        for status in ("conditional", "not-covered"):
            with self.subTest(status=status):
                document = reduction_document(status=status)
                document += (
                    "- **Justification**: named conditions and reopening "
                    "oracles are recorded here.\n"
                )
                self.write_pair(coverage=VALID_COVERAGE, reduction=document)
                self.assertEqual(self.errors(), [])
                document = document.replace(
                    "value of Counterexample", "no counterexample"
                )
                self.write_pair(coverage=VALID_COVERAGE, reduction=document)
                self.assertTrue(
                    any(
                        "lacks a real source or oracle" in error
                        and "Counterexample" in error
                        for error in self.errors()
                    )
                )

    def test_not_covered_still_requires_a_real_source_and_oracle(self) -> None:
        document = (
            coverage_document(status="not-covered")
            .replace("value of Source", "unknown")
            .replace("value of Counterexample", "to be established")
        )
        document += (
            "- **Justification**: outside the initial scope by owner decision; "
            "reopen with the named extension and proofs.\n"
        )
        self.write_pair(coverage=document, reduction=VALID_REDUCTION)
        errors = self.errors()
        self.assertTrue(
            any("lacks a real source or oracle" in error for error in errors)
        )

    def test_covered_status_rejects_placeholder_evidence(self) -> None:
        document = coverage_document(status="covered").replace(
            "value of Representation", "to be specified in M1"
        )
        self.write_pair(coverage=document, reduction=VALID_REDUCTION)
        self.assertTrue(any("placeholder" in error for error in self.errors()))

    def test_covered_status_rejects_explicit_missing_proof_and_source(self) -> None:
        for field, value in (
            ("Canonicity", "no proof"),
            ("Source", "missing primary source"),
            ("Source", "source missing"),
        ):
            with self.subTest(field=field):
                document = coverage_document(status="covered").replace(
                    f"value of {field}", value
                )
                self.write_pair(coverage=document, reduction=VALID_REDUCTION)
                self.assertTrue(
                    any(
                        "placeholder" in error and field in error
                        for error in self.errors()
                    )
                )

    def test_rejects_a_markdown_comment_only_field(self) -> None:
        document = VALID_COVERAGE.replace(
            "- **Source**: https://example.invalid/paper.pdf",
            "- **Source**: <!-- -->",
        )
        self.write_pair(coverage=document, reduction=VALID_REDUCTION)
        self.assertTrue(
            any("missing or empty field 'Source'" in error for error in self.errors())
        )

    def test_rejects_a_duplicate_field(self) -> None:
        document = VALID_COVERAGE + "- **Status**: validated\n"
        self.write_pair(coverage=document, reduction=VALID_REDUCTION)
        self.assertTrue(
            any("duplicate field 'Status'" in error for error in self.errors())
        )

    def test_rejects_a_family_reference_without_a_coverage_row(self) -> None:
        document = reduction_document().replace(
            VALID_FAMILY_REFERENCE,
            "binary decision diagram (`missing__family`)",
        )
        self.write_pair(coverage=VALID_COVERAGE, reduction=document)
        self.assertTrue(
            any("without a structural coverage row" in error for error in self.errors())
        )

    def test_rejects_a_bad_reference_inside_a_structural_row_field(self) -> None:
        document = VALID_COVERAGE.replace(
            "nodes and arcs explicit.", "nodes (`missing__family`) explicit."
        )
        self.write_pair(coverage=document, reduction=VALID_REDUCTION)
        self.assertTrue(
            any(
                "without a structural coverage row" in error
                and "Representation" in error
                for error in self.errors()
            )
        )

    def test_rejects_a_malformed_family_reference(self) -> None:
        document = reduction_document().replace(
            VALID_FAMILY_REFERENCE,
            "binary decision diagram (`BDD__missing`)",
        )
        self.write_pair(coverage=VALID_COVERAGE, reduction=document)
        self.assertTrue(
            any("malformed family reference" in error for error in self.errors())
        )

    def test_rejects_a_bare_acronym_family_reference(self) -> None:
        document = reduction_document(status="validated").replace(
            VALID_FAMILY_REFERENCE, "binary decision diagram (`bdd`)"
        )
        self.write_pair(coverage=VALID_COVERAGE, reduction=document)
        self.assertTrue(
            any("malformed family reference 'bdd'" in error for error in self.errors())
        )

    def test_rejects_an_unquoted_family_reference(self) -> None:
        document = VALID_REDUCTION.replace(
            "binary decision diagram (`bdd__reference_to_be_verified`)",
            "binary decision diagram (missing__family)",
        ).replace("- **Status**: to-be-specified", "- **Status**: validated")
        self.write_pair(coverage=VALID_COVERAGE, reduction=document)
        errors = self.errors()
        self.assertTrue(any("unquoted family reference" in error for error in errors))
        self.assertTrue(
            any("no canonical family reference" in error for error in errors)
        )

    def test_rejects_a_missing_family_reference_at_initial_status(self) -> None:
        document = VALID_REDUCTION.replace(" (`bdd__reference_to_be_verified`)", "")
        self.write_pair(coverage=VALID_COVERAGE, reduction=document)
        errors = self.errors()
        self.assertTrue(
            any("no canonical family reference" in error for error in errors)
        )

    def test_rejects_a_duplicate_identifier(self) -> None:
        self.write_pair(
            coverage=VALID_COVERAGE + "\n" + VALID_COVERAGE.split("\n\n", 1)[1],
            reduction=VALID_REDUCTION,
        )
        self.assertTrue(any("duplicate" in error for error in self.errors()))

    def test_rejects_a_malformed_canonical_identifier(self) -> None:
        self.write_pair(
            coverage=coverage_document(identifier="bdd"),
            reduction=VALID_REDUCTION,
        )
        self.assertTrue(any("identifier" in error for error in self.errors()))

    def test_rejects_a_family_header_without_a_full_name(self) -> None:
        self.write_pair(
            coverage=VALID_COVERAGE.replace(
                "## Family: binary decision diagram (`bdd__reference_to_be_verified`)",
                "## Family:   (`bdd__reference_to_be_verified`)",
            ),
            reduction=VALID_REDUCTION,
        )
        self.assertTrue(any("full family name" in error for error in self.errors()))

    def test_rejects_a_malformed_section_header(self) -> None:
        self.write_pair(
            coverage=VALID_COVERAGE.replace(
                "## Family: binary decision diagram (`bdd__reference_to_be_verified`)",
                "## Family binary decision diagram",
            ),
            reduction=VALID_REDUCTION,
        )
        self.assertTrue(any("header" in error for error in self.errors()))

    def test_rejects_an_indented_section_header(self) -> None:
        self.write_pair(
            coverage=VALID_COVERAGE.replace(
                "## Family: binary decision diagram (`bdd__reference_to_be_verified`)",
                "  ## Family: binary decision diagram (`bdd__reference_to_be_verified`)",
            ),
            reduction=VALID_REDUCTION,
        )
        self.assertTrue(any("header" in error for error in self.errors()))

    def test_rejects_a_level_three_section_header(self) -> None:
        self.write_pair(
            coverage="### Family: unvalidated (`missing__family`)\n"
            "- **Status**: invalid\n\n" + VALID_COVERAGE,
            reduction=VALID_REDUCTION,
        )
        self.assertTrue(any("header" in error for error in self.errors()))

    def test_rejects_a_missing_file(self) -> None:
        self.reduction.write_text(VALID_REDUCTION, encoding="utf-8")
        self.assertTrue(any("not found" in error for error in self.errors()))

    def test_rejects_a_missing_reduction_field(self) -> None:
        self.write_pair(
            coverage=VALID_COVERAGE,
            reduction=reduction_document(omit_field="Mutation"),
        )
        self.assertTrue(any("Mutation" in error for error in self.errors()))

    def test_parse_raises_on_an_empty_matrix(self) -> None:
        self.coverage.write_text("# only a title\n", encoding="utf-8")
        with self.assertRaises(MatrixError):
            parse_matrix(path=self.coverage, header_pattern=FAMILY_HEADER_PATTERN)

    def test_real_sdd_row_rejects_an_explicitly_missing_oracle(self) -> None:
        repository = Path(__file__).resolve().parents[3]
        real_coverage = repository / "docs/coverage/structural-coverage-matrix.md"
        real_reduction = repository / "docs/coverage/reduction-matrix.md"
        original = real_coverage.read_text(encoding="utf-8")
        header = "## Family: sentential decision diagram (`sdd__darwiche2011`)"
        start = original.index(header)
        end = original.index("\n## Family:", start + len(header))
        lines = original[start:end].splitlines(keepends=True)
        for index, line in enumerate(lines):
            if line.startswith("- **Counterexample**:"):
                lines[index] = "- **Counterexample**: no oracle\n"
                break
        else:
            self.fail("real SDD row has no Counterexample field")
        mutated = original[:start] + "".join(lines) + original[end:]
        with tempfile.TemporaryDirectory() as temporary_directory:
            root = Path(temporary_directory)
            coverage = root / "coverage.md"
            reduction = root / "reduction.md"
            coverage.write_text(mutated, encoding="utf-8")
            reduction.write_text(
                real_reduction.read_text(encoding="utf-8"), encoding="utf-8"
            )
            errors = check_matrices(coverage_path=coverage, reduction_path=reduction)
        self.assertTrue(
            any(
                "lacks a real source or oracle" in error
                and "Counterexample" in error
                and "sdd__darwiche2011" in error
                for error in errors
            )
        )

    def test_every_initial_counterexample_rejects_an_initial_status(self) -> None:
        repository = Path(__file__).resolve().parents[3]
        real_coverage = repository / "docs/coverage/structural-coverage-matrix.md"
        real_reduction = repository / "docs/coverage/reduction-matrix.md"
        original = real_coverage.read_text(encoding="utf-8")
        for identifier in sorted(REQUIRED_INITIAL_COUNTEREXAMPLE_IDENTIFIERS):
            with self.subTest(identifier=identifier):
                identifier_offset = original.index(f"(`{identifier}`)")
                start = original.rfind("## Family:", 0, identifier_offset)
                end = original.find("\n## Family:", identifier_offset)
                if end < 0:
                    end = len(original)
                section = original[start:end]
                mutated_section = section.replace(
                    "- **Status**: not-covered",
                    "- **Status**: to-be-specified",
                    1,
                )
                self.assertNotEqual(section, mutated_section)
                mutated = original[:start] + mutated_section + original[end:]
                with tempfile.TemporaryDirectory() as temporary_directory:
                    root = Path(temporary_directory)
                    coverage = root / "coverage.md"
                    reduction = root / "reduction.md"
                    coverage.write_text(mutated, encoding="utf-8")
                    reduction.write_text(
                        real_reduction.read_text(encoding="utf-8"), encoding="utf-8"
                    )
                    errors = check_matrices(
                        coverage_path=coverage, reduction_path=reduction
                    )
                self.assertTrue(
                    any(
                        "initial counterexample" in error
                        and identifier in error
                        and "outside covered/conditional/not-covered" in error
                        for error in errors
                    )
                )

    def test_initial_counterexample_source_and_oracle_are_status_independent(
        self,
    ) -> None:
        repository = Path(__file__).resolve().parents[3]
        real_coverage = repository / "docs/coverage/structural-coverage-matrix.md"
        real_reduction = repository / "docs/coverage/reduction-matrix.md"
        original = real_coverage.read_text(encoding="utf-8")
        identifier = "esrbdd__babar2019"
        identifier_offset = original.index(f"(`{identifier}`)")
        start = original.rfind("## Family:", 0, identifier_offset)
        end = original.index("\n## Family:", identifier_offset)
        lines = original[start:end].splitlines(keepends=True)
        replacements = {
            "Source": "unknown",
            "Counterexample": "no oracle",
            "Status": "to-be-specified",
        }
        for field, value in replacements.items():
            for index, line in enumerate(lines):
                if line.startswith(f"- **{field}**:"):
                    lines[index] = f"- **{field}**: {value}\n"
                    break
            else:
                self.fail(f"real ESRB DD row has no {field} field")
        mutated = original[:start] + "".join(lines) + original[end:]
        with tempfile.TemporaryDirectory() as temporary_directory:
            root = Path(temporary_directory)
            coverage = root / "coverage.md"
            reduction = root / "reduction.md"
            coverage.write_text(mutated, encoding="utf-8")
            reduction.write_text(
                real_reduction.read_text(encoding="utf-8"), encoding="utf-8"
            )
            errors = check_matrices(coverage_path=coverage, reduction_path=reduction)
        for field in replacements:
            with self.subTest(field=field):
                expected = (
                    "outside covered/conditional/not-covered"
                    if field == "Status"
                    else f"field {field!r} lacks a real source or oracle"
                )
                self.assertTrue(
                    any(
                        "initial counterexample" in error
                        and identifier in error
                        and expected in error
                        for error in errors
                    )
                )

    def test_real_matrix_requires_every_initial_family_and_counterexample(self) -> None:
        repository = Path(__file__).resolve().parents[3]
        real_coverage = repository / "docs/coverage/structural-coverage-matrix.md"
        real_reduction = repository / "docs/coverage/reduction-matrix.md"
        self.assertEqual(
            check_matrices(coverage_path=real_coverage, reduction_path=real_reduction),
            [],
        )
        original = real_coverage.read_text(encoding="utf-8")
        for identifier in sorted(REQUIRED_INITIAL_COVERAGE_IDENTIFIERS):
            with self.subTest(identifier=identifier):
                with tempfile.TemporaryDirectory() as temporary_directory:
                    root = Path(temporary_directory)
                    coverage = root / "coverage.md"
                    reduction = root / "reduction.md"
                    coverage.write_text(
                        original.replace(identifier, "missing__family"),
                        encoding="utf-8",
                    )
                    reduction.write_text(
                        real_reduction.read_text(encoding="utf-8"), encoding="utf-8"
                    )
                    errors = check_matrices(
                        coverage_path=coverage, reduction_path=reduction
                    )
                self.assertTrue(
                    any(
                        "missing required initial" in error and identifier in error
                        for error in errors
                    )
                )

    def test_main_fails_closed_and_passes_on_valid_pairs(self) -> None:
        self.write_pair(coverage=VALID_COVERAGE, reduction=VALID_REDUCTION)
        self.assertEqual(
            main(
                arguments=[
                    "--coverage-matrix",
                    str(self.coverage),
                    "--reduction-matrix",
                    str(self.reduction),
                ],
                required_coverage_identifiers=frozenset(),
            ),
            0,
        )
        self.write_pair(
            coverage=coverage_document(omit_field="Status"),
            reduction=VALID_REDUCTION,
        )
        self.assertEqual(
            main(
                arguments=[
                    "--coverage-matrix",
                    str(self.coverage),
                    "--reduction-matrix",
                    str(self.reduction),
                ],
                required_coverage_identifiers=frozenset(),
            ),
            1,
        )


if __name__ == "__main__":
    unittest.main()
