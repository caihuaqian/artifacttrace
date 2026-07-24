#!/usr/bin/env python3
"""Offline facet-quality case extractor.

The extractor deliberately treats trace tool results as the source snapshot.  It
never opens paths mentioned by a trace.
"""

from __future__ import annotations

import argparse
import glob
import hashlib
import json
import sqlite3
from collections import defaultdict
from pathlib import Path
from typing import Any, Iterable

DEFAULT_OBSERVATION_MIN = 80
DEFAULT_MAX_RECENT = 16


def _type(event: dict[str, Any]) -> str:
    return str(event.get("event_type") or event.get("type") or "").lower()


def _algo(event: dict[str, Any]) -> str:
    return str(
        event.get("tool_name")
        or (event.get("tail") or {}).get("algorithm", {}).get("algo_id")
        or ""
    )


def _outputs(event: dict[str, Any]) -> list[dict[str, Any]]:
    return (event.get("head") or {}).get("outputs") or []


def _tool_content(event: dict[str, Any]) -> Any:
    if "result" in event:
        return event["result"]
    values = [x.get("content") for x in _outputs(event) if x.get("data_type") == "tool_output" and x.get("content") is not None]
    if len(values) != 1:
        return None
    value = values[0]
    if isinstance(value, str):
        try:
            return json.loads(value)
        except json.JSONDecodeError:
            return value
    return value


def _assistant_text(event: dict[str, Any]) -> str | None:
    # Raw callback traces carry content at top level; persisted AT traces carry
    # final text in head.outputs.  Multiple text outputs are ambiguous.
    if isinstance(event.get("content"), str):
        return event["content"]
    texts = [x.get("content") for x in _outputs(event) if x.get("data_type") == "text" and isinstance(x.get("content"), str)]
    return texts[0] if len(texts) == 1 else None


def _started_arguments(event: dict[str, Any]) -> dict[str, Any] | None:
    args = event.get("arguments")
    if args is None:
        args = (event.get("tail") or {}).get("configuration", {}).get("arguments")
    return args if isinstance(args, dict) else None


def _file_refs(event: dict[str, Any]) -> list[str]:
    refs = []
    for item in _outputs(event):
        if item.get("data_type") == "file" and item.get("ref_type") in ("read", "write", "modify"):
            refs.append(str(item.get("data_id", "")))
    return refs


def _model_input_file_refs(event: dict[str, Any]) -> dict[str, list[str]]:
    """Map a tool output id to file refs following it in model inputs."""
    result: dict[str, list[str]] = defaultdict(list)
    active: str | None = None
    for item in (event.get("tail") or {}).get("inputs") or []:
        if item.get("data_type") == "tool_output":
            active = str(item.get("data_id") or "")
        elif active and item.get("data_type") == "file" and item.get("ref_type") == "read":
            result[active].append(str(item.get("data_id") or ""))
    return result


def _path_matches(observed: str, stored: str) -> bool:
    observed, stored = observed.rstrip("/"), stored.rstrip("/")
    return observed == stored or observed.endswith("/" + stored) or stored.endswith("/" + observed)


def _hash_relation(snapshot: str, stored_hash: str) -> str:
    if hashlib.sha256(snapshot.encode()).hexdigest() == stored_hash:
        return "exact"
    if hashlib.sha256((snapshot + "\n").encode()).hexdigest() == stored_hash:
        return "append_lf_match"
    return "unverifiable"


def read_trace(path: Path) -> tuple[list[dict[str, Any]], list[dict[str, Any]]]:
    events, failures = [], []
    with path.open(encoding="utf-8") as stream:
        for line_no, line in enumerate(stream, 1):
            if not line.strip():
                continue
            try:
                event = json.loads(line)
                if not isinstance(event, dict):
                    raise ValueError("event is not an object")
                event["_trace_path"] = str(path)
                event["_line"] = line_no
                events.append(event)
            except (json.JSONDecodeError, ValueError) as error:
                failures.append({"trace_path": str(path), "line": line_no, "code": "invalid_trace_json", "detail": str(error)})
    return events, failures


def load_memory(db: Path) -> tuple[list[dict[str, Any]], list[dict[str, Any]], dict[int, list[dict[str, Any]]], dict[int, list[dict[str, Any]]]]:
    connection = sqlite3.connect(f"file:{db}?mode=ro", uri=True)
    connection.row_factory = sqlite3.Row
    try:
        summaries = [dict(row) for row in connection.execute("SELECT * FROM file_summaries")]
        facets = [dict(row) for row in connection.execute("SELECT * FROM file_facets ORDER BY id")]
        # v3 used generator_fingerprint on facets; v4 splits the summary and
        # facet-pipeline identities. Normalize both without referring to absent columns.
        facet_columns = set(facets[0]) if facets else set()
        fingerprint_key = "summary_fingerprint" if "summary_fingerprint" in facet_columns else "generator_fingerprint"
        summary_index = {(row["repo"], row["path"], row["content_hash"], row["generator_fingerprint"]): row for row in summaries}
        for facet in facets:
            summary = summary_index[(facet["repo"], facet["path"], facet["content_hash"], facet[fingerprint_key])]
            facet["base_summary"] = summary["summary"]
            facet["summary_model"] = summary["model"]
            facet["summary_fingerprint"] = facet[fingerprint_key]
        dependencies: dict[int, list[dict[str, Any]]] = defaultdict(list)
        for row in connection.execute("SELECT * FROM facet_dependencies ORDER BY facet_id, ordinal"):
            dependencies[row["facet_id"]].append(dict(row))
        claims: dict[int, list[dict[str, Any]]] = defaultdict(list)
        tables = {row["name"] for row in connection.execute("SELECT name FROM sqlite_master WHERE type='table'")}
        if "facet_claims" in tables:
            claim_columns = {row["name"] for row in connection.execute("PRAGMA table_info(facet_claims)")}
            text_column = "claim_text" if "claim_text" in claim_columns else "text"
            spans: dict[tuple[int, int], list[dict[str, Any]]] = defaultdict(list)
            if "facet_claim_spans" in tables:
                for row in connection.execute("SELECT * FROM facet_claim_spans ORDER BY facet_id, claim_ordinal, ordinal"):
                    spans[(row["facet_id"], row["claim_ordinal"])].append(dict(row))
            for row in connection.execute(f"SELECT facet_id,ordinal,{text_column} AS claim_text FROM facet_claims ORDER BY facet_id,ordinal"):
                claims[row["facet_id"]].append({"text": row["claim_text"], "spans": spans[(row["facet_id"], row["ordinal"])]})
        return summaries, facets, dependencies, claims
    finally:
        connection.close()


def _event_record(event: dict[str, Any], args: dict[str, Any] | None = None) -> dict[str, Any]:
    return {
        "trace_path": event["_trace_path"], "line": event["_line"],
        "event_id": event.get("event_id"), "event_type": _type(event),
        "timestamp": event.get("timestamp"), "tool_call_id": event.get("tool_call_id"),
        "tool_name": _algo(event), "arguments": args,
    }


def extract(db: Path, trace_paths: Iterable[Path], observation_min: int = DEFAULT_OBSERVATION_MIN,
            max_recent: int = DEFAULT_MAX_RECENT,
            logical_case_prefix: str | None = None) -> tuple[list[dict[str, Any]], list[dict[str, Any]]]:
    summaries, facets, dependencies, claims = load_memory(db)
    by_run_agent: dict[tuple[str, str], list[dict[str, Any]]] = defaultdict(list)
    for facet in facets:
        by_run_agent[(facet["run_id"], facet["agent"])].append(facet)

    cases, failures = [], []
    used_facets: set[int] = set()
    for trace_path in trace_paths:
        events, parse_failures = read_trace(trace_path)
        failures.extend(parse_failures)
        starts: dict[str, list[dict[str, Any]]] = defaultdict(list)
        for event in events:
            if _type(event) == "tool_call_started" and event.get("tool_call_id"):
                starts[str(event["tool_call_id"])].append(event)
        recent: dict[tuple[str, str], list[dict[str, Any]]] = defaultdict(list)
        epoch: dict[tuple[str, str], int] = defaultdict(int)
        canonical_refs: dict[str, list[str]] = defaultdict(list)
        qualifying_times: dict[tuple[str, str], list[int]] = defaultdict(list)
        for event in events:
            if _type(event) == "model_call_started":
                for tool_id, refs in _model_input_file_refs(event).items():
                    canonical_refs[tool_id].extend(refs)
            if _type(event) == "model_call_completed":
                text = _assistant_text(event)
                if text is not None and len(text.strip()) >= observation_min and isinstance(event.get("timestamp"), int):
                    event_key = (str(event.get("run_id") or ""), str(event.get("agent_id") or ""))
                    qualifying_times[event_key].append(event["timestamp"])

        for index, event in enumerate(events):
            kind, tool = _type(event), _algo(event)
            key = (str(event.get("run_id") or ""), str(event.get("agent_id") or ""))
            call_id = str(event.get("tool_call_id") or "")
            if kind == "tool_call_started":
                continue
            if kind == "tool_call_completed" and tool == "read_file":
                candidates = starts.get(call_id, [])
                if len(candidates) != 1:
                    failures.append({**_event_record(event), "run_id": key[0], "agent_id": key[1], "code": "read_start_not_unique", "candidate_count": len(candidates)})
                    continue
                args = _started_arguments(candidates[0])
                result = _tool_content(event)
                if not args or not isinstance(args.get("path"), str) or not isinstance(result, dict) or not isinstance(result.get("content"), str) or not isinstance(result.get("path"), str):
                    failures.append({**_event_record(event, args), "run_id": key[0], "agent_id": key[1], "code": "invalid_read_snapshot"})
                    continue
                read = {"event": _event_record(event, args), "requested_path": args["path"], "resolved_path": result["path"],
                        "canonical_file_refs": canonical_refs.get(call_id, []), "snapshot": result["content"],
                        "snapshot_metadata": {k: v for k, v in result.items() if k != "content"}}
                # File memory de-duplicates a file by canonical identity.  Trace
                # lacks that identity, so use the resolved path and fail later
                # if SQLite cannot establish one unique row.
                recent[key] = [r for r in recent[key] if r["resolved_path"] != read["resolved_path"]]
                recent[key].append(read)
                continue
            if kind != "model_call_completed":
                continue
            observation = _assistant_text(event)
            # run_impl only records a ToolCalls observation when content=Some;
            # absent content leaves recent reads pending for the next qualifying
            # observation.
            if observation is None:
                continue
            if len(observation.strip()) < observation_min:
                continue
            reads = recent.pop(key, [])
            if not reads:
                continue
            epoch[key] += 1
            observation_time = event.get("timestamp")
            times = qualifying_times.get(key, [])
            next_time = next((value for value in times if isinstance(observation_time, int) and value > observation_time), None)
            selected = reads[-max_recent:]
            for primary in selected:
                dependencies_seen = [
                    {"path": read["resolved_path"], "content": read["snapshot"], "read_event": read["event"]}
                    for read in reads if read is not primary
                ]
                matching = []
                path_candidates = []
                for facet in by_run_agent.get(key, []):
                    if facet["id"] in used_facets:
                        continue
                    if not isinstance(observation_time, int) or facet["created_at"] < observation_time:
                        continue
                    if next_time is not None and facet["created_at"] >= next_time:
                        continue
                    deps = dependencies.get(facet["id"], [])
                    primary_paths = {facet["path"]}
                    primary_paths.update(d["workspace_relative_path"] for d in deps if d["dependency_content_hash"] == facet["content_hash"])
                    observed_paths = {primary["resolved_path"], primary["requested_path"], *primary["canonical_file_refs"]}
                    if not any(_path_matches(observed, stored) for observed in observed_paths for stored in primary_paths):
                        continue
                    path_candidates.append(facet)
                    if _hash_relation(primary["snapshot"], facet["content_hash"]) == "unverifiable":
                        continue
                    dependency_rows = dependencies.get(facet["id"], [])
                    if any(not any(_path_matches(read["resolved_path"], row["workspace_relative_path"]) and
                                       _hash_relation(read["snapshot"], row["dependency_content_hash"]) != "unverifiable"
                                       for read in reads) for row in dependency_rows):
                        continue
                    matching.append(facet)
                # A path/time candidate with unverifiable content is not a
                # valid skip: the durable row may belong here, but provenance
                # cannot prove it.
                if not matching and path_candidates:
                    failures.append({"trace_path": str(trace_path), "run_id": key[0], "agent_id": key[1],
                                     "epoch": epoch[key], "primary_file": primary["resolved_path"],
                                     "code": "facet_hash_unverifiable",
                                     "candidate_facet_ids": [f["id"] for f in path_candidates]})
                    continue
                # v5 emits one canonical epoch×primary case with an authoritative facets array.
                for matched in matching:
                    used_facets.add(matched["id"])
                later = []
                for later_event in events[index + 1:]:
                    later_tool = _algo(later_event)
                    if ((str(later_event.get("run_id") or ""), str(later_event.get("agent_id") or "")) == key
                            and _type(later_event) == "tool_call_completed"
                            and later_tool in ("read_summary", "read_file", "edit", "apply_patch", "write_file")):
                        later_id = str(later_event.get("tool_call_id") or "")
                        possible = starts.get(later_id, [])
                        later_args = _started_arguments(possible[0]) if len(possible) == 1 else None
                        later.append({**_event_record(later_event, later_args), "file_refs": _file_refs(later_event), "result": _tool_content(later_event)})
                snapshot_hash = hashlib.sha256(primary["snapshot"].encode()).hexdigest()
                summary_matches = [row for row in summaries if _hash_relation(primary["snapshot"], row["content_hash"]) != "unverifiable" and
                                   any(_path_matches(path, row["path"]) for path in
                                       {primary["resolved_path"], primary["requested_path"], *primary["canonical_file_refs"]})]
                if len(summary_matches) > 1 and not matching:
                    failures.append({"trace_path": str(trace_path), "run_id": key[0], "agent_id": key[1],
                                     "epoch": epoch[key], "primary_file": primary["resolved_path"], "code": "summary_not_unique",
                                     "candidate_fingerprints": [row["generator_fingerprint"] for row in summary_matches]})
                    continue
                summary = matching[0] if matching else (summary_matches[0] if len(summary_matches) == 1 else None)
                facet_items = []
                invalid = False
                for facet in matching:
                    dependency_rows = dependencies.get(facet["id"], [])
                    dependency_cases = []
                    for row in dependency_rows:
                        read_matches = [read for read in reads if _path_matches(read["resolved_path"], row["workspace_relative_path"])
                                        and _hash_relation(read["snapshot"], row["dependency_content_hash"]) != "unverifiable"]
                        if len(read_matches) != 1:
                            failures.append({"trace_path": str(trace_path), "run_id": key[0], "agent_id": key[1],
                                             "epoch": epoch[key], "primary_file": primary["resolved_path"],
                                             "code": "dependency_snapshot_not_unique", "dependency": row})
                            invalid = True
                            break
                        dependency_cases.append({"path": row["workspace_relative_path"], "content_hash": row["dependency_content_hash"],
                            "snapshot": read_matches[0]["snapshot"], "provenance": {"read_event": read_matches[0]["event"],
                            "snapshot_hash_relation": _hash_relation(read_matches[0]["snapshot"], row["dependency_content_hash"])}})
                    if invalid:
                        break
                    claim_items = [{"text": claim["text"], "spans": [{
                        "dependency_ordinal": span["dependency_ordinal"], "start_line": span["start_line"],
                        "end_line": span["end_line"], "quote_sha256": span["quote_sha256"]
                    } for span in claim["spans"]]} for claim in claims.get(facet["id"], [])]
                    facet_items.append({"facet": facet["facet"], "dependencies": dependency_cases, "claims": claim_items,
                        "memory_metadata": {"facet_id": facet["id"], "repo": facet["repo"], "path": facet["path"],
                        "content_hash": facet["content_hash"], "snapshot_hash_relation": _hash_relation(primary["snapshot"], facet["content_hash"]),
                        "summary_fingerprint": facet["summary_fingerprint"], "facet_pipeline_fingerprint": facet.get("facet_pipeline_fingerprint"),
                        "summary_model": facet["summary_model"], "dependency_digest": facet["dependency_digest"],
                        "created_at": facet["created_at"], "dependency_rows": dependency_rows}})
                if invalid:
                    continue
                normalized_path = primary["resolved_path"].replace("\\", "/").strip("/")
                path_token = hashlib.sha256(normalized_path.encode()).hexdigest()[:16]
                task_id = str(event.get("task_id") or "")
                logical_seed = f"{task_id}:{normalized_path}:{hashlib.sha256(observation.encode()).hexdigest()}"
                logical_id = (logical_case_prefix + ":" if logical_case_prefix else "") + hashlib.sha256(logical_seed.encode()).hexdigest()
                first = facet_items[0] if facet_items else None
                case = {"case_id": f"{key[0]}:{key[1]}:{epoch[key]}:{path_token}-{snapshot_hash}", "logical_case_id": logical_id,
                    "run_id": key[0], "primary_path": primary["resolved_path"], "primary_snapshot": {"path": primary["resolved_path"],
                    "content": primary["snapshot"], "content_hash": snapshot_hash, "read_event": primary["event"]},
                    "associated_snapshots": dependencies_seen, "observation": observation,
                    "base_summary": summary["summary" if "summary" in summary else "base_summary"] if summary else "",
                    "existing_facets": None, "existing_facets_status": "unknown", "existing_facets_unknown": True,
                    "emitted": bool(facet_items), "facets": facet_items, "facet": first["facet"] if first else None,
                    "dependencies": first["dependencies"] if first else [], "downstream_events": later,
                    "trace_path": str(trace_path), "agent_id": key[1], "reasoning_epoch": epoch[key],
                    "observation_event": _event_record(event)}
                if first:
                    case["memory_metadata"] = first["memory_metadata"]
                cases.append(case)
    return cases, failures


def _write_jsonl(path: Path, rows: Iterable[dict[str, Any]]) -> None:
    with path.open("w", encoding="utf-8") as stream:
        for row in rows:
            stream.write(json.dumps(row, ensure_ascii=False, sort_keys=True) + "\n")


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--db", required=True, type=Path, help="file-memory SQLite database (opened read-only)")
    source = parser.add_mutually_exclusive_group(required=True)
    source.add_argument("--trace-glob", help="glob matching trace.jsonl files")
    source.add_argument("--trace-root", type=Path, help="root recursively searched for trace.jsonl")
    parser.add_argument("--output", required=True, type=Path, help="existing output directory")
    parser.add_argument("--observation-min", type=int, default=DEFAULT_OBSERVATION_MIN)
    parser.add_argument("--max-recent", type=int, default=DEFAULT_MAX_RECENT)
    parser.add_argument("--logical-case-prefix", help="optional external dataset/replicate namespace")
    args = parser.parse_args(argv)
    if not args.db.is_file():
        parser.error(f"database does not exist: {args.db}")
    if not args.output.is_dir():
        parser.error(f"output directory does not exist: {args.output}")
    paths = sorted(Path(p) for p in glob.glob(args.trace_glob, recursive=True)) if args.trace_glob else sorted(args.trace_root.rglob("trace.jsonl"))
    cases, failures = extract(args.db, paths, args.observation_min, args.max_recent, args.logical_case_prefix)
    _write_jsonl(args.output / "cases.jsonl", cases)
    _write_jsonl(args.output / "protocol_failures.jsonl", failures)
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
