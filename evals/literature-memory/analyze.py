#!/usr/bin/env python3
"""Mechanically score literature-memory traces without semantic heuristics."""

from __future__ import annotations

import argparse
import json
import math
import random
import sys
from collections import defaultdict
from pathlib import Path
from typing import Any, Iterable

CONDITIONS = ("off", "summary", "prism")
RUN_SCHEMA = "artifacttrace.literature-memory.run.v1"
MEMORY_SCHEMA = "artifacttrace.literature-memory.memory-call.v1"


class ProtocolError(ValueError):
    pass


def read_jsonl(path: Path) -> list[dict[str, Any]]:
    records: list[dict[str, Any]] = []
    for number, raw in enumerate(path.read_text(encoding="utf-8").splitlines(), 1):
        if not raw.strip():
            raise ProtocolError(f"{path}:{number}: blank JSONL line")
        try:
            value = json.loads(raw)
        except json.JSONDecodeError as error:
            raise ProtocolError(f"{path}:{number}: {error}") from error
        if not isinstance(value, dict):
            raise ProtocolError(f"{path}:{number}: record must be an object")
        records.append(value)
    return records


def load_manifest(path: Path) -> tuple[dict[str, dict[str, Any]], Path]:
    value = json.loads(path.read_text(encoding="utf-8"))
    if value.get("schema_version") != 1 or value.get("corpus_id") != "literature-memory-v1":
        raise ProtocolError("unsupported corpus manifest")
    papers = value.get("papers")
    if not isinstance(papers, list) or not papers:
        raise ProtocolError("corpus papers must be non-empty")
    result: dict[str, dict[str, Any]] = {}
    for paper in papers:
        if not isinstance(paper, dict) or paper.get("id") in result:
            raise ProtocolError("paper records must be unique objects")
        required = {"id", "text_path", "text_sha256", "text_bytes", "text_lines"}
        if not required <= set(paper):
            raise ProtocolError(f"paper missing required fields: {paper}")
        result[paper["id"]] = paper
    return result, path.parent


def paper_id(path: str) -> str | None:
    candidate = Path(path).name
    stem = Path(candidate).stem
    return stem if stem.startswith("P") and len(stem) == 3 and stem[1:].isdigit() else None


def intervals_size(intervals: list[tuple[int, int]]) -> int:
    if not intervals:
        return 0
    merged: list[list[int]] = []
    for start, end in sorted(intervals):
        if not merged or start > merged[-1][1] + 1:
            merged.append([start, end])
        else:
            merged[-1][1] = max(merged[-1][1], end)
    return sum(end - start + 1 for start, end in merged)


def overlap_size(previous: list[tuple[int, int]], current: tuple[int, int]) -> int:
    start, end = current
    return sum(max(0, min(end, old_end) - max(start, old_start) + 1) for old_start, old_end in merge(previous))


def merge(intervals: list[tuple[int, int]]) -> list[tuple[int, int]]:
    merged: list[list[int]] = []
    for start, end in sorted(intervals):
        if not merged or start > merged[-1][1] + 1:
            merged.append([start, end])
        else:
            merged[-1][1] = max(merged[-1][1], end)
    return [(start, end) for start, end in merged]


def validate_run(record: dict[str, Any], condition: str, replicate: int) -> None:
    required = {
        "schema", "condition", "replicate", "stage", "stage_ordinal", "run_id",
        "status", "output_path", "agent_input_tokens", "agent_output_tokens", "wall_ms", "tool_steps",
    }
    if record.get("schema") != RUN_SCHEMA or not required <= set(record):
        raise ProtocolError("run record violates schema")
    if record["condition"] != condition or record["replicate"] != replicate:
        raise ProtocolError("run condition/replicate does not match directory")
    for name in ("agent_input_tokens", "agent_output_tokens", "wall_ms"):
        if not isinstance(record[name], int) or isinstance(record[name], bool) or record[name] < 0:
            raise ProtocolError(f"{name} must be a non-negative integer")
    if not isinstance(record["tool_steps"], list):
        raise ProtocolError("tool_steps must be an array")


def validate_memory(record: dict[str, Any], condition: str, replicate: int) -> None:
    required = {
        "schema", "condition", "replicate", "ordinal", "phase",
        "prompt_sha256", "response_sha256", "error", "input_tokens", "output_tokens", "duration_ms",
    }
    # max_tokens is optional for compatibility: old records carry a budget,
    # while budget-free production memory calls record null or omit it.
    allowed = required | {
        "max_tokens", "reasoning_tokens", "task_id",
        "response", "model", "prompt_chars", "response_chars", "finish_reason", "outcome",
        "facet_count", "dependency_count",
    }
    if record.get("schema") != MEMORY_SCHEMA or not required <= set(record) or set(record) - allowed:
        raise ProtocolError("memory call record violates schema")
    if record["condition"] != condition or record["replicate"] != replicate:
        raise ProtocolError("memory condition/replicate does not match directory")
    for name in ("input_tokens", "output_tokens", "reasoning_tokens"):
        value = record.get(name)
        if value is not None and (not isinstance(value, int) or isinstance(value, bool) or value < 0):
            raise ProtocolError(f"memory {name} must be non-negative or null")


def analyze_condition(
    root: Path,
    condition: str,
    replicate: int,
    papers: dict[str, dict[str, Any]],
) -> dict[str, Any]:
    run_manifest = json.loads((root / "manifest.json").read_text(encoding="utf-8"))
    if run_manifest.get("condition") != condition or run_manifest.get("replicate") != replicate:
        raise ProtocolError("run manifest condition/replicate mismatch")
    runs = read_jsonl(root / "runs.jsonl")
    memory = read_jsonl(root / "memory_calls.jsonl")
    if not runs:
        raise ProtocolError(f"{condition}: no runs")
    for record in runs:
        validate_run(record, condition, replicate)
    for record in memory:
        validate_memory(record, condition, replicate)
    ordinals = [record["stage_ordinal"] for record in runs]
    if ordinals != list(range(1, len(runs) + 1)):
        raise ProtocolError(f"{condition}: stages are not contiguous and ordered")

    first_encounter: set[str] = set()
    seen_intervals: defaultdict[str, list[tuple[int, int]]] = defaultdict(list)
    summary_before_read: defaultdict[tuple[str, str], bool] = defaultdict(bool)
    summary_docs: set[tuple[str, str]] = set()
    fallback_docs: set[tuple[str, str]] = set()
    read_bytes = repeat_bytes = overlap_bytes = 0
    full_calls = repeat_full_calls = 0
    read_calls = summary_calls = 0
    stage_metrics: list[dict[str, Any]] = []

    for run in runs:
        stage = run["stage"]
        stage_read = stage_repeat = stage_overlap = stage_full = 0
        for step in run["tool_steps"]:
            if not isinstance(step, dict) or set(step) != {"tool_name", "arguments", "result"}:
                raise ProtocolError(f"{condition}/{stage}: invalid tool step")
            result = step["result"]
            if step["tool_name"] == "read_summary":
                if not isinstance(result, dict) or not isinstance(result.get("path"), str):
                    if isinstance(result, str) and result.startswith("Error:"):
                        continue
                    raise ProtocolError(f"{condition}/{stage}: malformed read_summary result")
                pid = paper_id(result["path"])
                if pid in papers:
                    summary_calls += 1
                    summary_docs.add((stage, pid))
                    summary_before_read[(stage, pid)] = True
                continue
            if step["tool_name"] != "read_file":
                continue
            if not isinstance(result, dict):
                if isinstance(result, str) and result.startswith("Error:"):
                    continue
                raise ProtocolError(f"{condition}/{stage}: malformed read_file result")
            path = result.get("path")
            pid = paper_id(path) if isinstance(path, str) else None
            if pid not in papers:
                continue
            if result.get("redirected_from") == "read_file":
                if result.get("full_content_returned") is not False or not isinstance(result.get("summary"), str):
                    raise ProtocolError(f"{condition}/{stage}: malformed redirected literature read")
                summary_calls += 1
                summary_docs.add((stage, pid))
                summary_before_read[(stage, pid)] = True
                continue
            content = result.get("content")
            start = result.get("start_line")
            shown = result.get("shown_lines")
            total = result.get("lines")
            if (
                not isinstance(content, str)
                or not isinstance(start, int) or isinstance(start, bool) or start < 1
                or not isinstance(shown, int) or isinstance(shown, bool) or shown < 0
                or not isinstance(total, int) or isinstance(total, bool) or total < 0
            ):
                raise ProtocolError(f"{condition}/{stage}: malformed read_file range for {pid}")
            # The run carries its own frozen workspace snapshot. Manifest line
            # counts may differ only when analyzing an explicitly older corpus
            # checkpoint; never use the current workspace to rewrite run ranges.
            if shown == 0:
                continue
            end = start + shown - 1
            if end > total:
                raise ProtocolError(f"{condition}/{stage}: read range exceeds {pid}")
            returned = len(content.encode("utf-8"))
            is_full = start == 1 and shown == total and not result.get("truncated", False)
            repeated = pid in first_encounter
            overlap = overlap_size(seen_intervals[pid], (start, end))
            read_calls += 1
            read_bytes += returned
            stage_read += returned
            overlap_bytes += overlap
            stage_overlap += overlap
            if repeated:
                repeat_bytes += returned
                stage_repeat += returned
            if is_full:
                full_calls += 1
                stage_full += 1
                if repeated:
                    repeat_full_calls += 1
            if summary_before_read[(stage, pid)]:
                fallback_docs.add((stage, pid))
            first_encounter.add(pid)
            seen_intervals[pid].append((start, end))
        stage_metrics.append({
            "stage": stage,
            "read_bytes": stage_read,
            "repeat_read_bytes": stage_repeat,
            "interval_overlap_lines": stage_overlap,
            "full_read_calls": stage_full,
            "agent_tokens": run["agent_input_tokens"] + run["agent_output_tokens"],
            "wall_ms": run["wall_ms"],
        })

    memory_known = [record for record in memory if record["input_tokens"] is not None and record["output_tokens"] is not None]
    memory_missing = len(memory) - len(memory_known)
    agent_tokens = sum(record["agent_input_tokens"] + record["agent_output_tokens"] for record in runs)
    memory_tokens = sum(record["input_tokens"] + record["output_tokens"] for record in memory_known)
    tco_tokens = agent_tokens + memory_tokens if memory_missing == 0 else None
    fallback_rate = len(fallback_docs) / len(summary_docs) if summary_docs else None
    return {
        "condition": condition,
        "replicate": replicate,
        "stages": len(runs),
        "read_file_calls": read_calls,
        "read_summary_calls": summary_calls,
        "read_bytes": read_bytes,
        "repeat_read_bytes": repeat_bytes,
        "interval_overlap_lines": overlap_bytes,
        "full_read_calls": full_calls,
        "repeat_full_read_calls": repeat_full_calls,
        "summary_document_encounters": len(summary_docs),
        "summary_fallback_encounters": len(fallback_docs),
        "summary_fallback_rate": fallback_rate,
        "agent_tokens": agent_tokens,
        "memory_tokens_observed": memory_tokens,
        "memory_calls": len(memory),
        "memory_usage_missing_calls": memory_missing,
        "tco_tokens": tco_tokens,
        "wall_ms": sum(record["wall_ms"] for record in runs) + sum(record["duration_ms"] for record in memory),
        "stage_metrics": stage_metrics,
    }


def reduction(baseline: float, value: float) -> float | None:
    return None if baseline == 0 else (baseline - value) / baseline


def percentile(values: list[float], p: float) -> float | None:
    if not values:
        return None
    values = sorted(values)
    position = (len(values) - 1) * p
    lower, upper = math.floor(position), math.ceil(position)
    if lower == upper:
        return values[lower]
    return values[lower] * (upper - position) + values[upper] * (position - lower)


def bootstrap_delta(
    rows: list[dict[str, Any]], baseline: str, variant: str, metric: str, samples: int, seed: str
) -> dict[str, Any]:
    paired: defaultdict[tuple[int, str], dict[str, float]] = defaultdict(dict)
    for row in rows:
        for stage in row["stage_metrics"]:
            paired[(row["replicate"], stage["stage"])][row["condition"]] = stage[metric]
    clusters = [key for key, values in sorted(paired.items()) if baseline in values and variant in values]
    if not clusters:
        return {"low": None, "high": None, "pairs": 0}
    rng = random.Random(seed + metric + baseline + variant)
    values: list[float] = []
    for _ in range(samples):
        selected = [rng.choice(clusters) for _ in clusters]
        values.append(sum(paired[key][variant] - paired[key][baseline] for key in selected) / len(selected))
    return {"low": percentile(values, 0.025), "high": percentile(values, 0.975), "pairs": len(clusters)}


def discover(root: Path) -> list[tuple[int, str, Path]]:
    found: list[tuple[int, str, Path]] = []
    direct = all((root / condition / "runs.jsonl").is_file() for condition in CONDITIONS)
    if direct:
        result = []
        for condition in CONDITIONS:
            path = root / condition
            manifest = json.loads((path / "manifest.json").read_text(encoding="utf-8"))
            replicate = manifest.get("replicate")
            if not isinstance(replicate, int) or isinstance(replicate, bool) or replicate < 1:
                raise ProtocolError(f"{condition}: invalid replicate in run manifest")
            result.append((replicate, condition, path))
        return result
    for replica in sorted(root.glob("replicate-*")):
        try:
            number = int(replica.name.split("-", 1)[1])
        except (IndexError, ValueError):
            continue
        for condition in CONDITIONS:
            if (replica / condition / "runs.jsonl").is_file():
                found.append((number, condition, replica / condition))
    return found


def analyze(root: Path, manifest: Path, samples: int = 2000, seed: str = "literature-memory-v1") -> dict[str, Any]:
    failures: list[dict[str, Any]] = []
    try:
        papers, _ = load_manifest(manifest)
    except (OSError, ValueError, json.JSONDecodeError) as error:
        return {"valid": False, "protocol_failures": [{"scope": "manifest", "error": str(error)}]}
    rows: list[dict[str, Any]] = []
    found = discover(root)
    for replicate, condition, path in found:
        try:
            rows.append(analyze_condition(path, condition, replicate, papers))
        except (OSError, ValueError, json.JSONDecodeError) as error:
            failures.append({"scope": f"replicate-{replicate}/{condition}", "error": str(error)})
    by_replica: defaultdict[int, set[str]] = defaultdict(set)
    for row in rows:
        by_replica[row["replicate"]].add(row["condition"])
    for replicate, present in sorted(by_replica.items()):
        missing = set(CONDITIONS) - present
        if missing:
            failures.append({"scope": f"replicate-{replicate}", "error": f"missing conditions: {sorted(missing)}"})
    if not rows:
        failures.append({"scope": "runs", "error": "no runs discovered"})
    if failures:
        return {"valid": False, "protocol_failures": failures, "conditions": rows}

    aggregates: dict[str, dict[str, Any]] = {}
    for condition in CONDITIONS:
        subset = [row for row in rows if row["condition"] == condition]
        aggregates[condition] = {
            key: sum(row[key] for row in subset)
            for key in (
                "read_file_calls", "read_summary_calls", "read_bytes", "repeat_read_bytes",
                "interval_overlap_lines", "full_read_calls", "repeat_full_read_calls",
                "agent_tokens", "memory_tokens_observed", "memory_calls", "memory_usage_missing_calls", "wall_ms",
            )
        }
        aggregates[condition]["tco_tokens"] = (
            sum(row["tco_tokens"] for row in subset) if all(row["tco_tokens"] is not None for row in subset) else None
        )
        encounters = sum(row["summary_document_encounters"] for row in subset)
        fallbacks = sum(row["summary_fallback_encounters"] for row in subset)
        aggregates[condition]["summary_fallback_rate"] = fallbacks / encounters if encounters else None
    off, summary, prism = aggregates["off"], aggregates["summary"], aggregates["prism"]
    effects = {
        "prism_vs_off_repeat_read_reduction": reduction(off["repeat_read_bytes"], prism["repeat_read_bytes"]),
        "prism_vs_summary_repeat_read_reduction": reduction(summary["repeat_read_bytes"], prism["repeat_read_bytes"]),
        "prism_minus_summary_fallback_rate": (
            None if prism["summary_fallback_rate"] is None or summary["summary_fallback_rate"] is None
            else prism["summary_fallback_rate"] - summary["summary_fallback_rate"]
        ),
        "prism_minus_off_tco_tokens": (
            None if prism["tco_tokens"] is None or off["tco_tokens"] is None else prism["tco_tokens"] - off["tco_tokens"]
        ),
    }
    intervals = {
        "prism_minus_off.repeat_read_bytes": bootstrap_delta(rows, "off", "prism", "repeat_read_bytes", samples, seed),
        "prism_minus_summary.repeat_read_bytes": bootstrap_delta(rows, "summary", "prism", "repeat_read_bytes", samples, seed),
        "prism_minus_off.agent_tokens": bootstrap_delta(rows, "off", "prism", "agent_tokens", samples, seed),
    }
    return {
        "valid": True,
        "protocol_failures": [],
        "conditions": aggregates,
        "replicate_conditions": rows,
        "effects": effects,
        "bootstrap": {
            "method": "paired replicate-stage cluster percentile",
            "samples": samples,
            "seed": seed,
            "confidence": 0.95,
            "intervals": intervals,
        },
        "quality_status": "not_scored" ,
        "conclusion_ready": False,
    }


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("runs_root")
    parser.add_argument("--manifest", required=True)
    parser.add_argument("--output")
    parser.add_argument("--protocol-failures")
    parser.add_argument("--bootstrap-samples", type=int, default=2000)
    parser.add_argument("--seed", default="literature-memory-v1")
    args = parser.parse_args(argv)
    if args.bootstrap_samples <= 0:
        parser.error("--bootstrap-samples must be positive")
    result = analyze(Path(args.runs_root), Path(args.manifest), args.bootstrap_samples, args.seed)
    text = json.dumps(result, indent=2, sort_keys=True) + "\n"
    if args.output:
        output = Path(args.output)
        if output.exists():
            parser.error(f"refusing to overwrite {output}")
        output.write_text(text, encoding="utf-8")
    else:
        sys.stdout.write(text)
    if args.protocol_failures:
        path = Path(args.protocol_failures)
        if path.exists():
            parser.error(f"refusing to overwrite {path}")
        with path.open("w", encoding="utf-8") as handle:
            for failure in result["protocol_failures"]:
                handle.write(json.dumps(failure, sort_keys=True) + "\n")
    return 0 if result["valid"] else 1


if __name__ == "__main__":
    raise SystemExit(main())
