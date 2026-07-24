#!/usr/bin/env python3
"""Create or validate frozen paired v4/v5 input checkpoints."""

from __future__ import annotations

import argparse
import hashlib
import json
import sys
from pathlib import Path
from typing import Any

from validate_cases import read_jsonl, validate_records

FROZEN_FIELDS = ("primary_path", "primary_snapshot", "associated_snapshots", "observation", "base_summary", "existing_facets", "existing_facets_status")


def _digest(value: Any) -> str:
    data = json.dumps(value, sort_keys=True, ensure_ascii=False, separators=(",", ":")).encode()
    return hashlib.sha256(data).hexdigest()


def create_checkpoint(cases: list[dict[str, Any]]) -> dict[str, Any]:
    failures = validate_records(cases, "case")
    if failures:
        raise ValueError(f"invalid cases: {failures}")
    entries = []
    for case in sorted(cases, key=lambda row: row["case_id"]):
        frozen = {field: case.get(field) for field in FROZEN_FIELDS}
        entries.append({
            "case_id": case["case_id"],
            "logical_case_id": case.get("logical_case_id", case["case_id"]),
            "snapshot_hash": _digest({"primary_snapshot": case["primary_snapshot"], "associated_snapshots": case["associated_snapshots"]}),
            "base_hash": _digest(case["base_summary"]),
            "existing_hash": _digest({"facets": case["existing_facets"], "status": case.get("existing_facets_status", "known")}),
            "frozen_input_hash": _digest(frozen),
        })
    return {"schema_version": "paired-checkpoint-v1", "cases": entries, "checkpoint_hash": _digest(entries)}


def validate_checkpoint(checkpoint: dict[str, Any], v4: list[dict[str, Any]], v5: list[dict[str, Any]]) -> list[dict[str, Any]]:
    failures: list[dict[str, Any]] = []
    try:
        expected_v4 = create_checkpoint(v4)
        expected_v5 = create_checkpoint(v5)
    except ValueError as error:
        return [{"code": "invalid_input", "message": str(error)}]
    if checkpoint.get("schema_version") != "paired-checkpoint-v1" or checkpoint.get("checkpoint_hash") != _digest(checkpoint.get("cases")):
        failures.append({"code": "invalid_checkpoint", "message": "checkpoint schema/hash is invalid"})
    if expected_v4 != expected_v5:
        failures.append({"code": "pair_input_mismatch", "message": "v4 and v5 frozen inputs differ"})
    if checkpoint != expected_v4:
        failures.append({"code": "checkpoint_input_mismatch", "message": "inputs do not match frozen checkpoint"})
    return failures


def _load(path: str) -> list[dict[str, Any]]:
    rows, failures = read_jsonl(path)
    if failures:
        raise ValueError(f"invalid JSONL {path}: {failures}")
    return rows


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    sub = parser.add_subparsers(dest="command", required=True)
    create = sub.add_parser("create")
    create.add_argument("cases")
    create.add_argument("--output", required=True)
    validate = sub.add_parser("validate")
    validate.add_argument("checkpoint")
    validate.add_argument("--v4", required=True)
    validate.add_argument("--v5", required=True)
    args = parser.parse_args(argv)
    if args.command == "create":
        output = Path(args.output)
        if output.exists():
            parser.error("output already exists")
        output.write_text(json.dumps(create_checkpoint(_load(args.cases)), indent=2, sort_keys=True) + "\n", encoding="utf-8")
        return 0
    checkpoint = json.loads(Path(args.checkpoint).read_text(encoding="utf-8"))
    failures = validate_checkpoint(checkpoint, _load(args.v4), _load(args.v5))
    json.dump({"valid": not failures, "protocol_failures": failures}, sys.stdout, sort_keys=True)
    sys.stdout.write("\n")
    return 0 if not failures else 2


if __name__ == "__main__":
    raise SystemExit(main())
