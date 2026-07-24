#!/usr/bin/env python3
"""Deterministically anonymize and shuffle facet-quality cases."""

from __future__ import annotations

import argparse
import hashlib
import json
import random
from pathlib import Path
from typing import Any

from validate_cases import read_jsonl, validate_records


def _anonymous(seed: str, kind: str, value: str) -> str:
    digest = hashlib.sha256(f"{seed}\0{kind}\0{value}".encode()).hexdigest()[:16]
    return f"{kind}-{digest}"


def _snapshot(value: Any) -> dict[str, Any]:
    if isinstance(value, str):
        return {"path": "unknown", "content": value, "content_hash": hashlib.sha256(value.encode()).hexdigest()}
    return {key: value[key] for key in ("path", "content", "content_hash") if key in value}


def blind_records(records: list[dict[str, Any]], seed: str) -> tuple[list[dict[str, Any]], list[dict[str, Any]]]:
    ordered = sorted(records, key=lambda item: (item["case_id"], item["run_id"]))
    random.Random(seed).shuffle(ordered)
    blinded: list[dict[str, Any]] = []
    mapping: list[dict[str, Any]] = []
    used: set[str] = set()
    for record in ordered:
        identity = f'{record["case_id"]}\0{record["run_id"]}'
        blind_id = _anonymous(seed, "blind", identity)
        logical = str(record.get("logical_case_id", record["case_id"]))
        logical_id = _anonymous(seed, "logical", logical)
        if blind_id in used:
            raise ValueError("anonymous identifier collision")
        used.add(blind_id)
        item = {
            "case_id": blind_id,
            "run_id": "anonymous",
            "logical_case_id": logical_id,
            "primary_path": record["primary_path"],
            "primary_snapshot": _snapshot(record["primary_snapshot"]),
            "associated_snapshots": [_snapshot(value) for value in record["associated_snapshots"]],
            "observation": record["observation"],
            "base_summary": record["base_summary"],
            "existing_facets": record["existing_facets"],
            "emitted": record["emitted"],
            "facets": [{
                "facet": value["facet"],
                "dependencies": [{
                    **{key: dependency[key] for key in ("path", "content_hash", "snapshot") if key in dependency},
                    "provenance": {"source": "redacted_for_blind_review"},
                } for dependency in value["dependencies"]],
                "claims": value["claims"],
            } for value in record["facets"]],
            "facet": record["facet"],
            "dependencies": [
                {
                    **{
                        key: dependency[key]
                        for key in ("path", "content_hash", "snapshot")
                        if key in dependency
                    },
                    "provenance": {"source": "redacted_for_blind_review"},
                }
                for dependency in record["dependencies"]
            ],
            "downstream_events": [],
        }
        if "existing_facets_status" in record:
            item["existing_facets_status"] = record["existing_facets_status"]
        blinded.append(item)
        mapping.append({
            "blind_id": blind_id, "logical_blind_id": logical_id,
            "case_id": record["case_id"], "run_id": record["run_id"],
            "logical_case_id": logical,
            "private_provenance": {
                key: value for key, value in record.items() if key not in item
            },
        })
    return blinded, sorted(mapping, key=lambda item: item["blind_id"])


def _write_jsonl(path: str | Path, records: list[dict[str, Any]]) -> None:
    with Path(path).open("w", encoding="utf-8") as handle:
        for record in records:
            handle.write(json.dumps(record, sort_keys=True, ensure_ascii=False) + "\n")


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("input")
    parser.add_argument("output")
    parser.add_argument("mapping")
    parser.add_argument("--seed", default="facet-quality-v1")
    args = parser.parse_args(argv)
    records, failures = read_jsonl(args.input)
    failures.extend(validate_records(records, "case"))
    if failures:
        raise SystemExit(json.dumps({"protocol_failures": failures}, sort_keys=True))
    blinded, mapping = blind_records(records, args.seed)
    _write_jsonl(args.output, blinded)
    _write_jsonl(args.mapping, mapping)
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
