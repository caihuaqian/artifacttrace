from __future__ import annotations

import importlib.util
import json
import tempfile
import unittest
from pathlib import Path
from unittest import mock

BASE = Path(__file__).resolve().parents[1]
CORPUS = BASE / "corpus"
SPEC = importlib.util.spec_from_file_location("prepare_corpus", CORPUS / "prepare_corpus.py")
prepare_corpus = importlib.util.module_from_spec(SPEC)
assert SPEC.loader
SPEC.loader.exec_module(prepare_corpus)


class CorpusTests(unittest.TestCase):
    def test_frozen_corpus_hashes_and_manifest(self) -> None:
        manifest = prepare_corpus.load_manifest()
        prepare_corpus.validate_manifest(manifest)
        self.assertEqual([paper["id"] for paper in manifest["papers"]], [f"P{i:02d}" for i in range(1, 9)])
        self.assertEqual(manifest["converter"]["version"], "26.06.0")
        for paper in manifest["papers"]:
            self.assertEqual(paper["source_locator"], f"local-pdf://{paper['id']}")
            self.assertRegex(paper["pdf_sha256"], r"^[0-9a-f]{64}$")
            self.assertGreater(paper["pages"], 0)
            path = CORPUS / paper["text_path"]
            self.assertEqual(
                prepare_corpus.text_metadata(path),
                {"sha256": paper["text_sha256"], "bytes": paper["text_bytes"], "lines": paper["text_lines"]},
            )
            prepare_corpus.validate_text_quality(path)
        prepare_corpus.verify(verify_sources=False)

    def test_normalization_collapses_blank_runs_without_changing_text_lines(self) -> None:
        raw = b"alpha  \r\n   \r\n\r\n\r\nbeta\r\n"
        self.assertEqual(prepare_corpus.normalize_text_bytes(raw), b"alpha\n\nbeta\n")
        with tempfile.TemporaryDirectory() as directory:
            path = Path(directory) / "paper.txt"
            path.write_bytes(raw)
            with self.assertRaisesRegex(prepare_corpus.CorpusError, "blank-line run"):
                prepare_corpus.validate_text_quality(path)

    def test_prepare_refuses_to_overwrite_mismatched_text(self) -> None:
        source_manifest = prepare_corpus.load_manifest()
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            manifest = dict(source_manifest)
            manifest["papers"] = [dict(source_manifest["papers"][0])]
            manifest["papers"][0]["id"] = "P01"
            source = root / "source.pdf"
            source.write_bytes(b"pdf")
            target = root / "texts" / "P01.txt"
            target.parent.mkdir()
            target.write_text("existing\n", encoding="utf-8")
            paper = manifest["papers"][0]
            paper["source_locator"] = str(source)
            paper["pdf_sha256"] = prepare_corpus.sha256(source)
            generated = b"This generated paper line is long enough for quality validation.\n"
            paper["text_sha256"] = prepare_corpus.hashlib.sha256(generated).hexdigest()
            paper["text_bytes"] = len(generated)
            paper["text_lines"] = 1
            manifest_path = root / "manifest.json"
            manifest_path.write_text(json.dumps(manifest), encoding="utf-8")

            def fake_run(command, check):
                Path(command[-1]).write_bytes(generated)

            with mock.patch.object(prepare_corpus, "validate_manifest"), mock.patch.object(
                prepare_corpus.subprocess, "run", side_effect=fake_run
            ), self.assertRaisesRegex(prepare_corpus.CorpusError, "refusing to overwrite"):
                prepare_corpus.prepare(manifest_path)
            self.assertEqual(target.read_text(encoding="utf-8"), "existing\n")


class StageContractTests(unittest.TestCase):
    def test_six_ordered_stages_and_shared_contract(self) -> None:
        stages = json.loads((BASE / "tasks" / "stages.json").read_text(encoding="utf-8"))
        self.assertEqual(stages["schema_version"], 1)
        self.assertEqual([stage["id"] for stage in stages["stages"]], [f"S{i:02d}" for i in range(1, 7)])
        self.assertEqual(len({stage["artifact_path"] for stage in stages["stages"]}), 6)
        self.assertGreaterEqual(len(stages["shared_constraints"]), 5)
        self.assertEqual(stages["citation_format"]["document"], "[P01] through [P08]")
        for stage in stages["stages"]:
            self.assertTrue(stage["task"].strip())
            self.assertTrue(stage["artifact_path"].startswith("artifacts/"))
            self.assertTrue(stage["checkpoint_requirements"])

    def test_longitudinal_demo_is_exactly_ten_neutral_tasks(self) -> None:
        demo = json.loads((BASE / "tasks" / "longitudinal-demo-v1.json").read_text(encoding="utf-8"))
        self.assertEqual(demo["chain_id"], "longitudinal-demo-v1")
        self.assertEqual([task["id"] for task in demo["stages"]], [f"D{i:02d}" for i in range(1, 11)])
        text = json.dumps(demo, ensure_ascii=False).lower()
        self.assertNotIn("read_summary", text)
        self.assertNotIn("必须阅读全文", text)
        self.assertNotIn("必须精确引用", text)
        self.assertEqual(len({task["artifact_path"] for task in demo["stages"]}), 10)


if __name__ == "__main__":
    unittest.main()
