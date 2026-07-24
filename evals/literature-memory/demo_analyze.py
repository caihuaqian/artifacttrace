#!/usr/bin/env python3
"""Generate the minimal longitudinal-demo metrics and Markdown report."""

from __future__ import annotations

import argparse
import importlib.util
import json
from pathlib import Path
from typing import Any

ROOT = Path(__file__).resolve().parent
SPEC = importlib.util.spec_from_file_location("literature_analyze", ROOT / "analyze.py")
BASE = importlib.util.module_from_spec(SPEC)
assert SPEC.loader
SPEC.loader.exec_module(BASE)

CONDITIONS = ("off", "summary", "prism")
TASKS = tuple(f"D{i:02}" for i in range(1, 11))
OPPORTUNITIES = {
    "D01": (),
    "D02": ("P04",),
    "D03": (),
    "D04": ("P01", "P04", "P07"),
    "D05": ("P01", "P04", "P07"),
    "D06": ("P01", "P04", "P07"),
    "D07": ("P01", "P04", "P07"),
    "D08": ("P01", "P04", "P07"),
    "D09": ("P01", "P04", "P07"),
    "D10": ("P01", "P04", "P07"),
}


def cumulative(values: list[int | None]) -> list[int | None]:
    total = 0
    known = True
    result: list[int | None] = []
    for value in values:
        if value is None:
            known = False
        elif known:
            total += value
        result.append(total if known else None)
    return result


def sustained_crossing(values: list[int], baselines: list[int], factor: float = 1.0) -> int | None:
    return next(
        (
            index + 1
            for index in range(len(values))
            if all(value <= baseline * factor for value, baseline in zip(values[index:], baselines[index:]))
        ),
        None,
    )


def load_condition(path: Path, papers: dict[str, dict[str, Any]]) -> dict[str, Any]:
    manifest = json.loads((path / "manifest.json").read_text(encoding="utf-8"))
    condition = manifest["condition"]
    replicate = manifest["replicate"]
    row = BASE.analyze_condition(path, condition, replicate, papers)
    runs = BASE.read_jsonl(path / "runs.jsonl")
    memory = BASE.read_jsonl(path / "memory_calls.jsonl")
    task_index = {run["stage"]: index for index, run in enumerate(runs)}
    memory_by_task: list[int | None] = [0] * len(runs)
    for record in memory:
        task_id = record.get("task_id")
        if task_id not in task_index:
            raise BASE.ProtocolError(f"{condition}: memory call missing known task_id")
        index = task_index[task_id]
        if record.get("input_tokens") is None or record.get("output_tokens") is None:
            memory_by_task[index] = None
        elif memory_by_task[index] is not None:
            memory_by_task[index] += record["input_tokens"] + record["output_tokens"]
    agent_by_task = [r["agent_input_tokens"] + r["agent_output_tokens"] for r in runs]
    memory_export_path = path / "memory_export.json"
    memory_export = json.loads(memory_export_path.read_text()) if memory_export_path.exists() else {"enabled": False}

    full_by_task_paper: dict[tuple[str, str], int] = {}
    timelines = []
    for run in runs:
        names = []
        for step in run["tool_steps"]:
            names.append(step["tool_name"])
            if step["tool_name"] != "read_file" or not isinstance(step.get("result"), dict):
                continue
            result = step["result"]
            pid = BASE.paper_id(result.get("path", ""))
            if pid not in papers or result.get("redirected_from") == "read_file":
                continue
            if result.get("start_line") == 1 and result.get("shown_lines") == result.get("lines") and not result.get("truncated", False):
                key = (run["stage"], pid)
                full_by_task_paper[key] = full_by_task_paper.get(key, 0) + 1
        timelines.append({"task": run["stage"], "tools": names})

    tco_by_task = [None if m is None else a + m for a, m in zip(agent_by_task, memory_by_task)]
    return {
        **row,
        "agent_tokens_by_task": agent_by_task,
        "memory_tokens_by_task": memory_by_task,
        "tco_tokens_by_task": tco_by_task,
        "cumulative_agent_tokens": cumulative(agent_by_task),
        "cumulative_tco_tokens": cumulative(tco_by_task),
        "full_by_task_paper": {f"{task}/{paper}": count for (task, paper), count in full_by_task_paper.items()},
        "revisit_opportunities": sum(len(v) for v in OPPORTUNITIES.values()),
        "memory_export": memory_export,
        "timelines": timelines,
    }


def analyze(root: Path, manifest_path: Path) -> dict[str, Any]:
    papers, _ = BASE.load_manifest(manifest_path)
    selected = {key: papers[key] for key in ("P01", "P04", "P07")}
    manifests = {
        condition: json.loads((root / condition / "manifest.json").read_text(encoding="utf-8"))
        for condition in CONDITIONS
    }
    expected_ids = ["P01", "P04", "P07"]
    expected_tasks = list(TASKS)
    shared_fields = (
        "replicate", "model", "live", "git_head", "dirty_diff_sha256",
        "corpus_manifest_sha256", "stages_sha256", "system_prompt_sha256", "user_prompt_sha256",
    )
    baseline = manifests["off"]
    for condition, manifest in manifests.items():
        if manifest.get("condition") != condition or manifest.get("status") != "completed":
            raise BASE.ProtocolError(f"{condition}: run is not finalized and completed")
        if manifest.get("paper_ids") != expected_ids or manifest.get("stage_ids") != expected_tasks:
            raise BASE.ProtocolError(f"{condition}: demo scope mismatch")
        for field in shared_fields:
            if field not in manifest or field not in baseline or manifest.get(field) != baseline.get(field):
                raise BASE.ProtocolError(f"{condition}: cross-condition {field} mismatch")
    summary_fingerprint = manifests["summary"].get("summary_fingerprint")
    if not summary_fingerprint or manifests["prism"].get("summary_fingerprint") != summary_fingerprint:
        raise BASE.ProtocolError("summary/prism: cross-condition summary_fingerprint mismatch")
    rows = {condition: load_condition(root / condition, selected) for condition in CONDITIONS}
    off_reads = rows["off"]["full_by_task_paper"]
    for condition, row in rows.items():
        avoided = 0
        for task, paper_ids in OPPORTUNITIES.items():
            for paper in paper_ids:
                key = f"{task}/{paper}"
                avoided += max(0, off_reads.get(key, 0) - row["full_by_task_paper"].get(key, 0))
        row["avoided_full_reads_vs_off"] = avoided
        off_cumulative = rows["off"]["cumulative_tco_tokens"]
        known = all(value is not None for value in row["cumulative_tco_tokens"] + off_cumulative)
        row["first_break_even_task"] = sustained_crossing(row["cumulative_tco_tokens"], off_cumulative) if known else None
        row["first_near_break_even_task"] = sustained_crossing(row["cumulative_tco_tokens"], off_cumulative, 1.10) if known else None
        row["break_even_status"] = "known" if known else "unknown_missing_memory_usage"
        late = row["tco_tokens_by_task"][5:]
        row["post_d05_mean_tco_tokens"] = sum(late) / len(late) if known else None
        off_late = rows["off"]["tco_tokens_by_task"][5:]
        row["post_d05_mean_marginal_savings_vs_off"] = (
            sum(baseline - value for value, baseline in zip(late, off_late)) / len(late)
            if known
            else None
        )
    return {
        "schema": "artifacttrace.longitudinal-demo.metrics.v1",
        "scope": "single-path mechanism demo; not a statistical benchmark",
        "conditions": rows,
    }


def markdown(result: dict[str, Any]) -> str:
    rows = result["conditions"]
    lines = [
        "# Longitudinal literature-memory demo",
        "",
        "Single-path mechanism demo over P01/P04/P07 and ten independent sessions; this is not statistical evidence.",
        "",
        "## Cumulative TCO tokens",
        "",
        "| Task | OFF | SUMMARY | PRISM |",
        "|---|---:|---:|---:|",
    ]
    display = lambda value: "unknown" if value is None else str(value)
    for index in range(10):
        lines.append(f"| D{index + 1:02} | {display(rows['off']['cumulative_tco_tokens'][index])} | {display(rows['summary']['cumulative_tco_tokens'][index])} | {display(rows['prism']['cumulative_tco_tokens'][index])} |")
    lines += ["", "## Totals", "", "| Condition | Agent tokens | Memory producer tokens | TCO | D06–D10 mean marginal savings vs OFF | read_summary | Revisit opportunities | Avoided full reads vs OFF | Summary→full fallback | Sustained break-even / near |", "|---|---:|---:|---:|---:|---:|---:|---:|---:|---|"]
    for condition in CONDITIONS:
        row = rows[condition]
        fallback = "n/a" if row["summary_fallback_rate"] is None else f"{row['summary_fallback_rate']:.1%}"
        point = "unknown / unknown" if row["break_even_status"] != "known" else f"{row['first_break_even_task'] or 'not reached'} / {row['first_near_break_even_task'] or 'not reached'}"
        late_savings = "unknown" if row["post_d05_mean_marginal_savings_vs_off"] is None else f"{row['post_d05_mean_marginal_savings_vs_off']:.1f}"
        lines.append(f"| {condition.upper()} | {row['agent_tokens']} | {row['memory_tokens_observed']} | {row['tco_tokens'] if row['tco_tokens'] is not None else 'unknown'} | {late_savings} | {row['read_summary_calls']} | {row['revisit_opportunities']} | {row['avoided_full_reads_vs_off']} | {fallback} | {point} |")
    prism = rows["prism"]["memory_export"]
    lines += ["", "## PRISM final memory", "", f"- Summaries: {prism.get('summaries', 0)}", f"- Facets: {prism.get('facets', 0)}", "", "## Representative tool timelines", ""]
    for condition in CONDITIONS:
        timeline = rows[condition]["timelines"][-1]
        lines.append(f"- {condition.upper()} {timeline['task']}: " + (" → ".join(timeline["tools"]) or "no tools"))
    lines += ["", "Manual review remains required for D08/D09/D10 outputs, final PRISM facets, attribution errors, factual errors, and any quality regression.", ""]
    return "\n".join(lines)


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("runs_root")
    parser.add_argument("--manifest", required=True)
    parser.add_argument("--output-dir", required=True)
    args = parser.parse_args()
    output = Path(args.output_dir)
    if output.exists():
        parser.error(f"refusing to overwrite {output}")
    output.mkdir(parents=True)
    result = analyze(Path(args.runs_root), Path(args.manifest))
    (output / "metrics.json").write_text(json.dumps(result, indent=2, sort_keys=True) + "\n", encoding="utf-8")
    (output / "report.md").write_text(markdown(result), encoding="utf-8")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
