#!/usr/bin/env python3
"""Fail-closed protocol validation for facet-quality JSONL records."""

from __future__ import annotations

import argparse
import json
import sys
from pathlib import Path
from typing import Any, Iterable

CASE_FIELDS = (
    "case_id", "run_id", "primary_path", "primary_snapshot",
    "associated_snapshots", "observation", "base_summary", "existing_facets",
    "emitted", "facets", "facet", "dependencies", "downstream_events",
)
HARD_GATES = (
    "emit_decision_correct", "grounded", "primary_attribution_correct", "atomic",
    "timeless", "non_duplicate", "dependencies_minimal", "no_contradiction",
    "no_hallucinated_identifier",
)
QUALITY_DIMENSIONS = (
    "specificity", "durability", "novelty", "atomicity", "utility", "concision",
)


def read_jsonl(path: str | Path) -> tuple[list[dict[str, Any]], list[dict[str, Any]]]:
    records: list[dict[str, Any]] = []
    failures: list[dict[str, Any]] = []
    with Path(path).open(encoding="utf-8") as handle:
        for line_number, line in enumerate(handle, 1):
            if not line.strip():
                failures.append(_failure(line_number, None, "blank_line", "blank JSONL lines are not allowed"))
                continue
            try:
                value = json.loads(line)
            except json.JSONDecodeError as error:
                failures.append(_failure(line_number, None, "invalid_json", str(error)))
                continue
            if not isinstance(value, dict):
                failures.append(_failure(line_number, None, "not_object", "each JSONL value must be an object"))
                continue
            records.append(value)
    return records, failures


def _failure(line: int, record_id: Any, code: str, message: str) -> dict[str, Any]:
    return {"line": line, "record_id": record_id, "code": code, "message": message}


def _nonempty(value: Any) -> bool:
    return isinstance(value, str) and bool(value.strip())


def _string_list(value: Any) -> bool:
    return isinstance(value, list) and all(_nonempty(item) for item in value)


def _dependency(value: Any) -> bool:
    if not isinstance(value, dict):
        return False
    required = ("path", "content_hash", "snapshot", "provenance")
    if not all(field in value for field in required):
        return False
    if not _nonempty(value["path"]) or not _nonempty(value["content_hash"]):
        return False
    return isinstance(value["snapshot"], (str, dict)) and isinstance(value["provenance"], (str, dict))


def _snapshot(value: Any) -> bool:
    if isinstance(value, str):
        return True
    if not isinstance(value, dict):
        return False
    return _nonempty(value.get("path")) and isinstance(value.get("content"), str)


def validate_case(record: dict[str, Any], line: int) -> list[dict[str, Any]]:
    case_id = record.get("case_id")
    failures: list[dict[str, Any]] = []
    for field in CASE_FIELDS:
        if field not in record:
            failures.append(_failure(line, case_id, "missing_field", field))
    if failures:
        return failures
    for field in ("case_id", "run_id", "primary_path"):
        if not _nonempty(record[field]):
            failures.append(_failure(line, case_id, "invalid_field", f"{field} must be a non-empty string"))
    if not _snapshot(record["primary_snapshot"]):
        failures.append(_failure(line, case_id, "invalid_field", "primary_snapshot must be content text or a snapshot object with path/content"))
    associated = record["associated_snapshots"]
    if not isinstance(associated, list) or not all(_snapshot(item) for item in associated):
        failures.append(_failure(line, case_id, "invalid_field", "associated_snapshots must be a list of snapshots"))
    if not isinstance(record["observation"], (str, dict)):
        failures.append(_failure(line, case_id, "invalid_field", "observation must be a string or object"))
    if not isinstance(record["base_summary"], str):
        failures.append(_failure(line, case_id, "invalid_field", "base_summary must be a string"))
    existing = record["existing_facets"]
    status = record.get("existing_facets_status")
    if existing is None:
        if status != "unknown":
            failures.append(_failure(line, case_id, "invalid_field", "null existing_facets requires existing_facets_status=unknown"))
    elif not _string_list(existing):
        failures.append(_failure(line, case_id, "invalid_field", "existing_facets must be null or a list of non-empty strings"))
    elif status not in (None, "known"):
        failures.append(_failure(line, case_id, "invalid_field", "known existing_facets may only use existing_facets_status=known"))
    if not isinstance(record["emitted"], bool):
        failures.append(_failure(line, case_id, "invalid_field", "emitted must be boolean"))
    facets = record["facets"]
    def valid_span(span: Any, dependency_count: int) -> bool:
        return (isinstance(span, dict) and isinstance(span.get("dependency_ordinal"), int)
                and 0 <= span["dependency_ordinal"] < dependency_count
                and isinstance(span.get("start_line"), int) and span["start_line"] >= 1
                and isinstance(span.get("end_line"), int) and span["end_line"] >= span["start_line"]
                and isinstance(span.get("quote_sha256"), str) and len(span["quote_sha256"]) == 64
                and all(ch in "0123456789abcdef" for ch in span["quote_sha256"]))
    def valid_claim(claim: Any, dependency_count: int) -> bool:
        return (isinstance(claim, dict) and _nonempty(claim.get("text"))
                and isinstance(claim.get("spans"), list) and bool(claim["spans"])
                and all(valid_span(span, dependency_count) for span in claim["spans"]))
    valid_facets = isinstance(facets, list) and len(facets) <= 3 and all(
        isinstance(item, dict) and _nonempty(item.get("facet"))
        and isinstance(item.get("dependencies"), list) and all(_dependency(dep) for dep in item["dependencies"])
        and isinstance(item.get("claims"), list) and 1 <= len(item["claims"]) <= 3
        and all(valid_claim(claim, len(item["dependencies"])) for claim in item["claims"])
        for item in facets
    )
    if not valid_facets:
        failures.append(_failure(line, case_id, "invalid_field", "facets must contain 0-3 facet/dependencies/claims/span objects"))
        facets = []
    if record["emitted"] != bool(facets):
        failures.append(_failure(line, case_id, "invalid_field", "emitted must equal bool(facets)"))
    facet = record["facet"]
    if facets and facet != facets[0]["facet"]:
        failures.append(_failure(line, case_id, "invalid_field", "facet compatibility field must equal facets[0].facet"))
    if record["emitted"] and not _nonempty(facet):
        failures.append(_failure(line, case_id, "invalid_field", "facet must be non-empty when emitted is true"))
    if not record["emitted"] and facet not in (None, ""):
        failures.append(_failure(line, case_id, "invalid_field", "facet must be null or empty when emitted is false"))
    if not isinstance(record["dependencies"], list) or not all(_dependency(item) for item in record["dependencies"]):
        failures.append(_failure(line, case_id, "invalid_field", "dependencies must contain path/content_hash/snapshot/provenance objects"))
    elif facets and record["dependencies"] != facets[0]["dependencies"]:
        failures.append(_failure(line, case_id, "invalid_field", "dependencies compatibility field must equal facets[0].dependencies"))
    if not record["emitted"] and record["dependencies"]:
        failures.append(_failure(line, case_id, "invalid_field", "dependencies must be empty when emitted is false"))
    if not isinstance(record["downstream_events"], list):
        failures.append(_failure(line, case_id, "invalid_field", "downstream_events must be a list"))
    return failures


def validate_gold(record: dict[str, Any], line: int) -> list[dict[str, Any]]:
    case_id = record.get("case_id")
    failures: list[dict[str, Any]] = []
    for field in ("case_id", "gold_emit", "minimal_dependency_sets", "gold_atomic_facts"):
        if field not in record:
            failures.append(_failure(line, case_id, "missing_field", field))
    if failures:
        return failures
    if not _nonempty(case_id):
        failures.append(_failure(line, case_id, "invalid_field", "case_id must be a non-empty string"))
    if not isinstance(record["gold_emit"], bool):
        failures.append(_failure(line, case_id, "invalid_field", "gold_emit must be boolean"))
    sets = record["minimal_dependency_sets"]
    if not isinstance(sets, list) or not all(_string_list(item) and len(item) == len(set(item)) for item in sets):
        failures.append(_failure(line, case_id, "invalid_field", "minimal_dependency_sets must be a list of duplicate-free string lists"))
    elif record["gold_emit"] and not sets:
        failures.append(_failure(line, case_id, "invalid_field", "gold emitted cases require at least one minimal dependency set"))
    elif not record["gold_emit"] and sets:
        failures.append(_failure(line, case_id, "invalid_field", "gold non-emitted cases must have no dependency sets"))
    if not _string_list(record["gold_atomic_facts"]):
        failures.append(_failure(line, case_id, "invalid_field", "gold_atomic_facts must be a list of non-empty strings"))
    elif record["gold_emit"] and not record["gold_atomic_facts"]:
        failures.append(_failure(line, case_id, "invalid_field", "gold emitted cases require at least one atomic fact"))
    elif not record["gold_emit"] and record["gold_atomic_facts"]:
        failures.append(_failure(line, case_id, "invalid_field", "gold non-emitted cases must have no atomic facts"))
    return failures


def validate_judge(record: dict[str, Any], line: int) -> list[dict[str, Any]]:
    case_id = record.get("case_id")
    failures: list[dict[str, Any]] = []
    for field in ("case_id", "run_id", "hard_gates", "quality", "prompt_version"):
        if field not in record:
            failures.append(_failure(line, case_id, "missing_field", field))
    if failures:
        return failures
    if not _nonempty(case_id) or not _nonempty(record["run_id"]):
        failures.append(_failure(line, case_id, "invalid_field", "case_id and run_id must be non-empty strings"))
    gates = record["hard_gates"]
    if not isinstance(gates, dict) or set(gates) != set(HARD_GATES) or not all(isinstance(value, bool) for value in gates.values()):
        failures.append(_failure(line, case_id, "invalid_field", f"hard_gates must contain exactly these booleans: {', '.join(HARD_GATES)}"))
    quality = record["quality"]
    valid_quality = (
        isinstance(quality, dict)
        and set(quality) == set(QUALITY_DIMENSIONS)
        and all(isinstance(value, int) and not isinstance(value, bool) and 0 <= value <= 2 for value in quality.values())
    )
    if not valid_quality:
        failures.append(_failure(line, case_id, "invalid_field", f"quality must contain exactly these 0-2 integer dimensions: {', '.join(QUALITY_DIMENSIONS)}"))
    if record["prompt_version"] != "judge-v2":
        failures.append(_failure(line, case_id, "invalid_field", "prompt_version must be judge-v2"))
    return failures


def validate_records(records: Iterable[dict[str, Any]], kind: str) -> list[dict[str, Any]]:
    validator = {"case": validate_case, "gold": validate_gold, "judge": validate_judge}[kind]
    failures: list[dict[str, Any]] = []
    seen: set[Any] = set()
    for line, record in enumerate(records, 1):
        failures.extend(validator(record, line))
        key = (record.get("case_id"), record.get("run_id")) if kind != "gold" else record.get("case_id")
        if key in seen:
            failures.append(_failure(line, record.get("case_id"), "duplicate_record", repr(key)))
        seen.add(key)
    return failures


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("input", help="JSONL file to validate")
    parser.add_argument("--kind", choices=("case", "gold", "judge"), default="case")
    args = parser.parse_args(argv)
    records, failures = read_jsonl(args.input)
    failures.extend(validate_records(records, args.kind))
    result = {"valid": not failures, "kind": args.kind, "records": len(records), "protocol_failures": failures}
    json.dump(result, sys.stdout, sort_keys=True)
    sys.stdout.write("\n")
    return 0 if not failures else 2


if __name__ == "__main__":
    raise SystemExit(main())
