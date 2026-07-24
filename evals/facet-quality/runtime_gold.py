#!/usr/bin/env python3
"""Validate runtime-conditioned, source-fact gold annotations."""

from __future__ import annotations

import argparse
import json
import sys
from pathlib import Path
from typing import Any, Iterable

from validate_cases import read_jsonl

RELATIONS = {"absent", "partial", "fully_entailed", "contradicted"}
EXISTING_RELATIONS = RELATIONS | {"unknown"}
ELIGIBILITY = {"eligible", "ineligible", "uncertain"}
EVIDENCE_SOURCES = {
    "observation", "primary_snapshot", "associated_snapshot", "base_summary", "existing_facets"
}


def derive_runtime_eligibility(fact: dict[str, Any]) -> str:
    """Mechanically derive eligibility from independently annotated fact properties."""
    if fact.get("existing_relation") == "unknown":
        return "uncertain"
    disqualifying = (
        not fact.get("observation_supported")
        or not fact.get("snapshot_supported")
        or not fact.get("primary_correct")
        or not fact.get("durable")
        or not fact.get("useful")
        or fact.get("base_relation") in {"fully_entailed", "contradicted"}
        or fact.get("existing_relation") in {"fully_entailed", "contradicted"}
    )
    return "ineligible" if disqualifying else "eligible"


def derive_runtime_gold_emit(facts: Iterable[dict[str, Any]]) -> bool:
    return any(derive_runtime_eligibility(fact) == "eligible" for fact in facts)


def _failure(line: int, record_id: Any, code: str, message: str) -> dict[str, Any]:
    return {"line": line, "record_id": record_id, "code": code, "message": message}


def _nonempty(value: Any) -> bool:
    return isinstance(value, str) and bool(value.strip())


def _string_set(value: Any) -> bool:
    return isinstance(value, list) and all(_nonempty(item) for item in value) and len(value) == len(set(value))


def _dependency_sets(value: Any) -> bool:
    return (
        isinstance(value, list)
        and bool(value)
        and all(_string_set(item) and bool(item) for item in value)
    )


def _evidence_span(value: Any) -> bool:
    if not isinstance(value, dict) or set(value) - {"source", "path", "quote"}:
        return False
    if value.get("source") not in EVIDENCE_SOURCES or not _nonempty(value.get("quote")):
        return False
    if "path" in value and not _nonempty(value["path"]):
        return False
    return value["source"] not in {"primary_snapshot", "associated_snapshot"} or _nonempty(value.get("path"))


def validate_conditioned_gold(record: dict[str, Any], line: int = 1) -> list[dict[str, Any]]:
    case_id = record.get("case_id")
    failures: list[dict[str, Any]] = []
    required = {"case_id", "logical_case_id", "source_candidate_facts", "runtime_gold_emit"}
    for field in sorted(required - set(record)):
        failures.append(_failure(line, case_id, "missing_field", field))
    if failures:
        return failures
    if not _nonempty(case_id) or not _nonempty(record["logical_case_id"]):
        failures.append(_failure(line, case_id, "invalid_field", "case_id and logical_case_id must be non-empty strings"))
    facts = record["source_candidate_facts"]
    if not isinstance(facts, list) or not facts:
        failures.append(_failure(line, case_id, "invalid_field", "source_candidate_facts must be a non-empty list"))
        return failures
    fact_ids: list[Any] = []
    fact_fields = {
        "id", "atomic_fact", "observation_supported", "snapshot_supported", "primary_correct",
        "durable", "useful", "base_relation", "existing_relation", "runtime_eligibility",
        "reason", "minimal_dependency_sets", "evidence_spans",
    }
    for index, fact in enumerate(facts):
        prefix = f"source_candidate_facts[{index}]"
        if not isinstance(fact, dict):
            failures.append(_failure(line, case_id, "invalid_fact", f"{prefix} must be an object"))
            continue
        missing = fact_fields - set(fact)
        if missing:
            failures.append(_failure(line, case_id, "missing_fact_field", f"{prefix}: {', '.join(sorted(missing))}"))
            continue
        fact_ids.append(fact["id"])
        if not _nonempty(fact["id"]) or not _nonempty(fact["atomic_fact"]) or not _nonempty(fact["reason"]):
            failures.append(_failure(line, case_id, "invalid_fact", f"{prefix} id, atomic_fact, and reason must be non-empty"))
        for field in ("observation_supported", "snapshot_supported", "primary_correct", "durable", "useful"):
            if not isinstance(fact[field], bool):
                failures.append(_failure(line, case_id, "invalid_fact", f"{prefix}.{field} must be boolean"))
        if fact["base_relation"] not in RELATIONS:
            failures.append(_failure(line, case_id, "invalid_fact", f"{prefix}.base_relation is invalid"))
        if fact["existing_relation"] not in EXISTING_RELATIONS:
            failures.append(_failure(line, case_id, "invalid_fact", f"{prefix}.existing_relation is invalid"))
        if fact["runtime_eligibility"] not in ELIGIBILITY:
            failures.append(_failure(line, case_id, "invalid_fact", f"{prefix}.runtime_eligibility is invalid"))
        derived = derive_runtime_eligibility(fact)
        if fact["runtime_eligibility"] != derived:
            failures.append(_failure(line, case_id, "eligibility_contradiction", f"{prefix}.runtime_eligibility must be {derived}"))
        if not _dependency_sets(fact["minimal_dependency_sets"]):
            failures.append(_failure(line, case_id, "invalid_fact", f"{prefix}.minimal_dependency_sets must contain non-empty duplicate-free path sets"))
        spans = fact["evidence_spans"]
        if not isinstance(spans, list) or not spans or not all(_evidence_span(span) for span in spans):
            failures.append(_failure(line, case_id, "invalid_fact", f"{prefix}.evidence_spans are invalid"))
    if len(fact_ids) != len(set(fact_ids)):
        failures.append(_failure(line, case_id, "duplicate_fact_id", "fact ids must be unique within a case"))
    if not isinstance(record["runtime_gold_emit"], bool):
        failures.append(_failure(line, case_id, "invalid_field", "runtime_gold_emit must be boolean"))
    elif record["runtime_gold_emit"] != derive_runtime_gold_emit(facts):
        failures.append(_failure(line, case_id, "runtime_emit_contradiction", "runtime_gold_emit must be derived from eligible facts"))
    return failures


def validate_conditioned_records(records: Iterable[dict[str, Any]]) -> list[dict[str, Any]]:
    failures: list[dict[str, Any]] = []
    seen: set[Any] = set()
    for line, record in enumerate(records, 1):
        failures.extend(validate_conditioned_gold(record, line))
        case_id = record.get("case_id")
        if case_id in seen:
            failures.append(_failure(line, case_id, "duplicate_record", repr(case_id)))
        seen.add(case_id)
    return failures


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("input")
    args = parser.parse_args(argv)
    rows, failures = read_jsonl(args.input)
    failures.extend(validate_conditioned_records(rows))
    json.dump({"valid": not failures, "records": len(rows), "protocol_failures": failures}, sys.stdout, sort_keys=True)
    sys.stdout.write("\n")
    return 0 if not failures else 2


if __name__ == "__main__":
    raise SystemExit(main())
