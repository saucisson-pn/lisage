"""Validate the normative coverage matrices (docs/coverage/, amendment 2.2.3).

Stdlib only. Parses the record format of the structural coverage matrix
and the reduction matrix - `## Family: <full name> (`<identifier>`)` /
`## Reduction: <identifier>` sections with `- **Field**: value` entries,
values continuing on following lines - and fails closed on: a missing
file, a malformed section header, a missing or empty required field, a
status outside the controlled vocabulary, a malformed or duplicate
identifier, or an empty matrix.
"""

from __future__ import annotations

import argparse
import re
import sys
from dataclasses import dataclass, field
from pathlib import Path

DEFAULT_COVERAGE_MATRIX = Path("docs/coverage/structural-coverage-matrix.md")
DEFAULT_REDUCTION_MATRIX = Path("docs/coverage/reduction-matrix.md")

STATUS_VOCABULARY = frozenset(
    {
        "to-be-specified",
        "implemented",
        "tested",
        "traced",
        "measured",
        "validated",
        "covered",
        "conditional",
        "not-covered",
        "not-applicable",
    }
)

# Statuses that claim completed work; their rows must carry real
# evidence, not placeholder text.
EVIDENCE_STATUSES = frozenset(
    {"implemented", "tested", "traced", "measured", "validated", "covered"}
)
# Statuses that disclaim unconditional coverage must state their formal
# justification and, for conditional/not-covered rows, its conditions.
JUSTIFIED_STATUSES = frozenset({"conditional", "not-covered", "not-applicable"})
ORACLE_REQUIRED_STATUSES = frozenset({"conditional", "not-covered"})
# Placeholder stems, matched after removing case and every non-alphanumeric
# character: punctuation, hyphenation, and spacing cannot disguise them.
# The generic future-tense stem covers "to be proved", "to be verified",
# and their rewordings instead of enumerating only a few exact phrases.
PLACEHOLDER_MARKERS = (
    "tobe",
    "tbd",
    "todo",
    "pending",
    "notyet",
    "notspecified",
    "unspecified",
    "willbe",
    "willprovide",
    "goingtobe",
    "shallbe",
    "notapplicable",
    "denotationchanges",
    "nopositivecase",
    "nopositivetest",
    "nocounterexample",
    "nomutationtest",
    "disabledrulemakenotestfail",
    "notestfail",
    "nofallback",
    "nosafefallback",
    "nocostbenefitrecord",
    "notmeasured",
    "notprovided",
    "notdocumented",
    "nooracle",
    "noproof",
    "noevidence",
    "nosource",
    "notcovered",
    "notininitialscope",
    "notintheinitialscope",
    "outsideinitialscope",
    "outsidetheinitialscope",
    "notimplemented",
    "notdone",
    "unknown",
)
PLACEHOLDER_EXACT_VALUES = frozenset({"na", "none", "null"})
COVERAGE_DISCLAIMER_MARKERS = frozenset(
    {
        "notapplicable",
        "notcovered",
        "notininitialscope",
        "notintheinitialscope",
        "outsideinitialscope",
        "outsidetheinitialscope",
    }
)
MARKDOWN_COMMENT_PATTERN = re.compile(r"<!--.*?-->", re.DOTALL)
MISSING_EVIDENCE_PATTERN = re.compile(
    r"\b(?:no|missing|without|not\s+provided|not\s+documented)\b"
    r"(?:\s+[a-z0-9]+){0,3}?"
    r"\s+\b(?:oracle|proof|evidence|source|citation|witness|test|case|"
    r"measurement|trace|mutation)s?\b",
    re.IGNORECASE,
)
MISSING_EVIDENCE_SUFFIX_PATTERN = re.compile(
    r"\b(?:oracle|proof|evidence|source|citation|witness|test|case|"
    r"measurement|trace|mutation)s?\b"
    r"(?:[\s_-]+[a-z0-9]+){0,3}?"
    r"[\s_-]+\b(?:missing|unavailable|absent|unknown|pending|"
    r"not[\s_-]+provided|not[\s_-]+documented)\b",
    re.IGNORECASE,
)
CANONICAL_IDENTIFIER_PATTERN = re.compile(r"`([^`]+)`")
INVISIBLE_CHARACTERS = ("\u200b", "\u200c", "\u200d", "\ufeff")
TOKEN_LEMMAS = {
    "makes": "make",
    "tests": "test",
    "cases": "case",
    "rules": "rule",
    "measurements": "measurement",
    "fallbacks": "fallback",
    "fields": "field",
    "rows": "row",
    "identifiers": "identifier",
    "references": "reference",
}


def normalize_marker_text(*, text: str) -> str:
    """Return lemma-normalized alphanumeric text for evidence detection."""
    tokens = re.findall(r"[a-z0-9]+", text.lower())
    return "".join(TOKEN_LEMMAS.get(token, token) for token in tokens)


def clean_field_text(*, text: str) -> str:
    """Remove Markdown comments and invisible characters from a field."""
    cleaned = MARKDOWN_COMMENT_PATTERN.sub("", text)
    for character in INVISIBLE_CHARACTERS:
        cleaned = cleaned.replace(character, "")
    return cleaned.strip()


def is_placeholder_text(*, text: str, allow_coverage_disclaimer: bool = False) -> bool:
    """Whether a cleaned field still reads as provisional or negative evidence."""
    cleaned = clean_field_text(text=text)
    normalized = normalize_marker_text(text=cleaned)
    if not normalized or normalized in PLACEHOLDER_EXACT_VALUES:
        return True
    if normalized in COVERAGE_DISCLAIMER_MARKERS:
        return True
    if MISSING_EVIDENCE_PATTERN.search(cleaned):
        return True
    if MISSING_EVIDENCE_SUFFIX_PATTERN.search(cleaned):
        return True
    return any(
        marker in normalized
        for marker in PLACEHOLDER_MARKERS
        if not (allow_coverage_disclaimer and marker in COVERAGE_DISCLAIMER_MARKERS)
    )


COVERAGE_REQUIRED_FIELDS = (
    "Representation",
    "Reduction",
    "Reconstruction",
    "Canonicity",
    "Contexts",
    "Source",
    "Counterexample",
    "Status",
)

REDUCTION_REQUIRED_FIELDS = (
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

REQUIRED_INITIAL_COUNTEREXAMPLE_IDENTIFIERS = frozenset(
    {
        "esrbdd__babar2019",
        "tbdd__vandijk2017",
        "cbdd__bryant2018",
        "czdd__bryant2018",
        "sdd__darwiche2011",
        "psdd__kisa2014",
    }
)
REQUIRED_INITIAL_COVERAGE_IDENTIFIERS = (
    frozenset(
        {
            "bdd__reference_to_be_verified",
            "ddd__reference_to_be_verified",
            "hsdd__reference_to_be_verified",
        }
    )
    | REQUIRED_INITIAL_COUNTEREXAMPLE_IDENTIFIERS
)
INITIAL_COUNTEREXAMPLE_STATUSES = frozenset({"covered", "conditional", "not-covered"})

FAMILY_HEADER_PATTERN = re.compile(r"^## Family: (.+) \(`([^`]+)`\)\s*$")
REDUCTION_HEADER_PATTERN = re.compile(r"^## Reduction: ([a-z][a-z0-9-]*)\s*$")
FAMILY_IDENTIFIER_PATTERN = re.compile(r"^[a-z][a-z0-9]*__[a-z0-9_]+$")
BARE_FAMILY_REFERENCE_PATTERN = re.compile(
    r"(?<![A-Za-z0-9_])[A-Za-z][A-Za-z0-9]*__[A-Za-z0-9_]+"
)
HEADING_PATTERN = re.compile(r"^(#{1,6})\s+")
FIELD_PATTERN = re.compile(r"^- \*\*([^*]+)\*\*:\s*(.*)$")
FENCE_PATTERN = re.compile(r"^\s*(`{3,}|~{3,})")


class MatrixError(Exception):
    """A matrix file is missing, malformed, or invalid."""


@dataclass
class MatrixRow:
    """One parsed section of a matrix."""

    identifier: str
    title: str
    fields: dict[str, str] = field(default_factory=dict)


def parse_matrix(*, path: Path, header_pattern: re.Pattern[str]) -> list[MatrixRow]:
    """Parse one matrix file into its rows; raise MatrixError on format errors."""
    if not path.is_file():
        raise MatrixError(f"{path}: file not found")
    rows: list[MatrixRow] = []
    current: MatrixRow | None = None
    current_field: str | None = None
    title_seen = False
    for line_number, line in enumerate(
        path.read_text(encoding="utf-8").splitlines(), start=1
    ):
        if FENCE_PATTERN.match(line) is not None:
            raise MatrixError(
                f"{path}:{line_number}: fenced blocks are not allowed; "
                "required evidence must be visible as matrix list fields"
            )
        header = header_pattern.match(line)
        if header is not None:
            groups = header.groups()
            title = groups[0]
            identifier = groups[1] if len(groups) > 1 else groups[0]
            current = MatrixRow(identifier=identifier, title=title)
            rows.append(current)
            current_field = None
            continue
        heading = HEADING_PATTERN.match(line.lstrip())
        if heading is not None:
            level = len(heading.group(1))
            if level == 1 and current is None and not title_seen:
                title_seen = True
                continue
            raise MatrixError(
                f"{path}:{line_number}: malformed section header: {line!r}"
            )
        if current is None:
            continue
        if line.count("<!--") != line.count("-->"):
            raise MatrixError(
                f"{path}:{line_number}: row {current.identifier!r}: "
                "Markdown comments must be paired on one line; required "
                f"evidence must be visible: {line!r}"
            )
        field_match = FIELD_PATTERN.match(line)
        if field_match is not None:
            current_field = field_match.group(1)
            if current_field in current.fields:
                raise MatrixError(
                    f"{path}:{line_number}: row {current.identifier!r}: "
                    f"duplicate field {current_field!r}"
                )
            current.fields[current_field] = field_match.group(2).strip()
            continue
        if line.strip() and current_field is not None:
            current.fields[current_field] += " " + line.strip()
    if not rows:
        raise MatrixError(f"{path}: no section found")
    return rows


def validate_rows(
    *,
    rows: list[MatrixRow],
    required_fields: tuple[str, ...],
    path: Path,
    identifier_pattern: re.Pattern[str] | None,
) -> list[str]:
    """Return every validation error found in the parsed rows."""
    errors: list[str] = []
    seen: set[str] = set()
    for row in rows:
        label = f"{path}: row {row.identifier!r}"
        if row.identifier in seen:
            errors.append(f"{label}: duplicate identifier")
        seen.add(row.identifier)
        if identifier_pattern is not None and not identifier_pattern.match(
            row.identifier
        ):
            errors.append(
                f"{label}: malformed canonical identifier (expected "
                "<acronym>__<bibliographic_key>)"
            )
        if identifier_pattern is not None and not row.title.strip():
            errors.append(f"{label}: missing full family name")
        for name in required_fields:
            value = clean_field_text(text=row.fields.get(name, ""))
            if not value:
                errors.append(f"{label}: missing or empty field {name!r}")
        status = clean_field_text(text=row.fields.get("Status", ""))
        if status and status not in STATUS_VOCABULARY:
            errors.append(
                f"{label}: status {status!r} not in the controlled vocabulary"
            )
        elif status in EVIDENCE_STATUSES:
            # An evidence status claims the work is done: no required
            # field may still read as a placeholder or an explicit
            # admission that the required evidence does not exist.
            for name in required_fields:
                if name == "Status":
                    continue
                if is_placeholder_text(text=row.fields.get(name, "")):
                    errors.append(
                        f"{label}: status {status!r} but field {name!r} "
                        "still reads as a placeholder"
                    )
        elif status in JUSTIFIED_STATUSES:
            justification = clean_field_text(text=row.fields.get("Justification", ""))
            if not justification or is_placeholder_text(
                text=justification, allow_coverage_disclaimer=True
            ):
                errors.append(
                    f"{label}: {status} status requires a formal Justification field"
                )
            if status in ORACLE_REQUIRED_STATUSES:
                oracle_fields = (
                    ("Source", "Counterexample")
                    if "Source" in required_fields
                    else ("Counterexample",)
                )
                for name in oracle_fields:
                    if is_placeholder_text(text=row.fields.get(name, "")):
                        errors.append(
                            f"{label}: {status} status but field {name!r} "
                            "lacks a real source or oracle"
                        )
    return errors


def validate_initial_counterexamples(*, rows: list[MatrixRow], path: Path) -> list[str]:
    """Keep every initial counterexample status and oracle independently valid."""
    errors: list[str] = []
    for row in rows:
        if row.identifier not in REQUIRED_INITIAL_COUNTEREXAMPLE_IDENTIFIERS:
            continue
        label = f"{path}: initial counterexample row {row.identifier!r}"
        status = clean_field_text(text=row.fields.get("Status", ""))
        if status not in INITIAL_COUNTEREXAMPLE_STATUSES:
            errors.append(
                f"{label}: status {status!r} is outside covered/conditional/not-covered"
            )
        for name in ("Source", "Counterexample"):
            if is_placeholder_text(text=row.fields.get(name, "")):
                errors.append(f"{label}: field {name!r} lacks a real source or oracle")
    return errors


def validate_reference_fields(
    *,
    path: Path,
    rows: list[MatrixRow],
    coverage_identifiers: frozenset[str],
) -> list[str]:
    """Validate family references in every field of every matrix row."""
    errors: list[str] = []
    for row in rows:
        for field_name, raw_value in row.fields.items():
            value = clean_field_text(text=raw_value)
            identifiers = CANONICAL_IDENTIFIER_PATTERN.findall(value)
            unquoted_text = CANONICAL_IDENTIFIER_PATTERN.sub("", value)
            for identifier in BARE_FAMILY_REFERENCE_PATTERN.findall(unquoted_text):
                errors.append(
                    f"{path}: row {row.identifier!r} field {field_name!r} "
                    f"carries unquoted family reference {identifier!r}"
                )
            for identifier in identifiers:
                if "__" not in identifier:
                    errors.append(
                        f"{path}: row {row.identifier!r} field {field_name!r} "
                        f"carries malformed family reference {identifier!r}"
                    )
                    continue
                if not FAMILY_IDENTIFIER_PATTERN.match(identifier):
                    errors.append(
                        f"{path}: row {row.identifier!r} field {field_name!r} "
                        f"carries malformed family reference {identifier!r}"
                    )
                elif identifier not in coverage_identifiers:
                    errors.append(
                        f"{path}: row {row.identifier!r} field {field_name!r} "
                        f"references {identifier!r} without a structural coverage row"
                    )
    return errors


def check_matrices(
    *,
    coverage_path: Path,
    reduction_path: Path,
    required_coverage_identifiers: frozenset[
        str
    ] = REQUIRED_INITIAL_COVERAGE_IDENTIFIERS,
) -> list[str]:
    """Validate both matrices; return every error found (empty means green)."""
    errors: list[str] = []
    coverage_rows: list[MatrixRow] = []
    reduction_rows: list[MatrixRow] = []
    try:
        coverage_rows = parse_matrix(
            path=coverage_path, header_pattern=FAMILY_HEADER_PATTERN
        )
        errors.extend(
            validate_rows(
                rows=coverage_rows,
                required_fields=COVERAGE_REQUIRED_FIELDS,
                path=coverage_path,
                identifier_pattern=FAMILY_IDENTIFIER_PATTERN,
            )
        )
    except MatrixError as error:
        errors.append(str(error))
    try:
        reduction_rows = parse_matrix(
            path=reduction_path, header_pattern=REDUCTION_HEADER_PATTERN
        )
        errors.extend(
            validate_rows(
                rows=reduction_rows,
                required_fields=REDUCTION_REQUIRED_FIELDS,
                path=reduction_path,
                identifier_pattern=None,
            )
        )
    except MatrixError as error:
        errors.append(str(error))
    coverage_identifiers = frozenset(row.identifier for row in coverage_rows)
    errors.extend(
        validate_initial_counterexamples(rows=coverage_rows, path=coverage_path)
    )
    for identifier in sorted(required_coverage_identifiers - coverage_identifiers):
        errors.append(
            f"{coverage_path}: missing required initial family or "
            f"counterexample row {identifier!r}"
        )
    errors.extend(
        validate_reference_fields(
            path=coverage_path,
            rows=coverage_rows,
            coverage_identifiers=coverage_identifiers,
        )
    )
    errors.extend(
        validate_reference_fields(
            path=reduction_path,
            rows=reduction_rows,
            coverage_identifiers=coverage_identifiers,
        )
    )
    for row in reduction_rows:
        family_field = clean_field_text(text=row.fields.get("Family or controller", ""))
        identifiers = CANONICAL_IDENTIFIER_PATTERN.findall(family_field)
        if not identifiers:
            errors.append(
                f"{reduction_path}: row {row.identifier!r} has no canonical "
                "family reference"
            )
    return errors


def main(
    *,
    arguments: list[str] | None = None,
    required_coverage_identifiers: frozenset[
        str
    ] = REQUIRED_INITIAL_COVERAGE_IDENTIFIERS,
) -> int:
    """Entry point: validate both matrices, fail closed on any error."""
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--coverage-matrix", type=Path, default=DEFAULT_COVERAGE_MATRIX)
    parser.add_argument(
        "--reduction-matrix", type=Path, default=DEFAULT_REDUCTION_MATRIX
    )
    parsed = parser.parse_args(arguments)
    errors = check_matrices(
        coverage_path=parsed.coverage_matrix,
        reduction_path=parsed.reduction_matrix,
        required_coverage_identifiers=required_coverage_identifiers,
    )
    if errors:
        for error in errors:
            print(f"error: {error}", file=sys.stderr)
        return 1
    print("matrices OK: structural coverage and reduction matrices valid")
    return 0


if __name__ == "__main__":
    sys.exit(main())
