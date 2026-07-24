import json
import sys
import tempfile
import unittest
from pathlib import Path

HERE = Path(__file__).parent
sys.path.insert(0, str(HERE))
from agreement import analyze, cohen_kappa, linear_weighted_kappa
from blind import blind_records
from map_gold import map_gold
from score import score
from validate_cases import HARD_GATES, QUALITY_DIMENSIONS, read_jsonl, validate_case, validate_gold, validate_judge


def judge(case_id="c1", run_id="r1", failed=()):
    return {
        "case_id": case_id,
        "run_id": run_id,
        "hard_gates": {name: name not in failed for name in HARD_GATES},
        "quality": {name: 2 for name in QUALITY_DIMENSIONS},
        "prompt_version": "judge-v2",
    }


def dependency(path):
    return {"path": path, "content_hash": f"hash-{path}", "snapshot": "content", "provenance": {"source": "trace"}}


def gold(case_id="c1", emitted=True, dependency_sets=None):
    return {
        "case_id": case_id,
        "gold_emit": emitted,
        "minimal_dependency_sets": dependency_sets if dependency_sets is not None else ([[]] if emitted else []),
        "gold_atomic_facts": ["durable fact"] if emitted else [],
    }


def case(case_id="c1", run_id="r1", emitted=True, dependencies=None):
    dependencies = dependencies or []
    facet_dependencies = dependencies or [dependency("src/main.rs")]
    claims = [{"text": "durable fact", "spans": [{"dependency_ordinal": 0, "start_line": 1, "end_line": 1, "quote_sha256": "0" * 64}]}]
    return {
        "case_id": case_id,
        "run_id": run_id,
        "primary_path": "src/main.rs",
        "primary_snapshot": {"path": "src/main.rs", "content": "fn main() {}"},
        "associated_snapshots": [],
        "observation": "The caller relies on this behavior.",
        "base_summary": "summary",
        "existing_facets": [],
        "emitted": emitted,
        "facets": [{"facet": "A durable semantic fact", "dependencies": facet_dependencies, "claims": claims}] if emitted else [],
        "facet": "A durable semantic fact" if emitted else None,
        "dependencies": facet_dependencies if emitted else [],
        "downstream_events": [],
    }


class ValidationTests(unittest.TestCase):
    def test_valid_records(self):
        self.assertEqual(validate_case(case(), 1), [])
        self.assertEqual(validate_gold(gold("c1", True, [["a"]]), 1), [])
        self.assertEqual(validate_judge(judge(), 1), [])

    def test_judge_requires_exact_protocol(self):
        missing_version = judge()
        del missing_version["prompt_version"]
        self.assertTrue(any(item["code"] == "missing_field" for item in validate_judge(missing_version, 1)))
        missing_gate = judge()
        del missing_gate["hard_gates"]["no_contradiction"]
        self.assertTrue(validate_judge(missing_gate, 1))
        scalar_quality = judge()
        scalar_quality["quality"] = 2
        self.assertTrue(validate_judge(scalar_quality, 1))
        wrong_version = judge()
        wrong_version["prompt_version"] = "judge-v1"
        self.assertTrue(validate_judge(wrong_version, 1))

    def test_case_fails_closed(self):
        broken = case(emitted=False)
        broken["facet"] = "unexpected"
        failures = validate_case(broken, 3)
        self.assertTrue(any(item["code"] == "invalid_field" for item in failures))

    def test_case_rejects_mismatched_dependency_projection(self):
        broken = case(dependencies=[dependency("src/main.rs")])
        broken["dependencies"] = [dependency("src/other.rs")]
        failures = validate_case(broken, 1)
        self.assertTrue(any("must equal facets[0].dependencies" in item["message"] for item in failures))

    def test_unknown_existing_facets_is_explicit(self):
        unknown = case()
        unknown["existing_facets"] = None
        unknown["existing_facets_status"] = "unknown"
        self.assertEqual(validate_case(unknown, 1), [])
        del unknown["existing_facets_status"]
        self.assertTrue(validate_case(unknown, 1))

    def test_string_dependencies_are_rejected(self):
        self.assertTrue(validate_case(case(dependencies=["src/main.rs"]), 1))

    def test_jsonl_reports_bad_and_blank_lines(self):
        with tempfile.TemporaryDirectory() as directory:
            path = Path(directory) / "input.jsonl"
            path.write_text('{}\n\nnot json\n', encoding="utf-8")
            records, failures = read_jsonl(path)
        self.assertEqual(records, [{}])
        self.assertEqual([item["code"] for item in failures], ["blank_line", "invalid_json"])


class BlindTests(unittest.TestCase):
    def test_stable_and_seeded(self):
        records = [case("c1", "r1"), case("c2", "r2")]
        first = blind_records(records, "seed")
        second = blind_records(list(reversed(records)), "seed")
        other = blind_records(records, "other")
        self.assertEqual(first, second)
        self.assertNotEqual(first, other)
        blinded, mapping = first
        self.assertEqual({item["run_id"] for item in blinded}, {"anonymous"})
        self.assertEqual({item["case_id"] for item in mapping}, {"c1", "c2"})

    def test_blind_whitelist_removes_leakage(self):
        record = case()
        record.update({"trace_path": "/secret/run-r1", "agent_id": "agent-secret", "memory_metadata": {"model": "variant-model", "generator_fingerprint": "fp"}})
        record["primary_snapshot"]["read_event"] = {"event_id": "leak"}
        record["dependencies"] = [dependency("src/helper.rs")]
        blinded, mapping = blind_records([record], "seed")
        payload = json.dumps(blinded)
        self.assertNotIn("secret", payload)
        self.assertNotIn("variant-model", payload)
        self.assertNotIn("fingerprint", payload)
        self.assertNotIn('"source": "trace"', payload)
        self.assertNotIn("read_event", payload)
        self.assertEqual(
            blinded[0]["dependencies"][0]["provenance"],
            {"source": "redacted_for_blind_review"},
        )
        self.assertEqual(blinded[0]["downstream_events"], [])
        self.assertIn("private_provenance", mapping[0])


class GoldMappingTests(unittest.TestCase):
    def test_maps_fixture_gold_to_blind_ids(self):
        fixtures = [{
            "case_id": "source-1",
            "gold_emit": True,
            "gold_atomic_facts": ["`f` returns one."],
            "minimal_dependency_sets": [["src/a.py"]],
            "forbidden_attributions": [],
            "contradictions": [],
            "eligibility_reason": "durable fact",
        }]
        mapping = [{"blind_id": "blind-1", "case_id": "source-1"}]
        rows = map_gold(fixtures, mapping)
        self.assertEqual(rows[0]["case_id"], "blind-1")
        self.assertEqual(rows[0]["gold_atomic_facts"], ["`f` returns one."])

    def test_rejects_missing_fixture_and_duplicate_blind_id(self):
        fixture = {
            "case_id": "source-1",
            "gold_emit": False,
            "gold_atomic_facts": [],
            "minimal_dependency_sets": [],
        }
        with self.assertRaises(ValueError):
            map_gold([fixture], [{"blind_id": "blind-1", "case_id": "missing"}])
        with self.assertRaises(ValueError):
            map_gold([fixture], [
                {"blind_id": "blind-1", "case_id": "source-1"},
                {"blind_id": "blind-1", "case_id": "source-1"},
            ])


class AgreementTests(unittest.TestCase):
    def test_perfect_and_chance_adjusted_agreement(self):
        self.assertEqual(cohen_kappa([True, False], [True, False]), 1.0)
        self.assertEqual(linear_weighted_kappa([0, 1, 2], [0, 1, 2]), 1.0)
        rows = [judge("c1", "r1"), judge("c2", "r1", failed=("grounded",))]
        result = analyze(rows, [json.loads(json.dumps(row)) for row in rows])
        self.assertTrue(result["valid"])
        self.assertEqual(result["exact_decision_agreement"], 1.0)
        self.assertEqual(result["hard_gates"]["grounded"]["kappa"], 1.0)

    def test_rejects_mismatched_case_sets(self):
        result = analyze([judge("c1")], [judge("c2")])
        self.assertFalse(result["valid"])
        self.assertEqual(result["protocol_failures"][0]["code"], "judge_case_set_mismatch")


class ScoreTests(unittest.TestCase):
    def test_metrics_and_bootstrap(self):
        cases = [case("c1", "r1", True, [dependency("a"), dependency("extra")]), case("c2", "r1", False)]
        gold_records = [
            gold("c1", True, [["a"]]),
            gold("c2", False),
        ]
        judges = [judge("c1", "r1"), judge("c2", "r1", failed=("grounded",))]
        judges[1]["quality"] = {name: 0 for name in QUALITY_DIMENSIONS}
        result = score(cases, gold_records, judges, samples=50, seed="fixed")
        self.assertTrue(result["valid"])
        self.assertEqual(result["emit_precision"], 1.0)
        self.assertEqual(result["emit_recall"], 1.0)
        self.assertEqual(result["dependency_precision"], 0.5)
        self.assertEqual(result["dependency_recall"], 1.0)
        self.assertEqual(result["hard_gate_pass_rate"], 0.5)
        self.assertEqual(result["hard_gate_pass_rates"]["grounded"], 0.5)
        self.assertEqual(result["hard_gate_pass_rates"]["atomic"], 1.0)
        self.assertEqual(result["unsafe_memory_rate"], 0.0)
        self.assertEqual(result["quality_eligible"], 1)
        self.assertEqual(result["quality_means"]["specificity"], 2.0)
        self.assertIn("emit_precision", result["bootstrap"]["intervals"])

    def test_unsafe_memory_rate_counts_failed_emissions(self):
        result = score(
            [case()],
            [gold()],
            [judge(failed=("no_contradiction",))],
            samples=10,
        )
        self.assertEqual(result["unsafe_memory_rate"], 1.0)
        self.assertEqual(result["unsafe_memory_counts"], {"unsafe": 1, "emitted": 1})
        self.assertEqual(result["quality_eligible"], 0)
        self.assertEqual(result["quality_means"], {})

    def test_skip_does_not_enter_quality_means(self):
        skipped = case(emitted=False)
        skipped_judge = judge()
        skipped_judge["quality"] = {name: 0 for name in QUALITY_DIMENSIONS}
        result = score(
            [skipped],
            [gold(emitted=False)],
            [skipped_judge],
            samples=10,
        )
        self.assertEqual(result["quality_eligible"], 0)
        self.assertEqual(result["quality_means"], {})

    def test_orphan_gold_is_protocol_failure(self):
        result = score([case()], [gold(), gold("orphan")], [judge()], samples=10)
        self.assertFalse(result["valid"])
        self.assertTrue(any(item["code"] == "orphan_gold" for item in result["protocol_failures"]))

    def test_missing_judge_is_protocol_failure(self):
        result = score(
            [case()],
            [gold()],
            [],
            samples=10,
        )
        self.assertFalse(result["valid"])
        self.assertTrue(any(item["code"] == "missing_judge" for item in result["protocol_failures"]))

    def test_alternative_minimal_dependency_set(self):
        result = score(
            [case(dependencies=[dependency("b")])],
            [gold(dependency_sets=[["a"], ["b"]])],
            [judge()],
            samples=10,
        )
        self.assertEqual(result["dependency_precision"], 1.0)
        self.assertEqual(result["dependency_recall"], 1.0)


if __name__ == "__main__":
    unittest.main()
