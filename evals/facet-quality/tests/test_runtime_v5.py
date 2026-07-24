import copy
import sys
import unittest
from pathlib import Path

HERE = Path(__file__).parents[1]
sys.path.insert(0, str(HERE))

from build_gold_packet import build_packet
from checkpoint import create_checkpoint, validate_checkpoint
from fact_score import score
from runtime_gold import derive_runtime_gold_emit, validate_conditioned_gold


def canonical(case_id="c1", emitted=True):
    return {"case_id": case_id, "logical_case_id": "cluster-1", "run_id": "r", "primary_path": "a.py", "primary_snapshot": {"path": "a.py", "content": "x=1"}, "associated_snapshots": [], "observation": "x is one", "base_summary": "module", "existing_facets": [], "emitted": emitted, "facets": [{"facet": "x is one", "dependencies": [{"path":"a.py","content_hash":"h","snapshot":"x=1","provenance":"test"}], "claims": [{"text":"x is one","spans":[{"dependency_ordinal":0,"start_line":1,"end_line":1,"quote_sha256":"0000000000000000000000000000000000000000000000000000000000000000"}]}]}] if emitted else [], "facet": "x is one" if emitted else None, "dependencies": [{"path":"a.py","content_hash":"h","snapshot":"x=1","provenance":"test"}] if emitted else [], "downstream_events": []}


def fact(eligibility="eligible"):
    row = {"id": "f1", "atomic_fact": "x is one", "observation_supported": True, "snapshot_supported": True, "primary_correct": True, "durable": True, "useful": True, "base_relation": "absent", "existing_relation": "absent", "runtime_eligibility": eligibility, "reason": "supported and novel", "minimal_dependency_sets": [["a.py"]], "evidence_spans": [{"source": "primary_snapshot", "path": "a.py", "quote": "x=1"}]}
    return row


def gold():
    return {"case_id": "c1", "logical_case_id": "cluster-1", "source_candidate_facts": [fact()], "runtime_gold_emit": True}


def output(variant, correct=True):
    return {"case_id": "c1", "logical_case_id": "cluster-1", "variant": variant, "emitted": True, "claims": [{"id": "p1", "claim": "x is one", "source_fact_ids": ["f1"] if correct else [], "correct": correct, "canonicalization_correct": correct, "compound": False}], "dependency_paths": ["a.py"]}


class RuntimeGoldTests(unittest.TestCase):
    def test_derivation_and_contradiction(self):
        row = gold()
        self.assertTrue(derive_runtime_gold_emit(row["source_candidate_facts"]))
        self.assertEqual(validate_conditioned_gold(row), [])
        row["source_candidate_facts"][0]["existing_relation"] = "unknown"
        self.assertTrue(validate_conditioned_gold(row))
        row["source_candidate_facts"][0]["runtime_eligibility"] = "uncertain"
        row["runtime_gold_emit"] = False
        self.assertEqual(validate_conditioned_gold(row), [])

    def test_packet_is_strict_whitelist(self):
        packet = build_packet([canonical()], ["c1"])[0]
        for forbidden in ("emitted", "facet", "dependencies", "version", "outcome", "provenance"):
            self.assertNotIn(forbidden, packet)
        with self.assertRaises(ValueError):
            build_packet([canonical()], [])

    def test_checkpoint_detects_pair_change(self):
        v4 = [canonical()]
        checkpoint = create_checkpoint(v4)
        self.assertEqual(validate_checkpoint(checkpoint, v4, copy.deepcopy(v4)), [])
        v5 = copy.deepcopy(v4); v5[0]["base_summary"] = "changed"
        self.assertTrue(any(f["code"] == "pair_input_mismatch" for f in validate_checkpoint(checkpoint, v4, v5)))

    def test_fully_entailed_fact_counts_for_source_not_eligible_coverage(self):
        row = gold()
        duplicate = fact("ineligible")
        duplicate["id"] = "f2"
        duplicate["atomic_fact"] = "x is already summarized"
        duplicate["base_relation"] = "fully_entailed"
        duplicate["reason"] = "already entailed by base"
        row["source_candidate_facts"].append(duplicate)
        annotations = []
        for variant in ("v4", "v5"):
            item = output(variant)
            item["claims"].append({"id": "p2", "claim": "duplicate", "source_fact_ids": ["f2"],
                                   "correct": True, "canonicalization_correct": True, "compound": False})
            annotations.append(item)
        result = score([row], annotations, samples=5, seed="duplicate")
        metrics = result["variants"]["v5"]
        self.assertEqual(metrics["eligible_fact_counts"], {"covered": 1, "eligible": 1})
        self.assertEqual(metrics["source_fact_counts"], {"covered": 2, "source": 2})
        self.assertEqual(metrics["source_fact_coverage"], 1.0)
        self.assertEqual(metrics["emitted_claim_precision"], 0.5)

    def test_dependency_metrics_use_only_matched_eligible_and_report_exact_span(self):
        row = gold()
        second = fact("eligible")
        second["id"] = "f2"
        second["atomic_fact"] = "second eligible fact"
        second["minimal_dependency_sets"] = [["b.py"]]
        row["source_candidate_facts"].append(second)
        annotations = []
        for variant in ("v4", "v5"):
            item = output(variant)
            item["claims"][0]["span_valid"] = variant == "v5"
            annotations.append(item)
        result = score([row], annotations, samples=5, seed="dependency")
        v5 = result["variants"]["v5"]
        self.assertEqual(v5["eligible_fact_coverage"], 0.5)
        self.assertEqual(v5["dependency_recall"], 1.0)
        self.assertEqual(v5["dependency_union_exact"], 1.0)
        self.assertEqual(v5["span_valid_rate"], 1.0)
        self.assertEqual(result["variants"]["v4"]["span_valid_rate"], 0.0)

    def test_fact_annotation_span_valid_is_strictly_typed(self):
        malformed = output("v5")
        malformed["claims"][0]["span_valid"] = "yes"
        result = score([gold()], [output("v4"), malformed], samples=5)
        self.assertFalse(result["valid"])
        self.assertTrue(any(f["code"] == "invalid_span_valid" for f in result["protocol_failures"]))
        unknown = output("v5")
        unknown["claims"][0]["spans"] = []
        result = score([gold()], [output("v4"), unknown], samples=5)
        self.assertFalse(result["valid"])
        self.assertTrue(any(f["code"] == "unknown_claim_field" for f in result["protocol_failures"]))

    def test_fact_score_and_fail_closed(self):
        result = score([gold()], [output("v4", False), output("v5", True)], samples=20, seed="x")
        self.assertTrue(result["valid"])
        self.assertEqual(result["variants"]["v5"]["emitted_claim_precision"], 1.0)
        self.assertEqual(result["mcnemar_counts"]["v4_wrong_v5_right"], 0)  # both emitted: emit decision is correct
        orphan = output("v5"); orphan["claims"][0]["source_fact_ids"] = ["missing"]
        result = score([gold()], [output("v4"), orphan], samples=5)
        self.assertFalse(result["valid"])
        self.assertTrue(any(f["code"] == "orphan_fact_reference" for f in result["protocol_failures"]))


if __name__ == "__main__":
    unittest.main()
