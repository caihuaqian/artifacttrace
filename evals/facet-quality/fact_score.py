#!/usr/bin/env python3
"""Score paired v4/v5 outputs using explicit semantic claim annotations."""

from __future__ import annotations

import argparse
import json
import math
import random
import sys
from collections import defaultdict
from itertools import product
from pathlib import Path
from typing import Any

from runtime_gold import validate_conditioned_records
from validate_cases import read_jsonl

VARIANTS = {"v4", "v5"}


def _ratio(a: int, b: int) -> float | None:
    return a / b if b else None


def _percentile(values: list[float], p: float) -> float:
    values = sorted(values)
    pos = (len(values) - 1) * p
    lo, hi = math.floor(pos), math.ceil(pos)
    return values[lo] if lo == hi else values[lo] * (hi - pos) + values[hi] * (pos - lo)


def validate_output_annotations(rows: list[dict[str, Any]]) -> list[dict[str, Any]]:
    failures: list[dict[str, Any]] = []
    seen: set[tuple[Any, Any]] = set()
    required = {"case_id", "logical_case_id", "variant", "emitted", "claims", "dependency_paths"}
    claim_required = {"id", "claim", "source_fact_ids", "correct", "canonicalization_correct", "compound"}
    for line, row in enumerate(rows, 1):
        key = (row.get("case_id"), row.get("variant"))
        if key in seen:
            failures.append({"line": line, "code": "duplicate_output", "record_id": key})
        seen.add(key)
        if not isinstance(row, dict) or required - set(row):
            failures.append({"line": line, "code": "missing_field", "record_id": key})
            continue
        if row["variant"] not in VARIANTS or not isinstance(row["emitted"], bool):
            failures.append({"line": line, "code": "invalid_output", "record_id": key})
        if not isinstance(row["dependency_paths"], list) or not all(isinstance(x, str) and x for x in row["dependency_paths"]) or len(row["dependency_paths"]) != len(set(row["dependency_paths"])):
            failures.append({"line": line, "code": "invalid_dependencies", "record_id": key})
        claims = row["claims"]
        if not isinstance(claims, list) or (row["emitted"] != bool(claims)):
            failures.append({"line": line, "code": "emit_claim_contradiction", "record_id": key})
            continue
        ids = []
        for claim in claims:
            if not isinstance(claim, dict) or claim_required - set(claim):
                failures.append({"line": line, "code": "invalid_claim", "record_id": key})
                continue
            ids.append(claim["id"])
            if not all(isinstance(claim[x], bool) for x in ("correct", "canonicalization_correct", "compound")):
                failures.append({"line": line, "code": "invalid_claim", "record_id": key})
            if "span_valid" in claim and not isinstance(claim["span_valid"], bool):
                failures.append({"line": line, "code": "invalid_span_valid", "record_id": key})
            unknown = set(claim) - (claim_required | {"span_valid", "reason"})
            if unknown:
                failures.append({"line": line, "code": "unknown_claim_field", "record_id": key, "fields": sorted(unknown)})
            fact_ids = claim["source_fact_ids"]
            if not isinstance(fact_ids, list) or len(fact_ids) != len(set(fact_ids)) or not all(isinstance(x, str) and x for x in fact_ids):
                failures.append({"line": line, "code": "invalid_claim_mapping", "record_id": key})
            if claim["correct"] and not fact_ids:
                failures.append({"line": line, "code": "correct_claim_without_source", "record_id": key})
            if claim["canonicalization_correct"] and not claim["correct"]:
                failures.append({"line": line, "code": "canonicalization_contradiction", "record_id": key})
        if len(ids) != len(set(ids)):
            failures.append({"line": line, "code": "duplicate_claim_id", "record_id": key})
    return failures


def _best_dependency(predicted: set[str], fact_alternatives: list[list[list[str]]]) -> tuple[int, int, int]:
    """Select the best union formed by one sufficient dependency set per eligible fact."""
    if not fact_alternatives:
        return 0, len(predicted), 0
    scored = []
    for combination in product(*fact_alternatives):
        expected = set().union(*(set(paths) for paths in combination))
        overlap = len(predicted & expected)
        precision = _ratio(overlap, len(predicted))
        recall = _ratio(overlap, len(expected))
        f1 = 0.0 if precision is None or recall is None or precision + recall == 0 else 2 * precision * recall / (precision + recall)
        scored.append((f1, overlap, -len(predicted - expected), -len(expected - predicted), len(expected)))
    _, overlap, neg_extra, _, expected_size = max(scored)
    return overlap, overlap - neg_extra, expected_size


def _metrics(rows: list[dict[str, Any]], gold: dict[str, dict[str, Any]]) -> dict[str, Any]:
    tp = fp = fn = tn = excluded = 0
    eligible_total = eligible_covered = source_total = source_covered = claims_total = correct_eligible_claims = compound = canonical_denom = canonical_ok = 0
    dep_match = dep_pred = dep_gold = dependency_union_exact = dependency_union_total = 0
    span_valid = span_total = 0
    decisions: dict[str, bool] = {}
    for row in rows:
        facts = gold[row["case_id"]]["source_candidate_facts"]
        eligible = {f["id"]: f for f in facts if f["runtime_eligibility"] == "eligible"}
        source = {f["id"]: f for f in facts if all(f[field] for field in (
            "observation_supported", "snapshot_supported", "primary_correct", "durable", "useful"
        ))}
        uncertain = any(f["runtime_eligibility"] == "uncertain" for f in facts)
        determinate = bool(eligible) or not uncertain
        wanted = bool(eligible)
        if determinate:
            emitted = row["emitted"]
            tp += int(emitted and wanted); fp += int(emitted and not wanted)
            fn += int(not emitted and wanted); tn += int(not emitted and not wanted)
            decisions[row["case_id"]] = emitted == wanted
        else:
            excluded += 1
        claims = row["claims"]
        claims_total += len(claims)
        correct_eligible_claims += sum(
            c["correct"] and any(fact_id in eligible for fact_id in c["source_fact_ids"])
            for c in claims
        )
        compound += sum(c["compound"] for c in claims)
        canonical_denom += sum(c["correct"] for c in claims)
        canonical_ok += sum(c["correct"] and c["canonicalization_correct"] for c in claims)
        matched_eligible = {fact_id for c in claims if c["correct"] for fact_id in c["source_fact_ids"] if fact_id in eligible}
        matched_source = {fact_id for c in claims if c["correct"] for fact_id in c["source_fact_ids"] if fact_id in source}
        eligible_total += len(eligible); eligible_covered += len(matched_eligible)
        source_total += len(source); source_covered += len(matched_source)
        # Dependencies are judged only for eligible facts the output actually
        # claims to cover; requiring all eligible facts would conflate fact
        # coverage misses with dependency quality.
        matched_eligible_facts = [eligible[fact_id] for fact_id in sorted(matched_eligible)]
        alternatives = [f["minimal_dependency_sets"] for f in matched_eligible_facts]
        predicted = set(row["dependency_paths"])
        overlap, predicted_size, expected_size = _best_dependency(predicted, alternatives)
        dep_match += overlap; dep_pred += predicted_size; dep_gold += expected_size
        if matched_eligible_facts:
            dependency_union_total += 1
            expected_unions = {
                frozenset().union(*(frozenset(paths) for paths in combination))
                for combination in product(*alternatives)
            }
            dependency_union_exact += int(frozenset(predicted) in expected_unions)
        # Optional span annotations are mechanically judged here. Legacy
        # annotations without spans stay outside the denominator.
        for claim in claims:
            if isinstance(claim.get("span_valid"), bool):
                span_total += 1
                span_valid += int(claim["span_valid"])
            else:
                for span in claim.get("spans", []):
                    span_total += 1
                    span_valid += int(span.get("valid") is True)
    return {
        "runtime_emit_precision": _ratio(tp, tp + fp), "runtime_emit_recall": _ratio(tp, tp + fn),
        "runtime_emit_counts": {"tp": tp, "fp": fp, "fn": fn, "tn": tn, "uncertain_excluded": excluded},
        "eligible_fact_coverage": _ratio(eligible_covered, eligible_total), "eligible_fact_counts": {"covered": eligible_covered, "eligible": eligible_total},
        "emitted_claim_precision": _ratio(correct_eligible_claims, claims_total), "source_fact_coverage": _ratio(source_covered, source_total),
        "source_fact_counts": {"covered": source_covered, "source": source_total},
        "claim_counts": {"correct_eligible": correct_eligible_claims, "emitted": claims_total}, "compound_rate": _ratio(compound, claims_total),
        "canonicalization_correctness": _ratio(canonical_ok, canonical_denom),
        "dependency_precision": _ratio(dep_match, dep_pred), "dependency_recall": _ratio(dep_match, dep_gold),
        "dependency_union_exact": _ratio(dependency_union_exact, dependency_union_total),
        "span_valid_rate": _ratio(span_valid, span_total),
        "dependency_counts": {"matched": dep_match, "predicted": dep_pred, "gold": dep_gold,
                              "union_exact": dependency_union_exact, "union_total": dependency_union_total},
        "span_counts": {"valid": span_valid, "total": span_total},
        "decision_correct": decisions,
    }


def score(gold_rows: list[dict[str, Any]], annotations: list[dict[str, Any]], samples: int = 2000, seed: str = "fact-v5") -> dict[str, Any]:
    failures = validate_conditioned_records(gold_rows) + validate_output_annotations(annotations)
    gold = {row.get("case_id"): row for row in gold_rows}
    expected = {(case_id, variant) for case_id in gold for variant in VARIANTS}
    actual = {(row.get("case_id"), row.get("variant")) for row in annotations}
    for key in sorted(expected - actual): failures.append({"code": "missing_output", "record_id": key})
    for key in sorted(actual - expected): failures.append({"code": "orphan_output", "record_id": key})
    for row in annotations:
        if row.get("case_id") in gold and row.get("logical_case_id") != gold[row["case_id"]].get("logical_case_id"):
            failures.append({"code": "cluster_mismatch", "record_id": row.get("case_id")})
        known = {f["id"] for f in gold.get(row.get("case_id"), {}).get("source_candidate_facts", [])}
        for claim in row.get("claims", []):
            for fact_id in claim.get("source_fact_ids", []):
                if fact_id not in known: failures.append({"code": "orphan_fact_reference", "record_id": (row.get("case_id"), fact_id)})
    if failures: return {"valid": False, "protocol_failures": failures}
    by_variant = {v: [row for row in annotations if row["variant"] == v] for v in sorted(VARIANTS)}
    metrics = {v: _metrics(rows, gold) for v, rows in by_variant.items()}
    scalar_names = ["runtime_emit_precision", "runtime_emit_recall", "eligible_fact_coverage", "emitted_claim_precision", "source_fact_coverage", "compound_rate", "canonicalization_correctness", "dependency_precision", "dependency_recall", "dependency_union_exact", "span_valid_rate"]
    delta = {name: (metrics["v5"][name] - metrics["v4"][name] if metrics["v5"][name] is not None and metrics["v4"][name] is not None else None) for name in scalar_names}
    d4, d5 = metrics["v4"]["decision_correct"], metrics["v5"]["decision_correct"]
    common = sorted(set(d4) & set(d5))
    mcnemar = {"v4_wrong_v5_right": sum(not d4[k] and d5[k] for k in common), "v4_right_v5_wrong": sum(d4[k] and not d5[k] for k in common), "both_right": sum(d4[k] and d5[k] for k in common), "both_wrong": sum(not d4[k] and not d5[k] for k in common)}
    clusters: defaultdict[str, list[str]] = defaultdict(list)
    for row in gold_rows: clusters[row["logical_case_id"]].append(row["case_id"])
    rng = random.Random(seed); values: defaultdict[str, list[float]] = defaultdict(list); cluster_ids = sorted(clusters)
    for _ in range(samples):
        selected = [rng.choice(cluster_ids) for _ in cluster_ids]
        case_ids = [case for cluster in selected for case in clusters[cluster]]
        sampled_gold = {case: gold[case] for case in set(case_ids)}
        rows_by_variant = {
            variant: [next(row for row in by_variant[variant] if row["case_id"] == case_id) for case_id in case_ids]
            for variant in VARIANTS
        }
        for name in scalar_names:
            a = _metrics(rows_by_variant["v4"], sampled_gold)[name]
            b = _metrics(rows_by_variant["v5"], sampled_gold)[name]
            if a is not None and b is not None: values[name].append(b-a)
    intervals = {name: {"low": _percentile(v, .025), "high": _percentile(v, .975)} for name, v in values.items() if v}
    for item in metrics.values(): item.pop("decision_correct", None)
    return {"valid": True, "protocol_failures": [], "variants": metrics, "paired_delta_v5_minus_v4": delta, "mcnemar_counts": mcnemar, "bootstrap": {"method": "paired logical_case_id cluster percentile", "samples": samples, "seed": seed, "delta_intervals": intervals}}


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("gold"); parser.add_argument("annotations")
    parser.add_argument("--protocol-failures", action="append", required=True,
                        help="upstream v4/v5 protocol_failures.jsonl; repeat once per variant; every file must be empty")
    parser.add_argument("--bootstrap-samples", type=int, default=2000); parser.add_argument("--seed", default="fact-v5")
    args = parser.parse_args(argv)
    if args.bootstrap_samples <= 0: parser.error("--bootstrap-samples must be positive")
    if len(args.protocol_failures) != len(VARIANTS):
        parser.error("--protocol-failures must be repeated exactly twice (v4 and v5)")
    loaded = [read_jsonl(path) for path in (args.gold, args.annotations)]
    failures = [f for _, fs in loaded for f in fs]
    for path in args.protocol_failures:
        records, parse_failures = read_jsonl(path)
        failures.extend(parse_failures)
        failures.extend({"code": "upstream_protocol_failure", "message": "producer reported a protocol failure",
                         "source": path, "failure": record} for record in records)
    result = {"valid": False, "protocol_failures": failures} if failures else score(loaded[0][0], loaded[1][0], args.bootstrap_samples, args.seed)
    json.dump(result, sys.stdout, sort_keys=True); sys.stdout.write("\n")
    return 0 if result["valid"] else 2


if __name__ == "__main__": raise SystemExit(main())
