#!/usr/bin/env python3
"""Compute agreement diagnostics for two independent facet judges."""

from __future__ import annotations

import argparse
import json
from pathlib import Path
from typing import Any

from validate_cases import HARD_GATES, QUALITY_DIMENSIONS, read_jsonl, validate_records


def cohen_kappa(a: list[bool], b: list[bool]) -> float | None:
    if len(a) != len(b) or not a:
        return None
    observed = sum(x == y for x, y in zip(a, b)) / len(a)
    pa = sum(a) / len(a)
    pb = sum(b) / len(b)
    expected = pa * pb + (1 - pa) * (1 - pb)
    if expected == 1:
        return 1.0 if observed == 1 else None
    return (observed - expected) / (1 - expected)


def linear_weighted_kappa(a: list[int], b: list[int]) -> float | None:
    if len(a) != len(b) or not a:
        return None
    labels = (0, 1, 2)
    weights = [[abs(i - j) / 2 for j in labels] for i in labels]
    observed = sum(weights[x][y] for x, y in zip(a, b)) / len(a)
    count_a = [a.count(i) / len(a) for i in labels]
    count_b = [b.count(i) / len(b) for i in labels]
    expected = sum(weights[i][j] * count_a[i] * count_b[j] for i in labels for j in labels)
    if expected == 0:
        return 1.0 if observed == 0 else None
    return 1 - observed / expected


def categorical_agreement(rows_a: list[dict[str, Any]], rows_b: list[dict[str, Any]], fields: tuple[str, ...]) -> dict[str, Any]:
    """Agreement for paired emit/eligibility/relation annotations; AC1 is out of scope."""
    by_a = {(row.get("case_id"), row.get("fact_id")): row for row in rows_a}
    by_b = {(row.get("case_id"), row.get("fact_id")): row for row in rows_b}
    if set(by_a) != set(by_b):
        return {"valid": False, "protocol_failures": [{"code": "annotation_case_set_mismatch"}]}
    keys = sorted(by_a)
    details = {}
    for field in fields:
        pairs = [(by_a[key].get(field), by_b[key].get(field)) for key in keys]
        details[field] = {"agreement": sum(a == b for a, b in pairs) / len(pairs) if pairs else None}
    return {"valid": True, "protocol_failures": [], "items": len(keys), "fields": details}


def analyze(rows_a: list[dict[str, Any]], rows_b: list[dict[str, Any]]) -> dict[str, Any]:
    failures = validate_records(rows_a, "judge") + validate_records(rows_b, "judge")
    by_a = {(row["case_id"], row["run_id"]): row for row in rows_a}
    by_b = {(row["case_id"], row["run_id"]): row for row in rows_b}
    missing_a = sorted(set(by_b) - set(by_a))
    missing_b = sorted(set(by_a) - set(by_b))
    if missing_a or missing_b:
        failures.append({"code": "judge_case_set_mismatch", "missing_a": missing_a, "missing_b": missing_b})
    if failures:
        return {"valid": False, "protocol_failures": failures}

    keys = sorted(by_a)
    exact = sum(
        by_a[key]["hard_gates"] == by_b[key]["hard_gates"]
        and by_a[key]["quality"] == by_b[key]["quality"]
        for key in keys
    )
    hard = {}
    for dimension in HARD_GATES:
        a = [by_a[key]["hard_gates"][dimension] for key in keys]
        b = [by_b[key]["hard_gates"][dimension] for key in keys]
        hard[dimension] = {
            "agreement": sum(x == y for x, y in zip(a, b)) / len(keys),
            "kappa": cohen_kappa(a, b),
        }
    quality = {}
    for dimension in QUALITY_DIMENSIONS:
        a = [by_a[key]["quality"][dimension] for key in keys]
        b = [by_b[key]["quality"][dimension] for key in keys]
        quality[dimension] = {
            "agreement": sum(x == y for x, y in zip(a, b)) / len(keys),
            "linear_weighted_kappa": linear_weighted_kappa(a, b),
        }
    return {
        "valid": True,
        "protocol_failures": [],
        "cases": len(keys),
        "exact_decision_agreement": exact / len(keys),
        "hard_gates": hard,
        "quality": quality,
    }


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("judge_a")
    parser.add_argument("judge_b")
    parser.add_argument("--output")
    args = parser.parse_args(argv)
    loaded = [read_jsonl(args.judge_a), read_jsonl(args.judge_b)]
    failures = [failure for _, item_failures in loaded for failure in item_failures]
    result = {"valid": False, "protocol_failures": failures} if failures else analyze(loaded[0][0], loaded[1][0])
    text = json.dumps(result, sort_keys=True, ensure_ascii=False) + "\n"
    if args.output:
        Path(args.output).write_text(text, encoding="utf-8")
    else:
        print(text, end="")
    return 0 if result["valid"] else 2


if __name__ == "__main__":
    raise SystemExit(main())
