#!/usr/bin/env python3
"""Mechanical validation for fresh B1 gold and B2 per-facet aggregation."""
from __future__ import annotations

import argparse
import json
import re
from pathlib import Path
from typing import Any

import sys
sys.path.insert(0, str(Path(__file__).resolve().parents[2]))
from runtime_gold import validate_conditioned_gold  # noqa: E402
from validate_cases import HARD_GATES, QUALITY_DIMENSIONS  # noqa: E402


ANNOTATOR = re.compile(r"^ann-[A-Z0-9]{4,12}$")


def _identity(row: dict[str, Any]) -> list[str]:
    errors = []
    if not isinstance(row.get("blind_id"), str) or not row["blind_id"].strip():
        errors.append("blind_id must be non-empty")
    if not isinstance(row.get("annotator_id"), str) or not ANNOTATOR.fullmatch(row["annotator_id"]):
        errors.append("annotator_id must match ann-[A-Z0-9]{4,12}")
    return errors


def validate_b1(row: dict[str, Any]) -> list[str]:
    errors = _identity(row)
    if row.get("phase") != "B1": return errors + ["phase must be B1"]
    blind_id = row.get("blind_id") if isinstance(row.get("blind_id"), str) and row["blind_id"].strip() else "invalid"
    conditioned = {
        "case_id": blind_id,
        "logical_case_id": blind_id,
        "source_candidate_facts": row.get("source_candidate_facts"),
        "runtime_gold_emit": row.get("runtime_gold_emit"),
    }
    errors.extend(f"{failure['code']}: {failure['message']}" for failure in validate_conditioned_gold(conditioned))
    return errors


def _gates(value: Any) -> bool:
    return isinstance(value, dict) and set(value) == set(HARD_GATES) and all(isinstance(v, bool) for v in value.values())


def _quality(value: Any) -> bool:
    return isinstance(value, dict) and set(value) == set(QUALITY_DIMENSIONS) and all(isinstance(v, int) and not isinstance(v, bool) and 0 <= v <= 2 for v in value.values())


def validate_b2(row: dict[str, Any]) -> list[str]:
    errors = _identity(row)
    if row.get("phase") != "B2": return errors + ["phase must be B2"]
    count, reviews = row.get("facet_count"), row.get("facet_reviews")
    if not isinstance(count, int) or isinstance(count, bool) or not 0 <= count <= 3: errors.append("facet_count must be 0-3"); return errors
    if not isinstance(reviews, list) or len(reviews) != count: errors.append("facet_reviews length must equal facet_count"); return errors
    if [r.get("facet_index") for r in reviews if isinstance(r, dict)] != list(range(count)): errors.append("facet review indexes must be contiguous")
    if any(not isinstance(r, dict) or not _gates(r.get("hard_gates")) or not _quality(r.get("quality")) for r in reviews): errors.append("invalid facet review")
    if not _gates(row.get("hard_gates")) or not _quality(row.get("quality")): errors.append("invalid case aggregate"); return errors
    if reviews:
        for gate in HARD_GATES:
            if row["hard_gates"][gate] != all(r["hard_gates"][gate] for r in reviews): errors.append(f"hard gate {gate} must be facet AND")
        for dimension in QUALITY_DIMENSIONS:
            if row["quality"][dimension] != min(r["quality"][dimension] for r in reviews): errors.append(f"quality {dimension} must be facet minimum")
    return errors


def main() -> int:
    parser = argparse.ArgumentParser(); parser.add_argument("input", type=Path); parser.add_argument("--phase", choices=("b1", "b2"), required=True); args = parser.parse_args()
    validate = validate_b1 if args.phase == "b1" else validate_b2
    failures = []
    for line, text in enumerate(args.input.read_text(encoding="utf-8").splitlines(), 1):
        if text.strip():
            for error in validate(json.loads(text)): failures.append({"line": line, "error": error})
    print(json.dumps({"valid": not failures, "failures": failures}, sort_keys=True))
    return 0 if not failures else 1


if __name__ == "__main__": raise SystemExit(main())
