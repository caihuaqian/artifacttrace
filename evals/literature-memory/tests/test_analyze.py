import importlib.util
import json
import tempfile
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
spec = importlib.util.spec_from_file_location("literature_analyze", ROOT / "analyze.py")
analyze = importlib.util.module_from_spec(spec)
spec.loader.exec_module(analyze)
demo_spec = importlib.util.spec_from_file_location("literature_demo_analyze", ROOT / "demo_analyze.py")
demo_analyze = importlib.util.module_from_spec(demo_spec)
demo_spec.loader.exec_module(demo_analyze)


class AnalyzeTests(unittest.TestCase):
    def setUp(self):
        self.temp = tempfile.TemporaryDirectory()
        self.root = Path(self.temp.name)
        self.manifest = self.root / "manifest.json"
        text = "one\ntwo\nthree"
        paper = self.root / "P01.txt"
        paper.write_text(text)
        import hashlib
        self.manifest.write_text(json.dumps({
            "schema_version": 1,
            "corpus_id": "literature-memory-v1",
            "papers": [{
                "id": "P01", "text_path": "P01.txt",
                "text_sha256": hashlib.sha256(text.encode()).hexdigest(),
                "text_bytes": len(text.encode()), "text_lines": 3,
            }],
        }))

    def tearDown(self):
        self.temp.cleanup()

    def write_condition(self, condition, tools, memory=(), replicate=1):
        folder = self.root / condition
        folder.mkdir()
        (folder / "manifest.json").write_text(json.dumps({
            "schema": "artifacttrace.literature-memory.manifest.v1",
            "condition": condition,
            "replicate": replicate,
        }))
        runs = []
        for ordinal, stage_tools in enumerate(tools, 1):
            runs.append({
                "schema": analyze.RUN_SCHEMA, "condition": condition, "replicate": 1,
                "stage": f"S{ordinal:02}", "stage_ordinal": ordinal, "run_id": f"{condition}-{ordinal}",
                "status": "completed", "output_path": f"artifacts/{ordinal}.md",
                "agent_input_tokens": 10, "agent_output_tokens": 5, "wall_ms": 100,
                "tool_steps": stage_tools,
            })
        (folder / "runs.jsonl").write_text("".join(json.dumps(row) + "\n" for row in runs))
        (folder / "memory_calls.jsonl").write_text("".join(json.dumps(row) + "\n" for row in memory))

    @staticmethod
    def read(content="one\ntwo\nthree", start=1, shown=3):
        return {"tool_name": "read_file", "arguments": {"path": "papers/P01.txt"}, "result": {
            "path": "papers/P01.txt", "content": content, "lines": 3,
            "shown_lines": shown, "start_line": start,
        }}

    @staticmethod
    def summary():
        return {"tool_name": "read_summary", "arguments": {"path": "papers/P01.txt"}, "result": {
            "path": "papers/P01.txt", "summary": "short", "source": "cache",
        }}

    @staticmethod
    def redirected_read():
        return {"tool_name": "read_file", "arguments": {"path": "papers/P01.txt"}, "result": {
            "path": "papers/P01.txt", "summary": "short", "source": "cache",
            "redirected_from": "read_file", "full_content_returned": False,
        }}

    def test_redirected_read_counts_as_summary_not_file_bytes(self):
        self.write_condition("summary", [[self.redirected_read()]])
        row = analyze.analyze_condition(self.root / "summary", "summary", 1, {"P01": {"text_lines": 3}})
        self.assertEqual(row["read_summary_calls"], 1)
        self.assertEqual(row["read_file_calls"], 0)
        self.assertEqual(row["read_bytes"], 0)

    @staticmethod
    def memory(input_tokens=3, output_tokens=2):
        return {
            "schema": analyze.MEMORY_SCHEMA, "condition": "summary", "replicate": 1,
            "ordinal": 1, "phase": "base_summary", "max_tokens": 500,
            "prompt_sha256": "0" * 64, "response_sha256": "1" * 64, "error": None,
            "input_tokens": input_tokens, "output_tokens": output_tokens, "duration_ms": 10,
        }

    def test_counts_content_bytes_not_json_wrapper(self):
        self.write_condition("off", [[self.read()], [self.read("two", 2, 1)]])
        row = analyze.analyze_condition(self.root / "off", "off", 1, {"P01": {"text_lines": 3}})
        self.assertEqual(row["read_bytes"], len("one\ntwo\nthree".encode()) + len("two".encode()))
        self.assertEqual(row["repeat_read_bytes"], 3)
        self.assertEqual(row["interval_overlap_lines"], 1)
        self.assertEqual(row["full_read_calls"], 1)

    def test_analyzer_accepts_old_and_reasoning_aware_memory_records(self):
        old = self.memory()
        new = {**self.memory(), "ordinal": 2, "reasoning_tokens": 1}
        self.write_condition("summary", [[self.summary()]], [old, new])
        row = analyze.analyze_condition(self.root / "summary", "summary", 1, {"P01": {"text_lines": 3}})
        self.assertEqual(row["memory_tokens_observed"], 10)

    def test_summary_fallback_and_usage_missing(self):
        call = self.memory(None, None)
        self.write_condition("summary", [[self.summary(), self.read()]], [call])
        row = analyze.analyze_condition(self.root / "summary", "summary", 1, {"P01": {"text_lines": 3}})
        self.assertEqual(row["summary_fallback_rate"], 1.0)
        self.assertEqual(row["memory_usage_missing_calls"], 1)
        self.assertIsNone(row["tco_tokens"])

    def test_full_three_condition_analysis_and_bootstrap(self):
        self.write_condition("off", [[self.read()], [self.read()]])
        memory = self.memory()
        self.write_condition("summary", [[self.read()], [self.summary()]], [memory])
        prism_memory = {**memory, "condition": "prism"}
        self.write_condition("prism", [[self.read()], [self.summary()]], [prism_memory])
        result = analyze.analyze(self.root, self.manifest, samples=50, seed="fixed")
        self.assertTrue(result["valid"])
        self.assertEqual(result["effects"]["prism_vs_off_repeat_read_reduction"], 1.0)
        self.assertEqual(result["conditions"]["prism"]["tco_tokens"], 35)
        self.assertEqual(result["bootstrap"]["samples"], 50)
        self.assertFalse(result["conclusion_ready"])

    def test_direct_layout_uses_manifest_replicate(self):
        self.write_condition("off", [[self.read()]], replicate=2)
        self.write_condition("summary", [[self.summary()]], replicate=2)
        self.write_condition("prism", [[self.summary()]], replicate=2)
        discovered = analyze.discover(self.root)
        self.assertEqual({item[0] for item in discovered}, {2})

    def test_protocol_failure_fails_closed(self):
        self.write_condition("off", [[self.read()]])
        result = analyze.analyze(self.root, self.manifest, samples=10)
        self.assertFalse(result["valid"])
        self.assertTrue(result["protocol_failures"])


class DemoAnalyzeTests(unittest.TestCase):
    def setUp(self):
        self.temp = tempfile.TemporaryDirectory()
        self.root = Path(self.temp.name)
        papers = []
        for paper_id in ("P01", "P04", "P07"):
            text = f"frozen {paper_id} text"
            path = self.root / f"{paper_id}.txt"
            path.write_text(text)
            import hashlib
            papers.append({
                "id": paper_id,
                "text_path": path.name,
                "text_sha256": hashlib.sha256(text.encode()).hexdigest(),
                "text_bytes": len(text.encode()),
                "text_lines": 1,
            })
        self.manifest = self.root / "corpus.json"
        self.manifest.write_text(json.dumps({
            "schema_version": 1,
            "corpus_id": "literature-memory-v1",
            "papers": papers,
        }))

    def tearDown(self):
        self.temp.cleanup()

    def write_condition(self, condition, memory_usage=True):
        folder = self.root / condition
        folder.mkdir()
        shared = {
            "replicate": 1,
            "model": "fake",
            "live": False,
            "git_head": "0" * 40,
            "dirty_diff_sha256": "9" * 64,
            "corpus_manifest_sha256": "a" * 64,
            "stages_sha256": "b" * 64,
            "system_prompt_sha256": "c" * 64,
            "user_prompt_sha256": [str(i) for i in range(10)],
        }
        (folder / "manifest.json").write_text(json.dumps({
            "schema": "artifacttrace.literature-memory.manifest.v1",
            "condition": condition,
            "status": "completed",
            "paper_ids": ["P01", "P04", "P07"],
            "stage_ids": list(demo_analyze.TASKS),
            "summary_fingerprint": "summary-v1" if condition != "off" else None,
            "facet_pipeline_fingerprint": "facet-v1" if condition == "prism" else None,
            **shared,
        }))
        runs = []
        for ordinal, task in enumerate(demo_analyze.TASKS, 1):
            tool_name = "read_file" if condition == "off" or ordinal == 1 else "read_summary"
            result = ({
                "path": "papers/P01.txt", "content": "frozen P01 text", "lines": 1,
                "shown_lines": 1, "start_line": 1,
            } if tool_name == "read_file" else {
                "path": "papers/P01.txt", "summary": "cached", "source": "cache",
            })
            runs.append({
                "schema": analyze.RUN_SCHEMA, "condition": condition, "replicate": 1,
                "stage": task, "stage_ordinal": ordinal, "run_id": f"{condition}-{task}",
                "status": "completed", "output_path": f"artifacts/{task}.md",
                "agent_input_tokens": 10, "agent_output_tokens": 5, "wall_ms": 1,
                "tool_steps": [{"tool_name": tool_name, "arguments": {"path": "papers/P01.txt"}, "result": result}],
            })
        (folder / "runs.jsonl").write_text("".join(json.dumps(row) + "\n" for row in runs))
        memory = []
        if condition != "off":
            memory.append({
                "schema": analyze.MEMORY_SCHEMA, "condition": condition, "replicate": 1,
                "ordinal": 1, "phase": "base_summary", "task_id": "D01",
                "prompt_sha256": "d" * 64, "response_sha256": "e" * 64, "error": None,
                "input_tokens": 3 if memory_usage else None,
                "output_tokens": 2 if memory_usage else None, "duration_ms": 1,
            })
        (folder / "memory_calls.jsonl").write_text("".join(json.dumps(row) + "\n" for row in memory))
        (folder / "memory_export.json").write_text(json.dumps({"enabled": condition != "off", "summaries": 1, "facets": 1 if condition == "prism" else 0}))

    def test_ten_task_demo_analysis_and_report(self):
        for condition in demo_analyze.CONDITIONS:
            self.write_condition(condition)
        result = demo_analyze.analyze(self.root, self.manifest)
        self.assertEqual(result["conditions"]["prism"]["stages"], 10)
        self.assertEqual(len(result["conditions"]["prism"]["cumulative_tco_tokens"]), 10)
        self.assertEqual(result["conditions"]["prism"]["revisit_opportunities"], 22)
        self.assertEqual(result["conditions"]["prism"]["post_d05_mean_marginal_savings_vs_off"], 0.0)
        report = demo_analyze.markdown(result)
        self.assertIn("ten independent sessions", report)
        self.assertIn("| D10 |", report)
        self.assertIn("Sustained break-even / near", report)
        self.assertIn("D08/D09/D10", report)

    def test_post_d05_mean_marginal_savings_uses_d06_through_d10(self):
        for condition in demo_analyze.CONDITIONS:
            self.write_condition(condition)
        prism_path = self.root / "prism" / "runs.jsonl"
        runs = [json.loads(line) for line in prism_path.read_text().splitlines()]
        for index, tokens in enumerate((10, 9, 8, 7, 6), 5):
            runs[index]["agent_input_tokens"] = tokens
            runs[index]["agent_output_tokens"] = 0
        prism_path.write_text("".join(json.dumps(row) + "\n" for row in runs))
        result = demo_analyze.analyze(self.root, self.manifest)
        self.assertEqual(result["conditions"]["prism"]["post_d05_mean_marginal_savings_vs_off"], 7.0)

    def test_sustained_crossing_rejects_cross_then_reversal(self):
        self.assertEqual(demo_analyze.sustained_crossing([110, 190, 310, 390], [100, 200, 300, 400]), 4)
        self.assertIsNone(demo_analyze.sustained_crossing([110, 190, 310], [100, 200, 300]))
        self.assertEqual(demo_analyze.sustained_crossing([111, 219, 331, 439], [100, 200, 300, 400], 1.10), 4)

    def test_demo_analysis_rejects_code_and_summary_fingerprint_mismatches(self):
        for condition in demo_analyze.CONDITIONS:
            self.write_condition(condition)
        manifest_path = self.root / "summary" / "manifest.json"
        manifest = json.loads(manifest_path.read_text())
        manifest["git_head"] = "1" * 40
        manifest_path.write_text(json.dumps(manifest))
        with self.assertRaisesRegex(demo_analyze.BASE.ProtocolError, "git_head mismatch"):
            demo_analyze.analyze(self.root, self.manifest)
        manifest["git_head"] = "0" * 40
        manifest["summary_fingerprint"] = "different"
        manifest_path.write_text(json.dumps(manifest))
        with self.assertRaisesRegex(demo_analyze.BASE.ProtocolError, "summary_fingerprint mismatch"):
            demo_analyze.analyze(self.root, self.manifest)

    def test_demo_analysis_rejects_dirty_diff_mismatch(self):
        for condition in demo_analyze.CONDITIONS:
            self.write_condition(condition)
        manifest_path = self.root / "prism" / "manifest.json"
        manifest = json.loads(manifest_path.read_text())
        manifest["dirty_diff_sha256"] = "8" * 64
        manifest_path.write_text(json.dumps(manifest))
        with self.assertRaisesRegex(demo_analyze.BASE.ProtocolError, "dirty_diff_sha256 mismatch"):
            demo_analyze.analyze(self.root, self.manifest)

    def test_demo_analysis_rejects_old_five_task_scope(self):
        for condition in demo_analyze.CONDITIONS:
            self.write_condition(condition)
        manifest_path = self.root / "summary" / "manifest.json"
        manifest = json.loads(manifest_path.read_text())
        manifest["stage_ids"] = manifest["stage_ids"][:5]
        manifest_path.write_text(json.dumps(manifest))
        with self.assertRaisesRegex(demo_analyze.BASE.ProtocolError, "demo scope mismatch"):
            demo_analyze.analyze(self.root, self.manifest)

    def test_demo_analysis_keeps_missing_usage_fail_closed(self):
        self.write_condition("off")
        self.write_condition("summary", memory_usage=False)
        self.write_condition("prism")
        result = demo_analyze.analyze(self.root, self.manifest)
        self.assertEqual(result["conditions"]["summary"]["break_even_status"], "unknown_missing_memory_usage")
        self.assertIsNone(result["conditions"]["summary"]["post_d05_mean_marginal_savings_vs_off"])


if __name__ == "__main__":
    unittest.main()
