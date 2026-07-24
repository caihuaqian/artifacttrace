#!/usr/bin/env python3
"""Deterministically prepare and verify the frozen literature corpus."""

from __future__ import annotations

import argparse
import hashlib
import json
import os
import subprocess
import tempfile
from pathlib import Path

ROOT = Path(__file__).resolve().parent
MANIFEST = ROOT / "manifest.json"
CONVERTER = "/opt/homebrew/bin/pdftotext"
FLAGS = ["-layout", "-enc", "UTF-8", "-nopgbrk"]


class CorpusError(RuntimeError):
    pass


def sha256(path: Path) -> str:
    digest = hashlib.sha256()
    with path.open("rb") as stream:
        for chunk in iter(lambda: stream.read(1024 * 1024), b""):
            digest.update(chunk)
    return digest.hexdigest()


def text_metadata(path: Path) -> dict[str, object]:
    data = path.read_bytes()
    try:
        data.decode("utf-8")
    except UnicodeDecodeError as exc:
        raise CorpusError(f"not UTF-8: {path}") from exc
    return {
        "sha256": hashlib.sha256(data).hexdigest(),
        "bytes": len(data),
        "lines": len(data.splitlines()),
    }


def normalize_text_bytes(data: bytes) -> bytes:
    """Normalize only transport-level PDF extraction artifacts.

    Runs of blank/whitespace-only lines are collapsed to one blank line. Text,
    tables, page numbers, and non-blank line boundaries are otherwise preserved.
    """
    text = data.decode("utf-8").replace("\r\n", "\n").replace("\r", "\n")
    output: list[str] = []
    blank = False
    for line in text.split("\n"):
        if line.strip():
            output.append(line.rstrip())
            blank = False
        elif output and not blank:
            output.append("")
            blank = True
    while output and not output[-1]:
        output.pop()
    return ("\n".join(output) + "\n").encode("utf-8")


def validate_text_quality(path: Path) -> None:
    lines = path.read_text(encoding="utf-8").splitlines()
    longest_blank_run = current = 0
    for line in lines:
        if line.strip():
            current = 0
        else:
            current += 1
            longest_blank_run = max(longest_blank_run, current)
    if longest_blank_run > 1:
        raise CorpusError(f"non-canonical blank-line run in {path}: {longest_blank_run}")
    nonblank = [line for line in lines if line.strip()]
    if not nonblank or sum(len(line) for line in nonblank) / len(nonblank) < 20:
        raise CorpusError(f"implausibly sparse extracted text: {path}")


def load_manifest(path: Path = MANIFEST) -> dict:
    with path.open(encoding="utf-8") as stream:
        return json.load(stream)


def source_path(paper: dict) -> Path:
    locator = paper["source_locator"]
    if locator.startswith("local-pdf://"):
        root = os.environ.get("ARTIFACTTRACE_CORPUS_SOURCE_DIR")
        if not root:
            raise CorpusError(
                "ARTIFACTTRACE_CORPUS_SOURCE_DIR is required for local-pdf source locators"
            )
        return Path(root) / f"{paper['id']}.pdf"
    return Path(locator)


def validate_manifest(manifest: dict) -> None:
    if manifest.get("schema_version") != 1:
        raise CorpusError("unsupported manifest schema_version")
    papers = manifest.get("papers")
    if not isinstance(papers, list) or [p.get("id") for p in papers] != [f"P{i:02d}" for i in range(1, 9)]:
        raise CorpusError("manifest must contain exactly ordered P01-P08")
    if manifest.get("converter", {}).get("executable") != CONVERTER or manifest["converter"].get("arguments") != FLAGS:
        raise CorpusError("manifest converter contract differs from the fixed command")
    required = {"id", "title", "source_locator", "pdf_sha256", "pages", "text_path", "text_sha256", "text_bytes", "text_lines"}
    for paper in papers:
        missing = required - paper.keys()
        if missing:
            raise CorpusError(f"{paper.get('id', '?')} missing fields: {sorted(missing)}")


def prepare(manifest_path: Path = MANIFEST) -> None:
    manifest = load_manifest(manifest_path)
    validate_manifest(manifest)
    base = manifest_path.parent
    changed = False
    for paper in manifest["papers"]:
        source = source_path(paper)
        target = base / paper["text_path"]
        if not source.is_file():
            raise CorpusError(f"source PDF not found: {source}")
        actual_pdf = sha256(source)
        if actual_pdf != paper["pdf_sha256"]:
            raise CorpusError(f"PDF hash mismatch for {paper['id']}: {actual_pdf}")
        target.parent.mkdir(parents=True, exist_ok=True)
        with tempfile.NamedTemporaryFile(dir=target.parent, suffix=".txt", delete=False) as stream:
            temporary = Path(stream.name)
        try:
            subprocess.run([CONVERTER, *FLAGS, str(source), str(temporary)], check=True)
            temporary.write_bytes(normalize_text_bytes(temporary.read_bytes()))
            validate_text_quality(temporary)
            generated = text_metadata(temporary)
            recorded = {
                "sha256": paper["text_sha256"],
                "bytes": paper["text_bytes"],
                "lines": paper["text_lines"],
            }
            if all(value is None for value in recorded.values()):
                paper["text_sha256"] = generated["sha256"]
                paper["text_bytes"] = generated["bytes"]
                paper["text_lines"] = generated["lines"]
                changed = True
            elif recorded != generated:
                raise CorpusError(f"generated text metadata mismatch for {paper['id']}")
            if target.exists():
                existing = text_metadata(target)
                if existing != generated:
                    raise CorpusError(f"refusing to overwrite non-matching frozen text: {target}")
            else:
                temporary.replace(target)
        finally:
            temporary.unlink(missing_ok=True)
    if changed:
        manifest_path.write_text(json.dumps(manifest, indent=2, ensure_ascii=False) + "\n", encoding="utf-8")


def verify(manifest_path: Path = MANIFEST, *, verify_sources: bool = True) -> None:
    manifest = load_manifest(manifest_path)
    validate_manifest(manifest)
    base = manifest_path.parent
    for paper in manifest["papers"]:
        if verify_sources:
            source = source_path(paper)
            if not source.is_file() or sha256(source) != paper["pdf_sha256"]:
                raise CorpusError(f"source PDF missing or changed for {paper['id']}")
        target = base / paper["text_path"]
        if not target.is_file():
            raise CorpusError(f"frozen text missing for {paper['id']}")
        expected = {"sha256": paper["text_sha256"], "bytes": paper["text_bytes"], "lines": paper["text_lines"]}
        if text_metadata(target) != expected:
            raise CorpusError(f"frozen text hash/size mismatch for {paper['id']}")
        validate_text_quality(target)


def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("command", choices=("prepare", "verify"))
    parser.add_argument("--manifest", type=Path, default=MANIFEST)
    parser.add_argument("--no-source", action="store_true", help="verify frozen texts without local source PDFs")
    args = parser.parse_args()
    try:
        if args.command == "prepare":
            prepare(args.manifest)
        else:
            verify(args.manifest, verify_sources=not args.no_source)
    except (CorpusError, OSError, subprocess.CalledProcessError) as exc:
        parser.exit(1, f"error: {exc}\n")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
