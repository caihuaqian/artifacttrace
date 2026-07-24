#!/usr/bin/env python3
"""Build blind human-annotation packets from frozen, materialized inputs only."""
from __future__ import annotations

import argparse
import hashlib
import json
import secrets
from pathlib import Path

LABEL_KEYS = {
    "gold_emit", "gold_atomic_facts", "minimal_dependency_sets",
    "forbidden_attributions", "contradictions", "eligibility_reason",
    "eligible", "eligibility", "quality", "hard_gates", "label", "labels",
    "adjudication", "annotator_id",
}
EVIDENCE_FIELDS = (
    "primary_path", "primary_snapshot", "associated_snapshots", "observation",
    "existing_facets", "existing_facets_status",
)
PRODUCER_FIELDS = ("emitted", "facets", "facet", "dependencies", "downstream_events")


def read_jsonl(path: Path) -> list[dict]:
    if not path.is_file():
        raise ValueError(f"missing input: {path}")
    rows = []
    for number, line in enumerate(path.read_text(encoding="utf-8").splitlines(), 1):
        if line.strip():
            try:
                row = json.loads(line)
            except json.JSONDecodeError as error:
                raise ValueError(f"{path}:{number}: {error}") from error
            if not isinstance(row, dict):
                raise ValueError(f"{path}:{number}: expected object")
            rows.append(row)
    return rows


def reject_labels(value: object, where: str) -> None:
    if isinstance(value, dict):
        for key, child in value.items():
            if key.lower() in LABEL_KEYS:
                raise ValueError(f"label-like field {key!r} forbidden in {where}")
            reject_labels(child, where)
    elif isinstance(value, list):
        for child in value:
            reject_labels(child, where)


def load_manifest(path: Path) -> dict:
    data = json.loads(path.read_text(encoding="utf-8"))
    if not isinstance(data, dict) or not isinstance(data.get("slots"), list):
        raise ValueError("manifest must contain slots[]")
    return data


def load_gold_lock(path: Path) -> dict:
    if not path.is_file():
        raise ValueError(f"missing B1 gold lock manifest: {path}")
    data = json.loads(path.read_text(encoding="utf-8"))
    if not isinstance(data, dict) or not isinstance(data.get("adjudicated_sha256"), str):
        raise ValueError("gold lock manifest requires adjudicated_sha256")
    digest = data["adjudicated_sha256"]
    if len(digest) != 64 or any(ch not in "0123456789abcdef" for ch in digest):
        raise ValueError("gold lock adjudicated_sha256 must be 64 lowercase hex")
    if data.get("phase") != "B1" or data.get("status") != "locked":
        raise ValueError("gold lock manifest must declare phase=B1 and status=locked")
    return data


def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("--manifest", type=Path, required=True)
    parser.add_argument("--cases", type=Path, required=True,
                        help="canonical materialized cases JSONL")
    parser.add_argument("--frozen-base", type=Path, required=True,
                        help="frozen pre-emission base JSONL")
    parser.add_argument("--phase", choices=("a", "b1", "b2"), required=True)
    parser.add_argument("--output", type=Path, required=True)
    parser.add_argument("--gold-lock-manifest", type=Path,
                        help="required for B2; records the locked adjudicated B1 SHA-256")
    parser.add_argument("--unlock-locked-phase-b", action="store_true")
    args = parser.parse_args()
    if args.phase == "b2" and args.gold_lock_manifest is None:
        parser.error("--gold-lock-manifest is required for phase b2")
    if args.phase != "b2" and args.gold_lock_manifest is not None:
        parser.error("--gold-lock-manifest is only valid for phase b2")

    manifest = load_manifest(args.manifest)
    gold_lock = load_gold_lock(args.gold_lock_manifest) if args.phase == "b2" else None
    slots = {row["slot_id"]: row for row in manifest["slots"]}
    cases = read_jsonl(args.cases)
    bases = read_jsonl(args.frozen_base)
    case_by_slot = {row.get("slot_id"): row for row in cases}
    base_by_slot = {row.get("slot_id"): row for row in bases}
    if None in case_by_slot or len(case_by_slot) != len(cases):
        raise ValueError("cases require unique slot_id")
    if None in base_by_slot or len(base_by_slot) != len(bases):
        raise ValueError("frozen base rows require unique slot_id")

    unknown = (set(case_by_slot) | set(base_by_slot)) - set(slots)
    if unknown:
        raise ValueError(f"inputs reference unknown slots: {sorted(unknown)}")
    materialized = set(case_by_slot) & set(base_by_slot)
    if set(case_by_slot) != set(base_by_slot):
        raise ValueError("each materialized case must have exactly one frozen base row")

    output = []
    mapping = []
    for slot_id in sorted(materialized):
        slot, case, base = slots[slot_id], case_by_slot[slot_id], base_by_slot[slot_id]
        if slot.get("source_acquisition_status") != "materialized":
            raise ValueError(f"{slot_id}: inputs exist but manifest status is not materialized")
        if args.phase in ("b1", "b2") and slot["split"] == "locked" and not args.unlock_locked_phase_b:
            raise ValueError("locked split phase-B is sealed; pass explicit unlock flag only after protocol unlock")
        reject_labels(case, f"case {slot_id}")
        reject_labels(base, f"base {slot_id}")
        blind_id = "fresh-" + secrets.token_hex(8)
        payload = {
            "blind_id": blind_id,
            "phase": args.phase.upper(),
            "domain": slot["domain"],
            "language": slot["language"],
            "content_type": slot["content_type"],
            "scenario": slot["scenario"],
        }
        for field in EVIDENCE_FIELDS:
            if field in case:
                payload[field] = case[field]
        payload["base_summary"] = base.get("base_summary")
        payload["base_facets"] = base.get("base_facets", [])
        if args.phase == "b2":
            for field in PRODUCER_FIELDS:
                if field in case:
                    payload[field] = case[field]
            if "facets" not in payload:
                raise ValueError(f"{slot_id}: phase B2 requires authoritative facets")
        output.append(payload)
        mapping.append({"blind_id": blind_id, "slot_id": slot_id})

    if args.output.exists():
        raise ValueError(f"refusing to overwrite output directory: {args.output}")
    args.output.mkdir(parents=True)
    packet = args.output / f"phase-{args.phase}.jsonl"
    private = args.output / "private-mapping.jsonl"
    packet.write_text("".join(json.dumps(row, ensure_ascii=False) + "\n" for row in output), encoding="utf-8")
    private.write_text("".join(json.dumps(row, ensure_ascii=False) + "\n" for row in mapping), encoding="utf-8")
    digest = hashlib.sha256(packet.read_bytes()).hexdigest()
    (args.output / "packet-manifest.json").write_text(json.dumps({
        "design_id": manifest.get("design_id"), "phase": args.phase.upper(),
        "case_count": len(output), "packet_sha256": digest,
        "locked_phase_b_unlocked": bool(args.unlock_locked_phase_b),
        "gold_lock_adjudicated_sha256": gold_lock["adjudicated_sha256"] if gold_lock else None,
    }, ensure_ascii=False, indent=2) + "\n", encoding="utf-8")
    return 0


if __name__ == "__main__":
    try:
        raise SystemExit(main())
    except ValueError as error:
        raise SystemExit(f"error: {error}")
