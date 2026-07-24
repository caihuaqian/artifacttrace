import importlib.util
import json
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
MANIFEST = ROOT.parent.parent / "fixtures" / "fresh" / "manifest.json"


def load(name, path):
    spec = importlib.util.spec_from_file_location(name, path)
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


validator = load("fresh_validator", ROOT / "validate_split.py")
annotations = load("fresh_annotations", ROOT / "validate_annotations.py")


class ManifestTests(unittest.TestCase):
    def test_all_local_schema_refs_resolve_to_existing_files(self):
        schemas = list((ROOT / "schemas").glob("*.json"))
        self.assertTrue(schemas)

        def refs(value):
            if isinstance(value, dict):
                if isinstance(value.get("$ref"), str):
                    yield value["$ref"]
                for child in value.values():
                    yield from refs(child)
            elif isinstance(value, list):
                for child in value:
                    yield from refs(child)

        for schema in schemas:
            data = json.loads(schema.read_text(encoding="utf-8"))
            for ref in refs(data):
                location = ref.split("#", 1)[0]
                if location and "://" not in location:
                    target = (schema.parent / location).resolve()
                    self.assertTrue(target.is_file(), f"{schema}: missing $ref {ref}")

    def test_frozen_manifest(self):
        data = json.loads(MANIFEST.read_text(encoding="utf-8"))
        self.assertEqual([], validator.validate_manifest(data))
        self.assertEqual(48, len(data["slots"]))
        self.assertEqual({"pending"}, {row["source_acquisition_status"] for row in data["slots"]})

    def test_family_cross_split_fails(self):
        data = json.loads(MANIFEST.read_text(encoding="utf-8"))
        data["slots"][32]["family_id"] = data["slots"][0]["family_id"]
        self.assertTrue(any("crosses splits" in error for error in validator.validate_manifest(data)))

    def test_label_in_manifest_fails(self):
        data = json.loads(MANIFEST.read_text(encoding="utf-8"))
        data["slots"][0]["gold_emit"] = True
        self.assertTrue(any("label fields" in error for error in validator.validate_manifest(data)))


class AnnotationValidationTests(unittest.TestCase):
    def test_b1_rejects_non_derived_eligibility(self):
        fact = {"runtime_eligibility": "ineligible", "existing_relation": "absent", "base_relation": "absent",
                "observation_supported": True, "snapshot_supported": True, "primary_correct": True,
                "durable": True, "useful": True}
        row = {"blind_id": "fresh-1", "annotator_id": "ann-ABCD", "phase": "B1", "source_candidate_facts": [fact], "runtime_gold_emit": False}
        self.assertTrue(annotations.validate_b1(row))

    def test_b1_runs_full_conditioned_validator_and_checks_identity(self):
        malformed = {"blind_id": "", "annotator_id": "person", "phase": "B1",
                     "source_candidate_facts": [{"runtime_eligibility": "eligible"}], "runtime_gold_emit": True}
        errors = annotations.validate_b1(malformed)
        self.assertTrue(any("blind_id" in error for error in errors))
        self.assertTrue(any("annotator_id" in error for error in errors))
        self.assertTrue(any("missing_fact_field" in error for error in errors))

    def test_b2_requires_reviews_and_min_and_aggregation(self):
        gates = {name: True for name in annotations.HARD_GATES}
        quality = {name: 2 for name in annotations.QUALITY_DIMENSIONS}
        reviews = [{"facet_index": 0, "hard_gates": gates, "quality": quality},
                   {"facet_index": 1, "hard_gates": {**gates, "grounded": False},
                    "quality": {**quality, "utility": 0}}]
        valid = {"blind_id": "fresh-1", "annotator_id": "ann-ABCD", "phase": "B2", "facet_count": 2, "facet_reviews": reviews,
                 "hard_gates": {**gates, "grounded": False}, "quality": {**quality, "utility": 0}}
        self.assertEqual([], annotations.validate_b2(valid))
        invalid = json.loads(json.dumps(valid)); invalid["hard_gates"]["grounded"] = True
        self.assertTrue(annotations.validate_b2(invalid))
        invalid = json.loads(json.dumps(valid)); invalid["facet_reviews"] = invalid["facet_reviews"][:1]
        self.assertTrue(annotations.validate_b2(invalid))


class PacketTests(unittest.TestCase):
    def run_generator(self, manifest, cases, bases, phase="a", unlock=False, gold_lock=False):
        output = manifest.parent / "out"
        command = [sys.executable, str(ROOT / "generate_packets.py"), "--manifest", str(manifest),
                   "--cases", str(cases), "--frozen-base", str(bases), "--phase", phase,
                   "--output", str(output)]
        if unlock:
            command.append("--unlock-locked-phase-b")
        if gold_lock:
            lock = manifest.parent / "gold-lock.json"
            lock.write_text(json.dumps({"phase": "B1", "status": "locked", "adjudicated_sha256": "0" * 64}))
            command.extend(["--gold-lock-manifest", str(lock)])
        return subprocess.run(command, text=True, capture_output=True), output

    def fixture(self, directory, split="dev", status="materialized", label=False):
        manifest = {"design_id": "test", "slots": [{"slot_id": "X1", "split": split,
            "domain": "code", "language": "Python", "content_type": "source_file",
            "family_id": "fx", "scenario": "base_absent", "source_acquisition_status": status}]}
        case = {"slot_id": "X1", "primary_path": "a.py", "primary_snapshot": "x = 1",
                "associated_snapshots": [], "observation": "observed x", "existing_facets": [],
                "emitted": False, "facets": [], "facet": None, "dependencies": []}
        if label:
            case["gold_emit"] = True
        base = {"slot_id": "X1", "base_summary": "frozen", "base_facets": []}
        paths = [directory / name for name in ("manifest.json", "cases.jsonl", "base.jsonl")]
        paths[0].write_text(json.dumps(manifest), encoding="utf-8")
        paths[1].write_text(json.dumps(case) + "\n", encoding="utf-8")
        paths[2].write_text(json.dumps(base) + "\n", encoding="utf-8")
        return paths

    def test_blind_packet_whitelist(self):
        with tempfile.TemporaryDirectory() as raw:
            result, output = self.run_generator(*self.fixture(Path(raw)))
            self.assertEqual(0, result.returncode, result.stderr)
            row = json.loads((output / "phase-a.jsonl").read_text())
            self.assertNotIn("slot_id", row)
            self.assertNotIn("split", row)
            self.assertNotIn("family_id", row)
            self.assertEqual("frozen", row["base_summary"])

    def test_pending_source_rejected(self):
        with tempfile.TemporaryDirectory() as raw:
            result, _ = self.run_generator(*self.fixture(Path(raw), status="pending"))
            self.assertNotEqual(0, result.returncode)

    def test_label_leak_rejected(self):
        with tempfile.TemporaryDirectory() as raw:
            result, _ = self.run_generator(*self.fixture(Path(raw), label=True))
            self.assertNotEqual(0, result.returncode)

    def test_b1_excludes_all_producer_fields(self):
        with tempfile.TemporaryDirectory() as raw:
            result, output = self.run_generator(*self.fixture(Path(raw)), phase="b1")
            self.assertEqual(0, result.returncode, result.stderr)
            row = json.loads((output / "phase-b1.jsonl").read_text())
            self.assertEqual("B1", row["phase"])
            for field in ("emitted", "facet", "facets", "dependencies"):
                self.assertNotIn(field, row)

    def test_b2_requires_gold_lock_and_includes_authoritative_facets(self):
        with tempfile.TemporaryDirectory() as raw:
            paths = self.fixture(Path(raw))
            result, _ = self.run_generator(*paths, phase="b2")
            self.assertNotEqual(0, result.returncode)
            result, output = self.run_generator(*paths, phase="b2", gold_lock=True)
            self.assertEqual(0, result.returncode, result.stderr)
            row = json.loads((output / "phase-b2.jsonl").read_text())
            self.assertEqual("B2", row["phase"])
            self.assertIn("facets", row)
            self.assertIn("emitted", row)

    def test_locked_phase_b_requires_unlock(self):
        with tempfile.TemporaryDirectory() as raw:
            paths = self.fixture(Path(raw), split="locked")
            result, _ = self.run_generator(*paths, phase="b1")
            self.assertNotEqual(0, result.returncode)
            result, output = self.run_generator(*paths, phase="b1", unlock=True)
            self.assertEqual(0, result.returncode, result.stderr)
            self.assertTrue((output / "phase-b1.jsonl").is_file())


if __name__ == "__main__":
    unittest.main()
