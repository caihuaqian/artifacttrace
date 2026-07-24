#!/usr/bin/env python3
"""Blind, two-stage LLM audit for literature-memory stage outputs.

Stage 1 asks an LLM to decompose each stage output into atomic claims. Stage 2
sends selected claims and the frozen document text to two independent judges,
with optional third-judge adjudication. The module deliberately has no provider
SDK dependency and never persists request headers.
"""

from __future__ import annotations

import argparse
import hashlib
import json
import os
import re
import sys
import time
import urllib.error
import urllib.request
from dataclasses import dataclass
from pathlib import Path
from typing import Any, Callable, Iterable
from urllib.parse import urlparse

PROMPT_VERSION = "judge-v1"
FORMAT_ATTEMPTS = 2
BLINDED_KEYS = {
    "condition", "condition_id", "condition_name", "replicate", "replicate_id",
    "private_provenance", "provenance_private", "workspace", "workspace_path",
    "source_locator", "source_path", "pdf_path", "run_id", "order",
}
OUTPUT_FILES = (
    "claims.jsonl", "judge-a.jsonl", "judge-b.jsonl", "adjudicated.jsonl",
    "disagreements.jsonl", "errors.jsonl", "requests.jsonl", "token-ledger.jsonl",
)


class ProtocolError(ValueError):
    """The model returned data that violates the protocol."""


class TransientProviderError(RuntimeError):
    def __init__(self, status: int, message: str, retry_after: float | None = None) -> None:
        super().__init__(message)
        self.status = status
        self.retry_after = retry_after


@dataclass(frozen=True)
class Provider:
    endpoint: str
    extractor_model: str
    judge_a_model: str
    judge_b_model: str
    adjudicator_model: str | None
    api_key_env: str
    max_tokens: int | None = None
    repair_max_tokens: int | None = None
    transport_retries: int = 2
    retry_backoff_seconds: float = 2.0
    request_interval_seconds: float = 0.0


Transport = Callable[[str, dict[str, str], dict[str, Any]], dict[str, Any]]


def blind(value: Any) -> Any:
    """Recursively remove experimental/private provenance before model access."""
    if isinstance(value, dict):
        return {key: blind(item) for key, item in value.items() if key.lower() not in BLINDED_KEYS}
    if isinstance(value, list):
        return [blind(item) for item in value]
    return value


def _id(prefix: str, *parts: str) -> str:
    digest = hashlib.sha256("\0".join(parts).encode()).hexdigest()[:16]
    return f"{prefix}-{digest}"


def _exact_keys(value: dict[str, Any], required: set[str], optional: set[str] = set()) -> None:
    missing = required - set(value)
    extra = set(value) - required - optional
    if missing or extra:
        raise ProtocolError(f"missing fields={sorted(missing)}; unknown fields={sorted(extra)}")


def validate_input(value: Any) -> dict[str, Any]:
    if not isinstance(value, dict):
        raise ProtocolError("input must be an object")
    _exact_keys(value, {"stages", "documents"}, {"audit_other_claim_ids", "metadata"})
    stages, documents = value["stages"], value["documents"]
    if not isinstance(stages, list) or not stages:
        raise ProtocolError("stages must be a non-empty array")
    if not isinstance(documents, list) or not documents:
        raise ProtocolError("documents must be a non-empty array")
    stage_ids: set[str] = set()
    for stage in stages:
        if not isinstance(stage, dict):
            raise ProtocolError("each stage must be an object")
        _exact_keys(stage, {"stage_id", "output"}, {"metadata"})
        if not isinstance(stage["stage_id"], str) or not stage["stage_id"] or stage["stage_id"] in stage_ids:
            raise ProtocolError("stage_id must be a unique non-empty string")
        if not isinstance(stage["output"], str):
            raise ProtocolError("stage output must be a string")
        stage_ids.add(stage["stage_id"])
    document_ids: set[str] = set()
    for document in documents:
        if not isinstance(document, dict):
            raise ProtocolError("each document must be an object")
        _exact_keys(document, {"document_id", "text"}, {"title", "sha256", "metadata"})
        identifier = document["document_id"]
        if not isinstance(identifier, str) or not identifier or identifier in document_ids:
            raise ProtocolError("document_id must be a unique non-empty string")
        if not isinstance(document["text"], str):
            raise ProtocolError("document text must be a string")
        if "sha256" in document and document["sha256"] != hashlib.sha256(document["text"].encode()).hexdigest():
            raise ProtocolError(f"document hash mismatch: {identifier}")
        document_ids.add(identifier)
    sampled = value.get("audit_other_claim_ids", [])
    if not isinstance(sampled, list) or any(not isinstance(item, str) for item in sampled) or len(sampled) != len(set(sampled)):
        raise ProtocolError("audit_other_claim_ids must contain unique strings")
    return value


def validate_claims(value: Any, stage_id: str, document_ids: set[str]) -> list[dict[str, Any]]:
    if not isinstance(value, dict):
        raise ProtocolError("extractor output must be an object")
    _exact_keys(value, {"prompt_version", "stage_id", "claims"})
    if value["prompt_version"] != PROMPT_VERSION or value["stage_id"] != stage_id:
        raise ProtocolError("extractor changed prompt_version or stage_id")
    claims = value["claims"]
    if not isinstance(claims, list):
        raise ProtocolError("claims must be an array")
    seen: set[str] = set()
    for claim in claims:
        if not isinstance(claim, dict):
            raise ProtocolError("claim must be an object")
        _exact_keys(claim, {"claim_id", "text", "claim_type", "cited_document_ids"})
        cid = claim["claim_id"]
        if not isinstance(cid, str) or not cid or cid in seen:
            raise ProtocolError("claim_id must be a unique non-empty string within its stage")
        if not isinstance(claim["text"], str) or not claim["text"].strip():
            raise ProtocolError("claim text must be non-empty")
        if claim["claim_type"] not in ("numeric", "citation", "other"):
            raise ProtocolError("claim_type must be numeric, citation, or other")
        cited = claim["cited_document_ids"]
        if not isinstance(cited, list) or any(item not in document_ids for item in cited) or len(cited) != len(set(cited)):
            raise ProtocolError("cited_document_ids contains duplicate or unknown IDs")
        seen.add(cid)
    return claims


def _line_span(text: str, start: int, end: int) -> str:
    lines = text.splitlines()
    if start < 1 or end < start or end > len(lines):
        raise ProtocolError("span line range is outside its document")
    return "\n".join(lines[start - 1:end])


def validate_verdict(value: Any, packet: dict[str, Any]) -> dict[str, Any]:
    if not isinstance(value, dict):
        raise ProtocolError("judge output must be an object")
    required = {
        "prompt_version", "claim_id", "verdict", "cited_document_ids",
        "supporting_document_ids", "numeric_condition_exact", "spans", "rationale",
    }
    _exact_keys(value, required)
    if value["prompt_version"] != PROMPT_VERSION or value["claim_id"] != packet["claim_id"]:
        raise ProtocolError("judge changed prompt_version or claim_id")
    if value["verdict"] not in ("supported", "contradicted", "insufficient"):
        raise ProtocolError("invalid verdict")
    evidence = {item["document_id"]: item["text"] for item in packet["documents"]}
    expected_citations = packet["cited_document_ids"]
    cited = value["cited_document_ids"]
    supporting = value["supporting_document_ids"]
    for name, ids in (("cited_document_ids", cited), ("supporting_document_ids", supporting)):
        if not isinstance(ids, list) or len(ids) != len(set(ids)) or any(item not in evidence for item in ids):
            raise ProtocolError(f"{name} contains duplicate or unknown document IDs")
    if cited != expected_citations:
        raise ProtocolError("judge must preserve cited_document_ids from the claim")
    exact = value["numeric_condition_exact"]
    if exact is not None and not isinstance(exact, bool):
        raise ProtocolError("numeric_condition_exact must be boolean or null")
    if packet["claim_type"] == "numeric" and exact is None:
        raise ProtocolError("numeric claims require numeric_condition_exact")
    if packet["claim_type"] != "numeric" and exact is not None:
        raise ProtocolError("non-numeric claims require numeric_condition_exact=null")
    spans = value["spans"]
    if not isinstance(spans, list):
        raise ProtocolError("spans must be an array")
    span_documents: set[str] = set()
    for span in spans:
        if not isinstance(span, dict):
            raise ProtocolError("span must be an object")
        _exact_keys(span, {"document_id", "start_line", "end_line", "quote"})
        doc = span["document_id"]
        start, end, quote = span["start_line"], span["end_line"], span["quote"]
        if doc not in evidence or not isinstance(start, int) or isinstance(start, bool) or not isinstance(end, int) or isinstance(end, bool):
            raise ProtocolError("span has invalid document or line values")
        if not isinstance(quote, str) or quote != _line_span(evidence[doc], start, end):
            raise ProtocolError("span quote must exactly equal the frozen evidence lines")
        span_documents.add(doc)
    if value["verdict"] in ("supported", "contradicted") and (not spans or not supporting):
        raise ProtocolError("supported/contradicted verdicts require evidence spans and supporting documents")
    if not span_documents.issubset(set(supporting)) or not set(supporting).issubset(span_documents):
        raise ProtocolError("supporting_document_ids must exactly match documents represented by spans")
    if not isinstance(value["rationale"], str) or not value["rationale"].strip():
        raise ProtocolError("rationale must be non-empty")
    return value


def parse_json(content: str) -> Any:
    try:
        return json.loads(content.strip())
    except json.JSONDecodeError as error:
        raise ProtocolError(f"response is not exactly one JSON value: {error}") from error


def http_transport(endpoint: str, headers: dict[str, str], body: dict[str, Any]) -> dict[str, Any]:
    request = urllib.request.Request(endpoint, json.dumps(body).encode(), headers, method="POST")
    try:
        with urllib.request.urlopen(request, timeout=120) as response:
            payload = response.read().decode()
    except urllib.error.HTTPError as error:
        detail = error.read().decode(errors="replace")[:2000]
        if error.code in (429, 500, 502, 503, 504):
            raw = error.headers.get("Retry-After") if error.headers else None
            try:
                retry_after = float(raw) if raw is not None else None
            except ValueError:
                retry_after = None
            raise TransientProviderError(error.code, f"provider HTTP {error.code}: {detail}", retry_after) from error
        raise RuntimeError(f"provider HTTP {error.code}: {detail}") from error
    except urllib.error.URLError as error:
        raise RuntimeError(f"provider request failed: {error.reason}") from error
    value = json.loads(payload)
    if not isinstance(value, dict):
        raise RuntimeError("provider response must be an object")
    return value


def _content(response: dict[str, Any]) -> str:
    try:
        value = response["choices"][0]["message"]["content"]
    except (KeyError, IndexError, TypeError) as error:
        raise ProtocolError("response lacks choices[0].message.content") from error
    if not isinstance(value, str):
        raise ProtocolError("response content must be a string")
    return value


def _usage(response: dict[str, Any]) -> dict[str, Any]:
    value = response.get("usage", {})
    return value if isinstance(value, dict) else {}


def load_provider(path: str | Path) -> Provider:
    raw = json.loads(Path(path).read_text(encoding="utf-8"))
    if not isinstance(raw, dict):
        raise ValueError("provider config must be an object")
    allowed = {
        "endpoint", "model", "extractor_model", "judge_a_model", "judge_b_model",
        "adjudicator_model", "api_key_env", "max_tokens", "repair_max_tokens",
        "transport_retries", "retry_backoff_seconds", "request_interval_seconds",
    }
    if set(raw) - allowed:
        raise ValueError(f"unknown provider fields: {sorted(set(raw) - allowed)}")
    endpoint = raw.get("endpoint")
    model = raw.get("model")
    models = [raw.get("extractor_model", model), raw.get("judge_a_model", model), raw.get("judge_b_model", model)]
    key_env = raw.get("api_key_env", "ARTIFACTTRACE_API_KEY")
    if not isinstance(endpoint, str) or any(not isinstance(item, str) or not item for item in models) or not isinstance(key_env, str):
        raise ValueError("endpoint, models, and api_key_env are required strings")
    parsed = urlparse(endpoint)
    if parsed.scheme not in ("http", "https") or not parsed.netloc or parsed.username or parsed.password:
        raise ValueError("endpoint must be HTTP(S) without embedded credentials")
    adjudicator = raw.get("adjudicator_model")
    if adjudicator is not None and (not isinstance(adjudicator, str) or not adjudicator):
        raise ValueError("adjudicator_model must be a non-empty string")
    max_tokens, repair_tokens = raw.get("max_tokens"), raw.get("repair_max_tokens")
    retries = raw.get("transport_retries", 2)
    backoff, interval = raw.get("retry_backoff_seconds", 2.0), raw.get("request_interval_seconds", 0.0)
    if any(item is not None and (not isinstance(item, int) or isinstance(item, bool) or item <= 0) for item in (max_tokens, repair_tokens)):
        raise ValueError("token limits must be positive integers")
    if not isinstance(retries, int) or isinstance(retries, bool) or retries < 0:
        raise ValueError("transport_retries must be non-negative")
    if any(not isinstance(item, (int, float)) or isinstance(item, bool) or item < 0 for item in (backoff, interval)):
        raise ValueError("retry and pacing times must be non-negative")
    return Provider(endpoint, models[0], models[1], models[2], adjudicator, key_env, max_tokens, repair_tokens, retries, float(backoff), float(interval))


class Runner:
    def __init__(self, provider: Provider, prompt: str, transport: Transport, api_key: str | None) -> None:
        self.provider, self.prompt, self.transport, self.api_key = provider, prompt, transport, api_key
        self.requests: list[dict[str, Any]] = []
        self.ledger: list[dict[str, Any]] = []
        self.last_request_at: float | None = None

    def _body(self, model: str, messages: list[dict[str, str]], repair: bool) -> dict[str, Any]:
        body: dict[str, Any] = {"model": model, "messages": messages, "stream": False}
        limit = self.provider.repair_max_tokens if repair and self.provider.repair_max_tokens else self.provider.max_tokens
        if limit is not None:
            body["max_tokens"] = limit
        return body

    def _call(self, opaque_id: str, phase: str, model: str, messages: list[dict[str, str]], repair: bool) -> dict[str, Any]:
        if self.api_key is None:
            raise RuntimeError("API key unavailable")
        body = self._body(model, messages, repair)
        for attempt in range(self.provider.transport_retries + 1):
            if self.last_request_at is not None:
                wait = self.provider.request_interval_seconds - (time.monotonic() - self.last_request_at)
                if wait > 0:
                    time.sleep(wait)
            self.last_request_at = time.monotonic()
            audit = {"opaque_id": opaque_id, "phase": phase, "repair": repair, "transport_attempt": attempt + 1, "endpoint": self.provider.endpoint, "request": body}
            self.requests.append(audit)
            try:
                response = self.transport(self.provider.endpoint, {"Authorization": f"Bearer {self.api_key}", "Content-Type": "application/json"}, body)
            except TransientProviderError as error:
                audit["transport_status"] = error.status
                self.ledger.append({"opaque_id": opaque_id, "phase": phase, "model": model, "repair": repair, "transport_attempt": attempt + 1, "transport_status": error.status, "usage": {}})
                if attempt == self.provider.transport_retries:
                    raise
                delay = error.retry_after if error.retry_after is not None else self.provider.retry_backoff_seconds
                if delay:
                    time.sleep(delay)
                continue
            audit["transport_status"] = 200
            self.ledger.append({"opaque_id": opaque_id, "phase": phase, "model": model, "repair": repair, "transport_attempt": attempt + 1, "transport_status": 200, "usage": _usage(response)})
            return response
        raise AssertionError("bounded retry loop exited")

    def structured(self, opaque_id: str, phase: str, model: str, payload: dict[str, Any], validator: Callable[[Any], Any]) -> Any:
        user = json.dumps(blind(payload), sort_keys=True, ensure_ascii=False)
        messages = [{"role": "system", "content": self.prompt}, {"role": "user", "content": f"PHASE={phase}\nINPUT={user}"}]
        error = ""
        response: dict[str, Any] | None = None
        for attempt in range(FORMAT_ATTEMPTS):
            try:
                response = self._call(opaque_id, phase, model, messages, attempt > 0)
                return validator(parse_json(_content(response)))
            except ProtocolError as failure:
                error = str(failure)
                if attempt == 0:
                    prior = ""
                    if response is not None:
                        try:
                            prior = _content(response)
                        except ProtocolError:
                            pass
                    messages += [{"role": "assistant", "content": prior}, {"role": "user", "content": "Return exactly one corrected JSON object. No Markdown. Protocol error: " + error}]
        raise ProtocolError(error)


def _decision(value: dict[str, Any]) -> tuple[Any, ...]:
    return (value["verdict"], tuple(value["supporting_document_ids"]), value["numeric_condition_exact"])


def _write_jsonl(path: Path, records: Iterable[dict[str, Any]], secrets: Iterable[str]) -> None:
    with path.open("w", encoding="utf-8") as handle:
        for record in records:
            text = json.dumps(record, sort_keys=True, ensure_ascii=False)
            for secret in secrets:
                if secret:
                    text = text.replace(secret, "[REDACTED]")
            handle.write(text + "\n")


def run(data: dict[str, Any], provider: Provider, prompt: str, output: str | Path, *, dry_run: bool = False,
        use_adjudicator: bool = False, transport: Transport = http_transport) -> dict[str, int]:
    validate_input(data)
    destination = Path(output)
    if destination.exists():
        raise FileExistsError(f"output directory already exists: {destination}")
    key = os.environ.get(provider.api_key_env)
    if not dry_run and not key:
        raise ValueError(f"API key environment variable is unset: {provider.api_key_env}")
    destination.mkdir(parents=True)
    runner = Runner(provider, prompt, transport, key)
    outputs: dict[str, list[dict[str, Any]]] = {name: [] for name in OUTPUT_FILES}
    documents = [{key: value for key, value in blind(doc).items() if key in ("document_id", "title", "text", "sha256")} for doc in data["documents"]]
    doc_ids = {doc["document_id"] for doc in documents}
    claims: list[dict[str, Any]] = []

    for stage in data["stages"]:
        stage_id = stage["stage_id"]
        opaque = _id("stage", stage_id)
        payload = {"task": "extract_atomic_claims", "prompt_version": PROMPT_VERSION, "stage_id": stage_id, "stage_output": stage["output"], "valid_document_ids": sorted(doc_ids)}
        if dry_run:
            messages = [{"role": "system", "content": prompt}, {"role": "user", "content": "PHASE=extract\nINPUT=" + json.dumps(payload, sort_keys=True, ensure_ascii=False)}]
            runner.requests.append({"opaque_id": opaque, "phase": "extract", "repair": False, "endpoint": provider.endpoint, "request": runner._body(provider.extractor_model, messages, False)})
            continue
        try:
            extracted = runner.structured(opaque, "extract", provider.extractor_model, payload, lambda value, sid=stage_id: validate_claims(value, sid, doc_ids))
            for claim in extracted:
                claim = {**claim, "stage_id": stage_id}
                claims.append(claim)
                outputs["claims.jsonl"].append(claim)
        except Exception as error:
            outputs["errors.jsonl"].append({"opaque_id": opaque, "phase": "extract", "error": str(error)})

    sampled = set(data.get("audit_other_claim_ids", []))
    known = {claim["claim_id"] for claim in claims}
    missing = sampled - known
    if missing and not dry_run:
        raise ProtocolError(f"sampled other claim IDs were not extracted: {sorted(missing)}")
    selected = [claim for claim in claims if claim["claim_type"] in ("numeric", "citation") or claim["claim_id"] in sampled]
    for claim in selected:
        opaque = _id("claim", claim["stage_id"], claim["claim_id"])
        packet = {"task": "judge_claim", "prompt_version": PROMPT_VERSION, **claim, "documents": documents}
        validator = lambda value, packet=packet: validate_verdict(value, packet)
        results: list[dict[str, Any] | None] = []
        for label, model in (("a", provider.judge_a_model), ("b", provider.judge_b_model)):
            try:
                result = runner.structured(opaque, f"judge-{label}", model, packet, validator)
                results.append(result)
                outputs[f"judge-{label}.jsonl"].append(result)
            except Exception as error:
                results.append(None)
                outputs["errors.jsonl"].append({"opaque_id": opaque, "phase": f"judge-{label}", "error": str(error)})
        a, b = results
        if a is None or b is None:
            continue
        if _decision(a) == _decision(b):
            outputs["adjudicated.jsonl"].append({**a, "adjudication": "judge_agreement"})
            continue
        outputs["disagreements.jsonl"].append({"opaque_id": opaque, "judge_a": a, "judge_b": b})
        if use_adjudicator:
            if provider.adjudicator_model is None:
                outputs["errors.jsonl"].append({"opaque_id": opaque, "phase": "judge-c", "error": "adjudicator model is not configured"})
                continue
            adjudication_packet = {**packet, "judge_a": a, "judge_b": b, "task": "independent_adjudication"}
            try:
                result = runner.structured(opaque, "judge-c", provider.adjudicator_model, adjudication_packet, validator)
                outputs["adjudicated.jsonl"].append({**result, "adjudication": "third_judge"})
            except Exception as error:
                outputs["errors.jsonl"].append({"opaque_id": opaque, "phase": "judge-c", "error": str(error)})

    outputs["requests.jsonl"] = runner.requests
    outputs["token-ledger.jsonl"] = runner.ledger
    secrets = [key or ""]
    for filename, records in outputs.items():
        _write_jsonl(destination / filename, records, secrets)
    return {filename: len(records) for filename, records in outputs.items()}


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("input", help="judge input JSON")
    parser.add_argument("--provider-config", required=True)
    parser.add_argument("--prompt", default=str(Path(__file__).with_name("prompts") / "judge-v1.md"))
    parser.add_argument("--output", required=True)
    parser.add_argument("--dry-run", action="store_true")
    parser.add_argument("--adjudicate", action="store_true")
    args = parser.parse_args(argv)
    try:
        data = json.loads(Path(args.input).read_text(encoding="utf-8"))
        counts = run(data, load_provider(args.provider_config), Path(args.prompt).read_text(encoding="utf-8"), args.output, dry_run=args.dry_run, use_adjudicator=args.adjudicate)
    except (OSError, ValueError, json.JSONDecodeError) as error:
        parser.error(str(error))
    json.dump(counts, sys.stdout, sort_keys=True)
    sys.stdout.write("\n")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
