import hashlib
import importlib.util
import json
import sqlite3
import tempfile
import unittest
from pathlib import Path

MODULE_PATH = Path(__file__).parents[1] / "extract.py"
SPEC = importlib.util.spec_from_file_location("facet_extract", MODULE_PATH)
extractor = importlib.util.module_from_spec(SPEC)
assert SPEC.loader
SPEC.loader.exec_module(extractor)


def event(event_type, line_id, *, run="run-1", agent="agent-1", tool=None, call=None,
          args=None, result=None, content=None, timestamp=None):
    value = {"event_id": line_id, "event_type": event_type, "run_id": run,
             "agent_id": agent, "timestamp": timestamp or 1000}
    if call:
        value["tool_call_id"] = call
    if tool:
        value["tail"] = {"algorithm": {"algo_type": "tool_call", "algo_id": tool},
                         "configuration": ({"arguments": args} if args is not None else {})}
    if result is not None:
        value["head"] = {"status": "success", "outputs": [
            {"data_type": "tool_output", "data_id": call, "ref_type": "prompt_injection",
             "content": json.dumps(result)}]}
    if content is not None:
        value["head"] = {"status": "success", "outputs": [
            {"data_type": "text", "data_id": line_id, "ref_type": "context_pass", "content": content}]}
    return value


class ExtractTests(unittest.TestCase):
    def setUp(self):
        self.temp = tempfile.TemporaryDirectory()
        self.root = Path(self.temp.name)
        self.db = self.root / "memory.db"
        connection = sqlite3.connect(self.db)
        connection.executescript("""
          CREATE TABLE file_summaries(repo TEXT,path TEXT,content_hash TEXT,generator_fingerprint TEXT,
            summary TEXT,model TEXT,created_at INTEGER,
            PRIMARY KEY(repo,path,content_hash,generator_fingerprint));
          CREATE TABLE file_facets(id INTEGER PRIMARY KEY,repo TEXT,path TEXT,content_hash TEXT,
            generator_fingerprint TEXT,facet TEXT,dependency_digest TEXT,run_id TEXT,agent TEXT,created_at INTEGER);
          CREATE TABLE facet_dependencies(facet_id INTEGER,ordinal INTEGER,dependency_repo TEXT,
            dependency_path TEXT,dependency_content_hash TEXT,workspace_relative_path TEXT);
        """)
        self.snapshot = "snapshot, not disk"
        self.snapshot_hash = hashlib.sha256(self.snapshot.encode()).hexdigest()
        self.helper_snapshot = "helper snapshot"
        self.helper_hash = hashlib.sha256(self.helper_snapshot.encode()).hexdigest()
        connection.execute("INSERT INTO file_summaries VALUES(?,?,?,?,?,?,?)",
                           ("repo", "src/main.rs", self.snapshot_hash, "fp", "base summary", "model", 1))
        connection.execute("INSERT INTO file_facets VALUES(?,?,?,?,?,?,?,?,?,?)",
                           (7, "repo", "src/main.rs", self.snapshot_hash, "fp", "use helper invariant",
                            "digest", "run-1", "agent-1", 1100))
        connection.execute("INSERT INTO facet_dependencies VALUES(?,?,?,?,?,?)",
                           (7, 0, "repo", "src/main.rs", self.snapshot_hash, "src/main.rs"))
        connection.execute("INSERT INTO facet_dependencies VALUES(?,?,?,?,?,?)",
                           (7, 1, "repo", "src/helper.rs", self.helper_hash, "src/helper.rs"))
        connection.commit()
        connection.close()

    def tearDown(self):
        self.temp.cleanup()

    def write_trace(self, rows):
        path = self.root / "trace.jsonl"
        path.write_text("".join(json.dumps(row) + "\n" for row in rows), encoding="utf-8")
        return path

    def test_extracts_real_persisted_shape_and_subsequent_events(self):
        observation = "The main module relies on the helper invariant and this observation is deliberately long enough."
        model_started = event("model_call_started", "ms1")
        model_started["tail"] = {"algorithm": {"algo_type": "model_call", "algo_id": "test"}, "inputs": [
            {"data_type": "tool_output", "data_id": "r1", "ref_type": "prompt_injection"},
            {"data_type": "file", "data_id": "/workspace/nested/src/main.rs", "ref_type": "read"},
        ]}
        rows = [
            event("tool_call_started", "sh", tool="read_file", call="rh", args={"path": "src/helper.rs"}),
            event("tool_call_completed", "ch", tool="read_file", call="rh",
                  result={"path": "src/helper.rs", "content": self.helper_snapshot}),
            event("tool_call_started", "s1", tool="read_file", call="r1", args={"path": "main.rs"}),
            event("tool_call_completed", "c1", tool="read_file", call="r1",
                  result={"path": "main.rs", "content": "snapshot, not disk", "lines": 1}),
            model_started,
            event("model_call_completed", "m1", content=observation),
            event("tool_call_started", "s2", tool="read_summary", call="q1", args={"path": "src/main.rs"}),
            event("tool_call_completed", "c2", tool="read_summary", call="q1", result={"summary": "later"}),
            event("tool_call_started", "s3", tool="apply_patch", call="e1", args={"path": "src/main.rs", "patch": "x"}),
            event("tool_call_completed", "c3", tool="apply_patch", call="e1", result={"ok": True}),
        ]
        trace = self.write_trace(rows)
        # If the extractor incorrectly re-reads the current filesystem, this
        # conflicting file would leak into the case.
        (self.root / "src").mkdir()
        (self.root / "src/main.rs").write_text("CURRENT FILESYSTEM MUST NOT BE USED", encoding="utf-8")

        cases, failures = extractor.extract(self.db, [trace])

        self.assertEqual([], failures)
        self.assertEqual(2, len(cases))
        case = next(case for case in cases if case["emitted"])
        self.assertEqual(1, case["reasoning_epoch"])
        self.assertEqual("snapshot, not disk", case["primary_snapshot"]["content"])
        self.assertEqual("base summary", case["base_summary"])
        self.assertEqual("use helper invariant", case["facet"])
        self.assertIsNone(case["existing_facets"])
        self.assertEqual("unknown", case["existing_facets_status"])
        self.assertEqual(["src/main.rs", "src/helper.rs"], [row["path"] for row in case["dependencies"]])
        self.assertEqual(["src/helper.rs"], [row["path"] for row in case["associated_snapshots"]])
        self.assertEqual(["read_summary", "apply_patch"],
                         [x["tool_name"] for x in case["downstream_events"]])
        self.assertEqual({"path": "src/main.rs"}, case["downstream_events"][0]["arguments"])
        self.assertNotIn("CURRENT FILESYSTEM", json.dumps(case))

    def test_missing_unique_started_event_fails_closed(self):
        trace = self.write_trace([
            event("tool_call_completed", "c1", tool="read_file", call="r1",
                  result={"path": "src/main.rs", "content": self.snapshot}),
            event("model_call_completed", "m1", content="x" * 100),
        ])
        cases, failures = extractor.extract(self.db, [trace])
        self.assertEqual([], cases)
        self.assertEqual("read_start_not_unique", failures[0]["code"])

    def test_v5_multiple_sqlite_facets_emit_one_case_with_facets(self):
        connection = sqlite3.connect(self.db)
        connection.execute("INSERT INTO file_facets VALUES(?,?,?,?,?,?,?,?,?,?)",
                           (8, "repo", "src/main.rs", self.snapshot_hash, "fp", "second facet",
                            "digest2", "run-1", "agent-1", 1200))
        connection.execute("INSERT INTO facet_dependencies VALUES(?,?,?,?,?,?)",
                           (8, 0, "repo", "src/main.rs", self.snapshot_hash, "src/main.rs"))
        connection.execute("INSERT INTO facet_dependencies VALUES(?,?,?,?,?,?)",
                           (8, 1, "repo", "src/helper.rs", self.helper_hash, "src/helper.rs"))
        connection.commit()
        connection.close()
        trace = self.write_trace([
            event("tool_call_started", "sh", tool="read_file", call="rh", args={"path": "src/helper.rs"}, timestamp=900),
            event("tool_call_completed", "ch", tool="read_file", call="rh",
                  result={"path": "src/helper.rs", "content": self.helper_snapshot}, timestamp=950),
            event("tool_call_started", "s1", tool="read_file", call="r1", args={"path": "src/main.rs"}, timestamp=960),
            event("tool_call_completed", "c1", tool="read_file", call="r1",
                  result={"path": "src/main.rs", "content": self.snapshot}, timestamp=970),
            event("model_call_completed", "m1", content="x" * 100, timestamp=1000),
        ])
        cases, failures = extractor.extract(self.db, [trace])
        emitted = [case for case in cases if case["primary_path"] == "src/main.rs"]
        self.assertEqual(1, len(emitted))
        self.assertEqual({7, 8}, {item["memory_metadata"]["facet_id"] for item in emitted[0]["facets"]})
        self.assertTrue(emitted[0]["emitted"])
        self.assertEqual(emitted[0]["facet"], emitted[0]["facets"][0]["facet"])
        self.assertEqual([], failures)

    def test_missing_tool_call_observation_preserves_reads(self):
        trace = self.write_trace([
            event("tool_call_started", "sh", tool="read_file", call="rh", args={"path": "src/helper.rs"}),
            event("tool_call_completed", "ch", tool="read_file", call="rh",
                  result={"path": "src/helper.rs", "content": self.helper_snapshot}),
            event("tool_call_started", "s1", tool="read_file", call="r1", args={"path": "src/main.rs"}),
            event("tool_call_completed", "c1", tool="read_file", call="r1",
                  result={"path": "src/main.rs", "content": self.snapshot}),
            # run_impl does not consume recent reads for content=None.
            event("model_call_completed", "m-hidden"),
            event("model_call_completed", "m-later", content="x" * 100),
        ])
        cases, failures = extractor.extract(self.db, [trace])
        self.assertEqual([], failures)
        self.assertEqual(2, len(cases))
        self.assertEqual(1, sum(case["emitted"] for case in cases))

    def test_zero_matching_facet_emits_negative_case_with_unknown_summary(self):
        unknown = "not present in sqlite"
        trace = self.write_trace([
            event("tool_call_started", "s1", tool="read_file", call="r1", args={"path": "other.rs"}),
            event("tool_call_completed", "c1", tool="read_file", call="r1",
                  result={"path": "other.rs", "content": unknown}),
            event("model_call_completed", "m1", content="x" * 100),
        ])
        cases, failures = extractor.extract(self.db, [trace])
        self.assertEqual([], failures)
        self.assertEqual(1, len(cases))
        case = cases[0]
        self.assertFalse(case["emitted"])
        self.assertIsNone(case["facet"])
        self.assertEqual("", case["base_summary"])
        self.assertTrue(case["existing_facets_unknown"])
        self.assertIsNone(case["existing_facets"])

    def test_zero_facet_uses_unique_summary_by_hash_and_reverse_suffix(self):
        connection = sqlite3.connect(self.db)
        content = "summary-only snapshot"
        digest = hashlib.sha256(content.encode()).hexdigest()
        connection.execute("INSERT INTO file_summaries VALUES(?,?,?,?,?,?,?)",
                           ("repo", "nested/src/only.rs", digest, "fp", "summary only", "model", 1))
        connection.commit()
        connection.close()
        trace = self.write_trace([
            event("tool_call_started", "s1", tool="read_file", call="r1", args={"path": "only.rs"}),
            event("tool_call_completed", "c1", tool="read_file", call="r1",
                  result={"path": "only.rs", "content": content}),
            event("model_call_completed", "m1", content="x" * 100),
        ])
        cases, failures = extractor.extract(self.db, [trace])
        self.assertEqual([], failures)
        self.assertEqual("summary only", cases[0]["base_summary"])
        self.assertIsNone(cases[0]["existing_facets"])
        self.assertTrue(cases[0]["existing_facets_unknown"])

    def test_append_lf_hash_matches_emitted_facet_and_records_relation(self):
        connection = sqlite3.connect(self.db)
        trace_content = "line without retained newline"
        db_hash = hashlib.sha256((trace_content + "\n").encode()).hexdigest()
        connection.execute("INSERT INTO file_summaries VALUES(?,?,?,?,?,?,?)",
                           ("repo", "cross.rs", db_hash, "fp", "newline summary", "model", 1))
        connection.execute("INSERT INTO file_facets VALUES(?,?,?,?,?,?,?,?,?,?)",
                           (9, "repo", "cross.rs", db_hash, "fp", "newline facet", "digest9", "run-1", "agent-1", 1100))
        connection.execute("INSERT INTO facet_dependencies VALUES(?,?,?,?,?,?)",
                           (9, 0, "repo", "cross.rs", db_hash, "cross.rs"))
        connection.commit()
        connection.close()
        trace = self.write_trace([
            event("tool_call_started", "s1", tool="read_file", call="r1", args={"path": "cross.rs"}),
            event("tool_call_completed", "c1", tool="read_file", call="r1",
                  result={"path": "cross.rs", "content": trace_content}),
            event("model_call_completed", "m1", content="x" * 100),
        ])
        cases, failures = extractor.extract(self.db, [trace])
        self.assertEqual([], failures)
        self.assertEqual(1, len(cases))
        case = cases[0]
        self.assertTrue(case["emitted"])
        self.assertEqual(hashlib.sha256(trace_content.encode()).hexdigest(), case["primary_snapshot"]["content_hash"])
        self.assertEqual(db_hash, case["memory_metadata"]["content_hash"])
        self.assertEqual("append_lf_match", case["memory_metadata"]["snapshot_hash_relation"])

    def test_path_unique_facet_rejects_unverifiable_hash_relation(self):
        trace_content = "different trace snapshot"
        trace = self.write_trace([
            event("tool_call_started", "sh", tool="read_file", call="rh", args={"path": "src/helper.rs"}),
            event("tool_call_completed", "ch", tool="read_file", call="rh",
                  result={"path": "src/helper.rs", "content": self.helper_snapshot}),
            event("tool_call_started", "s1", tool="read_file", call="r1", args={"path": "src/main.rs"}),
            event("tool_call_completed", "c1", tool="read_file", call="r1",
                  result={"path": "src/main.rs", "content": trace_content}),
            event("model_call_completed", "m1", content="x" * 100),
        ])
        cases, failures = extractor.extract(self.db, [trace])
        self.assertEqual(1, len(cases))  # helper remains a valid skipped case
        self.assertFalse(cases[0]["emitted"])
        self.assertEqual("facet_hash_unverifiable", failures[0]["code"])

    def test_multiple_summary_fingerprints_fail_closed(self):
        connection = sqlite3.connect(self.db)
        content = "summary-only snapshot"
        digest = hashlib.sha256(content.encode()).hexdigest()
        connection.execute("INSERT INTO file_summaries VALUES(?,?,?,?,?,?,?)",
                           ("repo", "only.rs", digest, "fp-a", "a", "model", 1))
        connection.execute("INSERT INTO file_summaries VALUES(?,?,?,?,?,?,?)",
                           ("repo", "only.rs", digest, "fp-b", "b", "model", 1))
        connection.commit()
        connection.close()
        trace = self.write_trace([
            event("tool_call_started", "s1", tool="read_file", call="r1", args={"path": "only.rs"}),
            event("tool_call_completed", "c1", tool="read_file", call="r1",
                  result={"path": "only.rs", "content": content}),
            event("model_call_completed", "m1", content="x" * 100),
        ])
        cases, failures = extractor.extract(self.db, [trace])
        self.assertEqual([], cases)
        self.assertEqual("summary_not_unique", failures[0]["code"])

    def test_same_path_multiple_epochs_use_created_at_window(self):
        connection = sqlite3.connect(self.db)
        second = "second snapshot"
        second_hash = hashlib.sha256(second.encode()).hexdigest()
        connection.execute("INSERT INTO file_summaries VALUES(?,?,?,?,?,?,?)",
                           ("repo", "src/main.rs", second_hash, "fp", "second summary", "model", 1))
        connection.execute("INSERT INTO file_facets VALUES(?,?,?,?,?,?,?,?,?,?)",
                           (10, "repo", "src/main.rs", second_hash, "fp", "second epoch facet", "d10", "run-1", "agent-1", 2100))
        connection.execute("INSERT INTO facet_dependencies VALUES(?,?,?,?,?,?)",
                           (10, 0, "repo", "src/main.rs", second_hash, "src/main.rs"))
        connection.commit()
        connection.close()
        trace = self.write_trace([
            event("tool_call_started", "sh", tool="read_file", call="rh", args={"path": "src/helper.rs"}, timestamp=800),
            event("tool_call_completed", "ch", tool="read_file", call="rh", result={"path": "src/helper.rs", "content": self.helper_snapshot}, timestamp=850),
            event("tool_call_started", "s1", tool="read_file", call="r1", args={"path": "src/main.rs"}, timestamp=900),
            event("tool_call_completed", "c1", tool="read_file", call="r1", result={"path": "src/main.rs", "content": self.snapshot}, timestamp=950),
            event("model_call_completed", "m1", content="a" * 100, timestamp=1000),
            event("tool_call_started", "s2", tool="read_file", call="r2", args={"path": "src/main.rs"}, timestamp=1900),
            event("tool_call_completed", "c2", tool="read_file", call="r2", result={"path": "src/main.rs", "content": second}, timestamp=1950),
            event("model_call_completed", "m2", content="b" * 100, timestamp=2000),
        ])
        cases, failures = extractor.extract(self.db, [trace])
        self.assertEqual([], failures)
        emitted = [case for case in cases if case["emitted"]]
        self.assertEqual([7, 10], [case["memory_metadata"]["facet_id"] for case in emitted])

    def test_downstream_excludes_interleaved_run_and_agent(self):
        trace = self.write_trace([
            event("tool_call_started", "sh", tool="read_file", call="rh", args={"path": "src/helper.rs"}, timestamp=800),
            event("tool_call_completed", "ch", tool="read_file", call="rh", result={"path": "src/helper.rs", "content": self.helper_snapshot}, timestamp=850),
            event("tool_call_started", "s1", tool="read_file", call="r1", args={"path": "src/main.rs"}, timestamp=900),
            event("tool_call_completed", "c1", tool="read_file", call="r1", result={"path": "src/main.rs", "content": self.snapshot}, timestamp=950),
            event("model_call_completed", "m1", content="x" * 100, timestamp=1000),
            event("tool_call_started", "other-s", run="run-2", tool="read_file", call="other", args={"path": "x"}),
            event("tool_call_completed", "other-c", run="run-2", tool="read_file", call="other", result={"path": "x", "content": "x"}),
            event("tool_call_started", "ours-s", tool="read_summary", call="ours", args={"path": "src/main.rs"}),
            event("tool_call_completed", "ours-c", tool="read_summary", call="ours", result={"summary": "yes"}),
        ])
        cases, failures = extractor.extract(self.db, [trace])
        self.assertEqual([], failures)
        emitted = next(case for case in cases if case["emitted"])
        self.assertEqual(["ours-c"], [row["event_id"] for row in emitted["downstream_events"]])

    def test_same_content_paths_have_distinct_skip_ids(self):
        content = "same"
        trace = self.write_trace([
            event("tool_call_started", "s1", tool="read_file", call="r1", args={"path": "a.rs"}),
            event("tool_call_completed", "c1", tool="read_file", call="r1", result={"path": "a.rs", "content": content}),
            event("tool_call_started", "s2", tool="read_file", call="r2", args={"path": "b.rs"}),
            event("tool_call_completed", "c2", tool="read_file", call="r2", result={"path": "b.rs", "content": content}),
            event("model_call_completed", "m1", content="x" * 100),
        ])
        cases, failures = extractor.extract(self.db, [trace])
        self.assertEqual([], failures)
        self.assertEqual(2, len({case["case_id"] for case in cases}))
        self.assertTrue(all(hashlib.sha256(content.encode()).hexdigest() in case["case_id"] for case in cases))
        self.assertTrue(all("memory_metadata" not in case for case in cases))

    def test_cli_writes_both_outputs(self):
        trace = self.write_trace([])
        output = self.root / "out"
        output.mkdir()
        result = extractor.main(["--db", str(self.db), "--trace-glob", str(trace), "--output", str(output)])
        self.assertEqual(0, result)
        self.assertTrue((output / "cases.jsonl").exists())
        self.assertTrue((output / "protocol_failures.jsonl").exists())


if __name__ == "__main__":
    unittest.main()
