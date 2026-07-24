#!/usr/bin/env python3
"""Build a producer-output-hidden annotation packet from canonical cases."""

from __future__ import annotations

import argparse
import json
from pathlib import Path
from typing import Any

from validate_cases import read_jsonl, validate_records

ALLOWED = (
    "case_id", "logical_case_id", "primary_path", "primary_snapshot", "associated_snapshots",
    "observation", "base_summary", "existing_facets", "existing_facets_status",
)
FORBIDDEN = {"emitted", "facet", "dependencies", "version", "outcome", "provenance", "downstream_events", "memory_metadata"}


def build_packet(records: list[dict[str, Any]], case_ids: list[str]) -> list[dict[str, Any]]:
    failures = validate_records(records, "case")
    if failures:
        raise ValueError(f"invalid canonical cases: {failures}")
    if not case_ids:
        raise ValueError("an explicit non-empty case whitelist is required")
    by_id = {row["case_id"]: row for row in records}
    if len(by_id) != len(records):
        raise ValueError("duplicate case_id")
    requested = set(case_ids)
    if len(requested) != len(case_ids):
        raise ValueError("duplicate whitelist case_id")
    missing = sorted(requested - set(by_id))
    if missing:
        raise ValueError(f"whitelist contains unknown cases: {missing}")
    packet = [{key: by_id[case_id][key] for key in ALLOWED if key in by_id[case_id]} for case_id in case_ids]
    serialized = json.dumps(packet)
    if any(f'"{key}"' in serialized for key in FORBIDDEN):
        raise AssertionError("producer output leaked into annotation packet")
    return packet


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("cases")
    parser.add_argument("--case-id", action="append", required=True, dest="case_ids")
    parser.add_argument("--output", required=True)
    args = parser.parse_args(argv)
    records, failures = read_jsonl(args.cases)
    if failures:
        parser.error(f"invalid JSONL: {failures}")
    try:
        packet = build_packet(records, args.case_ids)
    except ValueError as error:
        parser.error(str(error))
    output = Path(args.output)
    if output.exists():
        parser.error("output already exists")
    output.write_text("".join(json.dumps(row, sort_keys=True, ensure_ascii=False) + "\n" for row in packet), encoding="utf-8")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
