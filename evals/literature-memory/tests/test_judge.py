from __future__ import annotations

import importlib.util
import json
import os
import tempfile
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
SPEC = importlib.util.spec_from_file_location("literature_judge", ROOT / "judge.py")
assert SPEC and SPEC.loader
judge = importlib.util.module_from_spec(SPEC)
import sys
sys.modules[SPEC.name] = judge
SPEC.loader.exec_module(judge)

DATA = {
    "stages": [{"stage_id": "s1", "output": "[P01] Accuracy was 90%.", "metadata": {"condition": "PRISM", "replicate": 7, "private_provenance": "hidden"}}],
    "documents": [{"document_id": "P01", "title": "Paper", "text": "Results\nAccuracy was 90% on test set.", "metadata": {"source_path": "/private/paper.pdf"}}],
    "metadata": {"condition": "OFF", "replicate": 2, "private_provenance": "secret-origin"},
}
PROVIDER = judge.Provider("https://example.invalid/v1/chat/completions", "extract", "judge-a", "judge-b", "judge-c", "TEST_KEY", transport_retries=0)


def response(value, usage=None):
    return {"choices": [{"message": {"content": value if isinstance(value, str) else json.dumps(value)}}], "usage": usage or {"prompt_tokens": 3, "completion_tokens": 2}}


def extraction(claim_type="numeric"):
    return {"prompt_version": "judge-v1", "stage_id": "s1", "claims": [{"claim_id": "c1", "text": "Accuracy was 90%.", "claim_type": claim_type, "cited_document_ids": ["P01"]}]}


def verdict(status="supported", exact=True, supporting=None, spans=None):
    supporting = ["P01"] if supporting is None else supporting
    spans = [{"document_id": "P01", "start_line": 2, "end_line": 2, "quote": "Accuracy was 90% on test set."}] if spans is None else spans
    return {"prompt_version": "judge-v1", "claim_id": "c1", "verdict": status, "cited_document_ids": ["P01"], "supporting_document_ids": supporting, "numeric_condition_exact": exact, "spans": spans, "rationale": "The frozen result line provides the value and condition."}


class Fake:
    def __init__(self, values):
        self.values = iter(values)
        self.calls = []

    def __call__(self, endpoint, headers, body):
        self.calls.append((endpoint, headers, body))
        value = next(self.values)
        if isinstance(value, Exception):
            raise value
        return value


def records(path):
    return [json.loads(line) for line in path.read_text().splitlines() if line]


class JudgeTests(unittest.TestCase):
    def setUp(self):
        self.temp = tempfile.TemporaryDirectory()
        self.root = Path(self.temp.name)
        self.previous_key = os.environ.get("TEST_KEY")
        os.environ["TEST_KEY"] = "key"

    def tearDown(self):
        if self.previous_key is None:
            os.environ.pop("TEST_KEY", None)
        else:
            os.environ["TEST_KEY"] = self.previous_key
        self.temp.cleanup()

    def test_secret_not_persisted_and_output_refuses_overwrite(self):
        secret = "never-write-this-token"
        os.environ["TEST_KEY"] = secret
        fake = Fake([response(extraction()), response(verdict()), response(verdict())])
        out = self.root / "out"
        judge.run(DATA, PROVIDER, "prompt", out, transport=fake)
        for path in out.iterdir():
            text = path.read_text()
            self.assertNotIn(secret, text)
            self.assertNotIn("Authorization", text)
        with self.assertRaises(FileExistsError):
            judge.run(DATA, PROVIDER, "prompt", out, dry_run=True)

    def test_blinds_condition_replicate_and_private_provenance(self):
        fake = Fake([response(extraction()), response(verdict()), response(verdict())])
        out = self.root / "blind"
        judge.run(DATA, PROVIDER, "prompt", out, transport=fake)
        serialized = json.dumps([call[2] for call in fake.calls])
        for forbidden in ("PRISM", "OFF", "replicate", "private_provenance", "secret-origin", "/private/paper.pdf"):
            self.assertNotIn(forbidden, serialized)
        self.assertIn("Accuracy was 90%", serialized)

    def test_format_repair_is_fixed_to_one_attempt(self):
        fake = Fake([response("not json"), response(extraction()), response(verdict()), response(verdict())])
        out = self.root / "repair"
        judge.run(DATA, PROVIDER, "prompt", out, transport=fake)
        self.assertEqual(len(fake.calls), 4)
        self.assertEqual(fake.calls[1][2]["messages"][-1]["role"], "user")
        self.assertIn("corrected JSON", fake.calls[1][2]["messages"][-1]["content"])

    def test_disagreement_and_third_judge(self):
        contradicted = verdict("contradicted", False)
        fake = Fake([response(extraction()), response(verdict()), response(contradicted), response(contradicted)])
        out = self.root / "disagreement"
        judge.run(DATA, PROVIDER, "prompt", out, transport=fake, use_adjudicator=True)
        self.assertEqual(len(records(out / "disagreements.jsonl")), 1)
        final = records(out / "adjudicated.jsonl")[0]
        self.assertEqual(final["adjudication"], "third_judge")
        self.assertEqual(final["verdict"], "contradicted")
        self.assertEqual(fake.calls[-1][2]["model"], "judge-c")

    def test_invalid_document_ids_and_spans_rejected(self):
        packet = {"claim_id": "c1", "claim_type": "numeric", "cited_document_ids": ["P01"], "documents": DATA["documents"]}
        invalid_id = verdict()
        invalid_id["supporting_document_ids"] = ["P99"]
        with self.assertRaisesRegex(judge.ProtocolError, "unknown document"):
            judge.validate_verdict(invalid_id, packet)
        invalid_span = verdict()
        invalid_span["spans"][0]["quote"] = "fabricated"
        with self.assertRaisesRegex(judge.ProtocolError, "exactly equal"):
            judge.validate_verdict(invalid_span, packet)
        invalid_span = verdict()
        invalid_span["spans"][0]["end_line"] = 99
        with self.assertRaisesRegex(judge.ProtocolError, "outside"):
            judge.validate_verdict(invalid_span, packet)

    def test_cross_field_numeric_and_citation_validation(self):
        packet = {"claim_id": "c1", "claim_type": "numeric", "cited_document_ids": ["P01"], "documents": DATA["documents"]}
        wrong = verdict()
        wrong["numeric_condition_exact"] = None
        with self.assertRaisesRegex(judge.ProtocolError, "numeric claims require"):
            judge.validate_verdict(wrong, packet)
        wrong = verdict()
        wrong["cited_document_ids"] = []
        with self.assertRaisesRegex(judge.ProtocolError, "preserve"):
            judge.validate_verdict(wrong, packet)
        unsupported = verdict("insufficient", False, [], [])
        self.assertEqual(judge.validate_verdict(unsupported, packet)["verdict"], "insufficient")

    def test_all_numeric_and_citation_plus_sampled_other_are_judged(self):
        extracted = extraction()
        extracted["claims"] += [
            {"claim_id": "c2", "text": "Paper discusses testing.", "claim_type": "citation", "cited_document_ids": ["P01"]},
            {"claim_id": "c3", "text": "Testing was discussed.", "claim_type": "other", "cited_document_ids": []},
            {"claim_id": "c4", "text": "This unselected claim is omitted.", "claim_type": "other", "cited_document_ids": []},
        ]
        data = {**DATA, "audit_other_claim_ids": ["c3"]}

        def v(cid, numeric, cited):
            value = verdict("insufficient", numeric, [], [])
            value["claim_id"] = cid
            value["cited_document_ids"] = cited
            value["rationale"] = "The frozen evidence is insufficient."
            return value

        values = [response(extracted)]
        for cid, exact, cited in (("c1", False, ["P01"]), ("c2", None, ["P01"]), ("c3", None, [])):
            values += [response(v(cid, exact, cited)), response(v(cid, exact, cited))]
        fake = Fake(values)
        out = self.root / "selection"
        judge.run(data, PROVIDER, "prompt", out, transport=fake)
        self.assertEqual(len(records(out / "judge-a.jsonl")), 3)
        self.assertNotIn("c4", {item["claim_id"] for item in records(out / "judge-a.jsonl")})

    def test_dry_run_needs_no_key_and_never_calls_network(self):
        os.environ.pop("TEST_KEY", None)
        def forbidden(*args):
            raise AssertionError("network called")
        out = self.root / "dry"
        judge.run(DATA, PROVIDER, "prompt", out, dry_run=True, transport=forbidden)
        requests = records(out / "requests.jsonl")
        self.assertEqual(len(requests), 1)
        self.assertEqual(requests[0]["phase"], "extract")
        self.assertNotIn("Authorization", (out / "requests.jsonl").read_text())


if __name__ == "__main__":
    unittest.main()
