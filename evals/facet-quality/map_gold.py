#!/usr/bin/env python3
"""Map fixture gold annotations onto private blind IDs for scoring."""

from __future__ import annotations

import argparse
import json
from pathlib import Path
from typing import Any

from validate_cases import read_jsonl, validate_records

GOLD_FIELDS = (
    "gold_emit",
    "gold_atomic_facts",
    "minimal_dependency_sets",
    "forbidden_attributions",
    "contradictions",
    "eligibility_reason",
)


def map_gold(
    fixtures: list[dict[str, Any]], mapping: list[dict[str, Any]]
) -> list[dict[str, Any]]:
    by_id = {row.get("case_id"): row for row in fixtures}
    if None in by_id or len(by_id) != len(fixtures):
        raise ValueError("fixture case_id values must be present and unique")

    result: list[dict[str, Any]] = []
    used: set[str] = set()
    for row in mapping:
        blind_id = row.get("blind_id")
        source_id = row.get("case_id")
        if not isinstance(blind_id, str) or not blind_id or not isinstance(source_id, str):
            raise ValueError("mapping rows require blind_id and case_id strings")
        if blind_id in used:
            raise ValueError(f"duplicate blind_id: {blind_id}")
        fixture = by_id.get(source_id)
        if fixture is None:
            raise ValueError(f"mapping references missing fixture: {source_id}")
        gold = {"case_id": blind_id}
        for field in GOLD_FIELDS:
            if field in fixture:
                gold[field] = fixture[field]
        result.append(gold)
        used.add(blind_id)

    failures = validate_records(result, "gold")
    if failures:
        raise ValueError(json.dumps(failures, sort_keys=True, ensure_ascii=False))
    return result


def write_jsonl(path: Path, rows: list[dict[str, Any]]) -> None:
    with path.open("x", encoding="utf-8") as handle:
        for row in rows:
            handle.write(json.dumps(row, sort_keys=True, ensure_ascii=False) + "\n")


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("fixtures", help="unblinded calibration fixture JSONL")
    parser.add_argument("mapping", help="private mapping emitted by blind.py")
    parser.add_argument("output", help="new blinded gold JSONL")
    args = parser.parse_args(argv)

    fixtures, fixture_failures = read_jsonl(args.fixtures)
    mapping, mapping_failures = read_jsonl(args.mapping)
    failures = fixture_failures + mapping_failures
    if failures:
        parser.error(json.dumps(failures, sort_keys=True, ensure_ascii=False))
    try:
        rows = map_gold(fixtures, mapping)
        write_jsonl(Path(args.output), rows)
    except (OSError, ValueError) as error:
        parser.error(str(error))
    print(json.dumps({"records": len(rows), "output": args.output}, sort_keys=True))
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
