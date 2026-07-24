from __future__ import annotations

import json
import sys
import tempfile
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT))

from judge_runner import Provider, ProtocolError, TransientProviderError, _request, load_provider, parse_judge, run  # noqa: E402


GATES = {
    "emit_decision_correct": True,
    "grounded": True,
    "primary_attribution_correct": True,
    "atomic": True,
    "timeless": True,
    "non_duplicate": True,
    "dependencies_minimal": True,
    "no_contradiction": True,
    "no_hallucinated_identifier": True,
}
QUALITY = {"specificity": 2, "durability": 2, "novelty": 2, "atomicity": 2, "utility": 2, "concision": 2}
CASE = {
    "case_id": "blind-123", "run_id": "anonymous", "primary_path": "src/a.py",
    "primary_snapshot": {"path": "src/a.py", "content": "x = 1"},
    "associated_snapshots": [], "observation": "x is one", "base_summary": "",
    "existing_facets": [], "emitted": True, "facets": [{"facet": "x is initialized to 1", "dependencies": [{"path":"a.py","content_hash":"h","snapshot":"x=1","provenance":"test"}], "claims": [{"text":"x is initialized","spans":[{"dependency_ordinal":0,"start_line":1,"end_line":1,"quote_sha256":"0000000000000000000000000000000000000000000000000000000000000000"}]}]}], "facet": "x is initialized to 1",
    "dependencies": [], "downstream_events": [],
}
PROVIDER = Provider("https://example.invalid/v1/chat/completions", "same-model", "same-model", "third-model", "TEST_KEY")


def verdict(*, quality: dict[str, int] | None = None) -> dict:
    return {
        "case_id": CASE["case_id"], "run_id": CASE["run_id"],
        "hard_gates": dict(GATES), "quality": quality or dict(QUALITY),
        "prompt_version": "judge-v2",
    }


def response(value, usage=None):
    content = value if isinstance(value, str) else json.dumps(value)
    return {"choices": [{"message": {"content": content}}], "usage": usage or {"prompt_tokens": 10, "completion_tokens": 5}}


def read_jsonl(path: Path) -> list[dict]:
    return [json.loads(line) for line in path.read_text().splitlines() if line]


class Fake:
    def __init__(self, values):
        self.values = iter(values)
        self.calls = []

    def __call__(self, endpoint, headers, body):
        self.calls.append((endpoint, headers, body))
        return next(self.values)


class JudgeRunnerTests(unittest.TestCase):
    def setUp(self):
        self.temp = tempfile.TemporaryDirectory()
        self.root = Path(self.temp.name)

    def tearDown(self):
        self.temp.cleanup()

    def test_parse_requires_exact_prompt_version(self):
        missing = verdict()
        del missing["prompt_version"]
        with self.assertRaisesRegex(ProtocolError, "prompt_version must be judge-v2"):
            parse_judge(json.dumps(missing), CASE)
        wrong = verdict()
        wrong["prompt_version"] = "judge-v1"
        with self.assertRaisesRegex(ProtocolError, "prompt_version must be judge-v2"):
            parse_judge(json.dumps(wrong), CASE)
        self.assertEqual(parse_judge(json.dumps(verdict()), CASE)["prompt_version"], "judge-v2")

    def test_two_matching_judges_adjudicate(self):
        fake = Fake([response(verdict()), response(verdict())])
        out = self.root / "run"
        counts = run([CASE], PROVIDER, "prompt", out, transport=fake, api_key="secret-value")
        self.assertEqual(len(fake.calls), 2)
        self.assertEqual(counts["adjudicated.jsonl"], 1)
        self.assertEqual(read_jsonl(out / "adjudicated.jsonl")[0]["adjudication"], "judge_agreement")
        self.assertFalse(read_jsonl(out / "disagreements.jsonl"))

    def test_disagreement_without_third_judge(self):
        other = verdict(quality={**QUALITY, "utility": 1})
        fake = Fake([response(verdict()), response(other)])
        out = self.root / "run"
        run([CASE], PROVIDER, "prompt", out, transport=fake, api_key="secret-value")
        self.assertEqual(len(fake.calls), 2)
        self.assertEqual(len(read_jsonl(out / "disagreements.jsonl")), 1)
        self.assertFalse(read_jsonl(out / "adjudicated.jsonl"))

    def test_third_judge_adjudicates_disagreement(self):
        other = verdict(quality={**QUALITY, "utility": 1})
        final = verdict(quality={**QUALITY, "utility": 1})
        fake = Fake([response(verdict()), response(other), response(final)])
        out = self.root / "run"
        run([CASE], PROVIDER, "prompt", out, use_adjudicator=True, transport=fake, api_key="secret-value")
        self.assertEqual(len(fake.calls), 3)
        self.assertEqual(read_jsonl(out / "adjudicated.jsonl")[0]["adjudication"], "third_judge")
        self.assertEqual(fake.calls[2][2]["model"], "third-model")

    def test_invalid_json_gets_one_repair_then_records_failure(self):
        fake = Fake([response("not json"), response("still not json"), response(verdict())])
        out = self.root / "run"
        run([CASE], PROVIDER, "prompt", out, transport=fake, api_key="secret-value")
        self.assertEqual(len(fake.calls), 3)
        self.assertEqual(fake.calls[1][2]["messages"][-1]["role"], "user")
        errors = read_jsonl(out / "errors.jsonl")
        self.assertEqual(errors[0]["judge"], "a")
        self.assertEqual(errors[0]["attempts"], 2)
        self.assertIs(errors[0]["repair_attempted"], True)
        self.assertFalse(read_jsonl(out / "adjudicated.jsonl"))

    def test_secret_never_written_and_existing_output_rejected(self):
        secret = "do-not-persist-this"
        fake = Fake([response(verdict()), response(verdict())])
        out = self.root / "run"
        run([CASE], PROVIDER, "prompt", out, transport=fake, api_key=secret)
        for path in out.iterdir():
            self.assertNotIn(secret, path.read_text())
        with self.assertRaises(FileExistsError):
            run([CASE], PROVIDER, "prompt", out, transport=fake, api_key=secret)

    def test_request_omits_optional_temperature_and_reasoning(self):
        body = _request("model", [], PROVIDER)
        self.assertNotIn("temperature", body)
        self.assertNotIn("reasoning", body)

    def test_provider_config_supports_reasoning_and_null_temperature(self):
        config = self.root / "provider.json"
        config.write_text(json.dumps({
            "endpoint": "https://aigc.example/v1/chat/completions",
            "model": "deepseek",
            "api_key_env": "AIGC_KEY",
            "temperature": None,
            "max_tokens": 2000,
            "reasoning_effort": "medium",
        }))
        provider = load_provider(config)
        body = _request("deepseek", [], provider)
        self.assertNotIn("temperature", body)
        self.assertEqual(body["reasoning"], {"effort": "medium"})
        self.assertEqual(body["max_tokens"], 2000)

    def test_transient_transport_retries_then_succeeds(self):
        fake = Fake([
            TransientProviderError(429, "limited", 0), response(verdict()), response(verdict()),
        ])

        def transport(*args):
            value = fake(*args)
            if isinstance(value, Exception):
                raise value
            return value

        provider = Provider(PROVIDER.endpoint, PROVIDER.model_a, PROVIDER.model_b, PROVIDER.model_c, PROVIDER.api_key_env,
                            transport_retries=2, retry_backoff_seconds=0)
        out = self.root / "retry"
        run([CASE], provider, "prompt", out, transport=transport, api_key="secret")
        attempts = read_jsonl(out / "requests.jsonl")
        self.assertEqual(len(attempts), 3)
        self.assertEqual(attempts[0]["transport_status"], 429)
        self.assertEqual(attempts[1]["transport_status"], 200)
        self.assertEqual(len(read_jsonl(out / "token_usage.jsonl")), 3)

    def test_transient_transport_exhaustion_is_recorded(self):
        errors = [TransientProviderError(503, "unavailable", 0) for _ in range(3)]
        fake = Fake(errors + [response(verdict())])

        def transport(*args):
            value = fake(*args)
            if isinstance(value, Exception):
                raise value
            return value

        provider = Provider(PROVIDER.endpoint, PROVIDER.model_a, PROVIDER.model_b, PROVIDER.model_c, PROVIDER.api_key_env,
                            transport_retries=2, retry_backoff_seconds=0)
        out = self.root / "exhausted"
        run([CASE], provider, "prompt", out, transport=transport, api_key="secret")
        records = read_jsonl(out / "errors.jsonl")
        self.assertEqual(records[0]["judge"], "a")
        self.assertEqual(records[0]["stage"], "transport")
        self.assertEqual(len(read_jsonl(out / "requests.jsonl")), 4)

    def test_repair_uses_larger_token_budget(self):
        provider = Provider(PROVIDER.endpoint, PROVIDER.model_a, PROVIDER.model_b, PROVIDER.model_c, PROVIDER.api_key_env,
                            max_tokens=1800, repair_max_tokens=3000)
        fake = Fake([response(""), response(verdict()), response(verdict())])
        out = self.root / "repair-budget"
        run([CASE], provider, "prompt", out, transport=fake, api_key="secret")
        self.assertEqual(fake.calls[0][2]["max_tokens"], 1800)
        self.assertEqual(fake.calls[1][2]["max_tokens"], 3000)

    def test_dry_run_writes_requests_without_transport_or_key(self):
        def forbidden(*args):
            raise AssertionError("transport called")

        out = self.root / "dry"
        run([CASE], PROVIDER, "prompt", out, dry_run=True, transport=forbidden)
        requests = read_jsonl(out / "requests.jsonl")
        self.assertEqual([item["judge"] for item in requests], ["a", "b"])
        self.assertTrue(all(item["request"]["stream"] is False for item in requests))
        self.assertNotIn("Authorization", (out / "requests.jsonl").read_text())


if __name__ == "__main__":
    unittest.main()
