#!/usr/bin/env python3
"""Fail-closed validation for the frozen fresh calibration split and packets."""
from __future__ import annotations

import argparse
import json
from collections import Counter, defaultdict
from pathlib import Path

LABEL_KEYS = {
    "gold_emit", "gold_atomic_facts", "minimal_dependency_sets", "eligible",
    "eligibility", "eligibility_reason", "quality", "hard_gates", "label",
    "labels", "adjudication", "annotator_id",
}
REQUIRED = {"slot_id", "split", "domain", "language", "content_type", "family_id", "scenario", "source_acquisition_status"}
SCENARIOS = {"base_absent", "base_partial", "base_full", "skip", "compound", "conversion", "cross_file", "duplicate", "contradiction", "attribution"}


def scan_labels(value: object, path: str = "$") -> list[str]:
    found = []
    if isinstance(value, dict):
        for key, child in value.items():
            child_path = f"{path}.{key}"
            if key.lower() in LABEL_KEYS:
                found.append(child_path)
            found.extend(scan_labels(child, child_path))
    elif isinstance(value, list):
        for index, child in enumerate(value):
            found.extend(scan_labels(child, f"{path}[{index}]") )
    return found


def load_json(path: Path) -> object:
    try:
        return json.loads(path.read_text(encoding="utf-8"))
    except (OSError, json.JSONDecodeError) as error:
        raise ValueError(f"cannot read {path}: {error}") from error


def load_jsonl(path: Path) -> list[dict]:
    rows = []
    for number, line in enumerate(path.read_text(encoding="utf-8").splitlines(), 1):
        if line.strip():
            row = json.loads(line)
            if not isinstance(row, dict):
                raise ValueError(f"{path}:{number}: expected object")
            rows.append(row)
    return rows


def validate_manifest(data: object) -> list[str]:
    errors = []
    if not isinstance(data, dict) or not isinstance(data.get("slots"), list):
        return ["manifest must be an object containing slots[]"]
    slots = data["slots"]
    if len(slots) != 48:
        errors.append(f"expected 48 slots, got {len(slots)}")
    ids = [row.get("slot_id") for row in slots if isinstance(row, dict)]
    if len(ids) != len(set(ids)):
        errors.append("slot_id values are not unique")
    counts = Counter(row.get("split") for row in slots if isinstance(row, dict))
    if counts != Counter({"dev": 32, "locked": 16}):
        errors.append(f"split counts must be dev=32 locked=16, got {dict(counts)}")
    families: dict[str, set[str]] = defaultdict(set)
    for index, row in enumerate(slots):
        where = f"slots[{index}]"
        if not isinstance(row, dict):
            errors.append(f"{where}: expected object")
            continue
        missing = REQUIRED - row.keys()
        if missing:
            errors.append(f"{where}: missing {sorted(missing)}")
            continue
        if row["domain"] not in {"code", "literature"}:
            errors.append(f"{where}: invalid domain")
        if row["scenario"] not in SCENARIOS:
            errors.append(f"{where}: invalid scenario {row['scenario']!r}")
        if row["source_acquisition_status"] not in {"pending", "materialized", "excluded"}:
            errors.append(f"{where}: invalid acquisition status")
        families[row["family_id"]].add(row["split"])
        leaked = scan_labels(row, where)
        if leaked:
            errors.append(f"{where}: label fields forbidden in manifest: {leaked}")
    for family, splits in families.items():
        if len(splits) > 1:
            errors.append(f"family {family!r} crosses splits: {sorted(splits)}")
    # Frozen design has balanced domains in each split and every required scenario represented overall.
    for split, expected in (("dev", 16), ("locked", 8)):
        domains = Counter(row.get("domain") for row in slots if isinstance(row, dict) and row.get("split") == split)
        if domains != Counter({"code": expected, "literature": expected}):
            errors.append(f"{split} domain strata must be balanced, got {dict(domains)}")
    scenarios = Counter(row.get("scenario") for row in slots if isinstance(row, dict))
    missing_scenarios = SCENARIOS - scenarios.keys()
    if missing_scenarios:
        errors.append(f"missing scenario strata: {sorted(missing_scenarios)}")
    return errors


def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("--manifest", type=Path, required=True)
    parser.add_argument("--public-packet", type=Path, action="append", default=[])
    args = parser.parse_args()
    errors = validate_manifest(load_json(args.manifest))
    for path in args.public_packet:
        try:
            rows = load_jsonl(path)
        except (OSError, json.JSONDecodeError, ValueError) as error:
            errors.append(str(error))
            continue
        for index, row in enumerate(rows):
            leaked = scan_labels(row)
            if leaked:
                errors.append(f"{path}:{index + 1}: labels/provenance leaked: {leaked}")
            if "slot_id" in row or "split" in row or "family_id" in row:
                errors.append(f"{path}:{index + 1}: split identity leaked into public packet")
    if errors:
        for error in errors:
            print(f"ERROR: {error}")
        return 1
    data = load_json(args.manifest)
    print(f"OK: {len(data['slots'])} frozen slots; dev=32 locked=16; no family or label leakage")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
