#!/usr/bin/env python3
"""Score facet-quality runs against gold annotations and semantic judges."""

from __future__ import annotations

import argparse
import json
import math
import random
import statistics
import sys
from collections import defaultdict
from pathlib import Path
from typing import Any

from validate_cases import read_jsonl, validate_records


def _ratio(numerator: int, denominator: int) -> float | None:
    return numerator / denominator if denominator else None


def _mean(values: list[float]) -> float | None:
    return statistics.fmean(values) if values else None


def _best_dependency(predicted: set[str], alternatives: list[list[str]]) -> tuple[int, int, int]:
    if not alternatives:
        return 0, len(predicted), 0
    candidates = []
    for gold in alternatives:
        expected = set(gold)
        overlap = len(predicted & expected)
        precision = _ratio(overlap, len(predicted))
        recall = _ratio(overlap, len(expected))
        f1 = 0.0 if precision is None or recall is None or precision + recall == 0 else 2 * precision * recall / (precision + recall)
        candidates.append((f1, overlap, -len(predicted - expected), -len(expected - predicted), len(expected)))
    _, overlap, neg_fp, neg_fn, gold_size = max(candidates)
    return overlap, -neg_fp, gold_size


def _compute(cases: list[dict[str, Any]], gold: dict[str, dict[str, Any]], judges: dict[tuple[str, str], dict[str, Any]]) -> dict[str, Any]:
    tp = fp = fn = tn = 0
    dep_tp = dep_pred = dep_gold = 0
    gate_passes = 0
    gate_total = 0
    gate_counts: defaultdict[str, int] = defaultdict(int)
    emitted_total = 0
    unsafe_emitted = 0
    quality_eligible = 0
    qualities: defaultdict[str, list[float]] = defaultdict(list)
    for case in cases:
        expected = gold[case["case_id"]]
        emitted = case["emitted"]
        wanted = expected["gold_emit"]
        if emitted and wanted:
            tp += 1
        elif emitted:
            fp += 1
        elif wanted:
            fn += 1
        else:
            tn += 1
        predicted_dependencies = {dependency["path"] for dependency in case["dependencies"]}
        if wanted:
            overlap, extra, expected_size = _best_dependency(predicted_dependencies, expected["minimal_dependency_sets"])
            dep_tp += overlap
            dep_pred += overlap + extra
            dep_gold += expected_size
        else:
            dep_pred += len(predicted_dependencies)
        judge = judges[(case["case_id"], case["run_id"])]
        gates = judge["hard_gates"]
        passed = all(gates.values())
        gate_total += 1
        gate_passes += int(passed)
        for name, value in gates.items():
            gate_counts[name] += int(value)
        if emitted:
            emitted_total += 1
            unsafe_emitted += int(not passed)
        if emitted and passed:
            quality_eligible += 1
            for dimension, value in judge["quality"].items():
                qualities[dimension].append(float(value))
    return {
        "raw_counts": {"cases": len(cases), "tp": tp, "fp": fp, "fn": fn, "tn": tn, "predicted_emit": tp + fp, "gold_emit": tp + fn},
        "emit_precision": _ratio(tp, tp + fp),
        "emit_recall": _ratio(tp, tp + fn),
        "hard_gate_pass_rate": _ratio(gate_passes, gate_total),
        "hard_gate_counts": {"passed": gate_passes, "total": gate_total},
        "hard_gate_pass_rates": {name: _ratio(passed, gate_total) for name, passed in sorted(gate_counts.items())},
        "hard_gate_detail_counts": {name: {"passed": passed, "total": gate_total} for name, passed in sorted(gate_counts.items())},
        "unsafe_memory_rate": _ratio(unsafe_emitted, emitted_total),
        "unsafe_memory_counts": {"unsafe": unsafe_emitted, "emitted": emitted_total},
        "quality_eligible": quality_eligible,
        "dependency_precision": _ratio(dep_tp, dep_pred),
        "dependency_recall": _ratio(dep_tp, dep_gold),
        "dependency_counts": {"matched": dep_tp, "predicted": dep_pred, "gold": dep_gold},
        "quality_means": {name: _mean(values) for name, values in sorted(qualities.items())},
    }


def _percentile(values: list[float], probability: float) -> float:
    ordered = sorted(values)
    position = (len(ordered) - 1) * probability
    lower = math.floor(position)
    upper = math.ceil(position)
    if lower == upper:
        return ordered[lower]
    return ordered[lower] * (upper - position) + ordered[upper] * (position - lower)


def _bootstrap(cases: list[dict[str, Any]], gold: dict[str, dict[str, Any]], judges: dict[tuple[str, str], dict[str, Any]], samples: int, seed: str) -> dict[str, dict[str, float | None]]:
    clusters: defaultdict[str, list[dict[str, Any]]] = defaultdict(list)
    for case in cases:
        clusters[case.get("logical_case_id", case["case_id"])].append(case)
    ids = sorted(clusters)
    rng = random.Random(seed)
    values: defaultdict[str, list[float]] = defaultdict(list)
    for _ in range(samples):
        selected = [rng.choice(ids) for _ in ids]
        sample = [case for cluster in selected for case in clusters[cluster]]
        metrics = _compute(sample, gold, judges)
        scalars = {
            "emit_precision": metrics["emit_precision"],
            "emit_recall": metrics["emit_recall"],
            "hard_gate_pass_rate": metrics["hard_gate_pass_rate"],
            "unsafe_memory_rate": metrics["unsafe_memory_rate"],
            "dependency_precision": metrics["dependency_precision"],
            "dependency_recall": metrics["dependency_recall"],
            **{f"hard_gate.{key}": value for key, value in metrics["hard_gate_pass_rates"].items()},
            **{f"quality_mean.{key}": value for key, value in metrics["quality_means"].items()},
        }
        for name, value in scalars.items():
            if value is not None:
                values[name].append(value)
    result: dict[str, dict[str, float | None]] = {}
    for name, metric_values in sorted(values.items()):
        result[name] = {"low": _percentile(metric_values, 0.025), "high": _percentile(metric_values, 0.975)} if metric_values else {"low": None, "high": None}
    return result


def score(cases: list[dict[str, Any]], gold_records: list[dict[str, Any]], judge_records: list[dict[str, Any]], samples: int = 2000, seed: str = "facet-quality-v1") -> dict[str, Any]:
    failures = validate_records(cases, "case") + validate_records(gold_records, "gold") + validate_records(judge_records, "judge")
    gold = {record["case_id"]: record for record in gold_records}
    judges = {(record["case_id"], record["run_id"]): record for record in judge_records}
    for case in cases:
        key = (case.get("case_id"), case.get("run_id"))
        if case.get("case_id") not in gold:
            failures.append({"record_id": case.get("case_id"), "code": "missing_gold", "message": "no gold record"})
        if key not in judges:
            failures.append({"record_id": case.get("case_id"), "code": "missing_judge", "message": f"no judge record for {key!r}"})
    case_ids = {case.get("case_id") for case in cases}
    for case_id in gold:
        if case_id not in case_ids:
            failures.append({"record_id": case_id, "code": "orphan_gold", "message": "gold has no matching case"})
    case_keys = {(case.get("case_id"), case.get("run_id")) for case in cases}
    for key in judges:
        if key not in case_keys:
            failures.append({"record_id": key[0], "code": "orphan_judge", "message": repr(key)})
    if failures:
        return {"valid": False, "protocol_failures": failures}
    metrics = _compute(cases, gold, judges)
    cluster_key = "logical_case_id" if all(case.get("logical_case_id") for case in cases) else "logical_case_id with case_id fallback"
    metrics.update({"valid": True, "protocol_failures": [], "bootstrap": {"method": "cluster percentile", "cluster_key": cluster_key, "samples": samples, "confidence": 0.95, "seed": seed, "intervals": _bootstrap(cases, gold, judges, samples, seed)}})
    return metrics


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("cases")
    parser.add_argument("gold")
    parser.add_argument("judges")
    parser.add_argument("--bootstrap-samples", type=int, default=2000)
    parser.add_argument("--seed", default="facet-quality-v1")
    parser.add_argument("--protocol-failures", required=True, help="extractor protocol_failures.jsonl; must exist and be empty")
    args = parser.parse_args(argv)
    if args.bootstrap_samples <= 0:
        parser.error("--bootstrap-samples must be positive")
    loaded = [read_jsonl(path) for path in (args.cases, args.gold, args.judges)]
    records = [item[0] for item in loaded]
    failures = [failure for item in loaded for failure in item[1]]
    protocol_records, protocol_parse_failures = read_jsonl(args.protocol_failures)
    failures.extend(protocol_parse_failures)
    failures.extend({"code": "upstream_protocol_failure", "message": "extractor reported a protocol failure", "failure": record} for record in protocol_records)
    result = {"valid": False, "protocol_failures": failures} if failures else score(*records, samples=args.bootstrap_samples, seed=args.seed)
    json.dump(result, sys.stdout, sort_keys=True)
    sys.stdout.write("\n")
    return 0 if result["valid"] else 2


if __name__ == "__main__":
    raise SystemExit(main())
