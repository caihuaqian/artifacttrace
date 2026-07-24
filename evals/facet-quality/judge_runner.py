#!/usr/bin/env python3
"""Run two independent facet-quality judges and optional adjudication."""

from __future__ import annotations

import argparse
import json
import os
import sys
import time
import urllib.error
import urllib.request
from dataclasses import dataclass
from pathlib import Path
from typing import Any, Callable
from urllib.parse import urlparse

from validate_cases import read_jsonl, validate_judge

PROMPT_VERSION = "judge-v2"
OUTPUTS = (
    "judge-a.jsonl",
    "judge-b.jsonl",
    "adjudicated.jsonl",
    "disagreements.jsonl",
    "errors.jsonl",
    "token_usage.jsonl",
)


class ProtocolError(Exception):
    """A provider response did not satisfy the judge protocol."""


class TransientProviderError(RuntimeError):
    """A provider failure eligible for bounded transport retry."""

    def __init__(self, status: int, message: str, retry_after: float | None = None) -> None:
        super().__init__(message)
        self.status = status
        self.retry_after = retry_after


@dataclass(frozen=True)
class Provider:
    endpoint: str
    model_a: str
    model_b: str
    model_c: str | None
    api_key_env: str
    temperature: float | None = None
    max_tokens: int | None = None
    reasoning_effort: str | None = None
    repair_max_tokens: int | None = None
    transport_retries: int = 2
    retry_backoff_seconds: float = 2.0
    request_interval_seconds: float = 0.0


Transport = Callable[[str, dict[str, str], dict[str, Any]], dict[str, Any]]


def http_transport(endpoint: str, headers: dict[str, str], body: dict[str, Any]) -> dict[str, Any]:
    request = urllib.request.Request(
        endpoint,
        data=json.dumps(body, ensure_ascii=False).encode("utf-8"),
        headers=headers,
        method="POST",
    )
    try:
        with urllib.request.urlopen(request, timeout=120) as response:
            payload = response.read().decode("utf-8")
    except urllib.error.HTTPError as error:
        detail = error.read().decode("utf-8", errors="replace")[:2000]
        message = f"provider HTTP {error.code}: {detail}"
        if error.code in (429, 500, 502, 503, 504):
            value = error.headers.get("Retry-After") if error.headers else None
            try:
                retry_after = float(value) if value is not None else None
            except ValueError:
                retry_after = None
            raise TransientProviderError(error.code, message, retry_after) from error
        raise RuntimeError(message) from error
    except urllib.error.URLError as error:
        raise RuntimeError(f"provider request failed: {error.reason}") from error
    value = json.loads(payload)
    if not isinstance(value, dict):
        raise RuntimeError("provider response must be a JSON object")
    return value


def load_provider(path: str | Path, api_key_env: str | None = None) -> Provider:
    with Path(path).open(encoding="utf-8") as handle:
        raw = json.load(handle)
    if not isinstance(raw, dict):
        raise ValueError("provider config must be a JSON object")
    allowed = {
        "endpoint", "model", "judge_a_model", "judge_b_model", "adjudicator_model", "api_key_env",
        "temperature", "max_tokens", "reasoning_effort", "repair_max_tokens", "transport_retries",
        "retry_backoff_seconds", "request_interval_seconds",
    }
    extra = set(raw) - allowed
    if extra:
        raise ValueError(f"unknown provider config fields: {', '.join(sorted(extra))}")
    endpoint = raw.get("endpoint")
    model = raw.get("model")
    model_a = raw.get("judge_a_model", model)
    model_b = raw.get("judge_b_model", model)
    key_env = api_key_env or raw.get("api_key_env")
    if not all(isinstance(item, str) and item.strip() for item in (endpoint, model_a, model_b, key_env)):
        raise ValueError("endpoint, judge models, and api_key_env must be non-empty strings")
    parsed = urlparse(endpoint)
    if parsed.scheme not in ("http", "https") or not parsed.netloc or parsed.username or parsed.password:
        raise ValueError("endpoint must be an HTTP(S) URL without embedded credentials")
    model_c = raw.get("adjudicator_model")
    if model_c is not None and (not isinstance(model_c, str) or not model_c.strip()):
        raise ValueError("adjudicator_model must be a non-empty string")
    temperature = raw.get("temperature")
    max_tokens = raw.get("max_tokens")
    reasoning_effort = raw.get("reasoning_effort")
    if temperature is not None and (not isinstance(temperature, (int, float)) or isinstance(temperature, bool)):
        raise ValueError("temperature must be numeric or null")
    if max_tokens is not None and (not isinstance(max_tokens, int) or isinstance(max_tokens, bool) or max_tokens <= 0):
        raise ValueError("max_tokens must be a positive integer")
    if reasoning_effort is not None and (not isinstance(reasoning_effort, str) or not reasoning_effort.strip()):
        raise ValueError("reasoning_effort must be a non-empty string or null")
    repair_max_tokens = raw.get("repair_max_tokens")
    transport_retries = raw.get("transport_retries", 2)
    retry_backoff_seconds = raw.get("retry_backoff_seconds", 2.0)
    request_interval_seconds = raw.get("request_interval_seconds", 0.0)
    for name, value in (("repair_max_tokens", repair_max_tokens),):
        if value is not None and (not isinstance(value, int) or isinstance(value, bool) or value <= 0):
            raise ValueError(f"{name} must be a positive integer or null")
    if not isinstance(transport_retries, int) or isinstance(transport_retries, bool) or transport_retries < 0:
        raise ValueError("transport_retries must be a non-negative integer")
    for name, value in (("retry_backoff_seconds", retry_backoff_seconds), ("request_interval_seconds", request_interval_seconds)):
        if not isinstance(value, (int, float)) or isinstance(value, bool) or value < 0:
            raise ValueError(f"{name} must be a non-negative number")
    normalized_temperature = float(temperature) if temperature is not None else None
    return Provider(
        endpoint, model_a, model_b, model_c, key_env, normalized_temperature, max_tokens, reasoning_effort,
        repair_max_tokens, transport_retries, float(retry_backoff_seconds), float(request_interval_seconds),
    )


def _request(model: str, messages: list[dict[str, str]], provider: Provider, repair: bool = False) -> dict[str, Any]:
    body: dict[str, Any] = {
        "model": model,
        "messages": messages,
        "stream": False,
    }
    if provider.temperature is not None:
        body["temperature"] = provider.temperature
    max_tokens = provider.repair_max_tokens if repair and provider.repair_max_tokens is not None else provider.max_tokens
    if max_tokens is not None:
        body["max_tokens"] = max_tokens
    if provider.reasoning_effort is not None:
        body["reasoning"] = {"effort": provider.reasoning_effort}
    return body


def _content(response: dict[str, Any]) -> str:
    try:
        content = response["choices"][0]["message"]["content"]
    except (KeyError, IndexError, TypeError) as error:
        raise ProtocolError("response lacks choices[0].message.content") from error
    if not isinstance(content, str):
        raise ProtocolError("response content must be a string")
    return content


def parse_judge(content: str, case: dict[str, Any]) -> dict[str, Any]:
    try:
        value = json.loads(content.strip())
    except json.JSONDecodeError as error:
        raise ProtocolError(f"content is not exactly one JSON value: {error}") from error
    if not isinstance(value, dict):
        raise ProtocolError("judge output must be a JSON object")
    if value.get("prompt_version") != PROMPT_VERSION:
        raise ProtocolError(f"prompt_version must be {PROMPT_VERSION}")
    failures = validate_judge(value, 1)
    if failures:
        raise ProtocolError(json.dumps(failures, sort_keys=True, ensure_ascii=False))
    if value["case_id"] != case.get("case_id") or value["run_id"] != case.get("run_id"):
        raise ProtocolError("judge output changed case_id or run_id")
    return value


def _usage(response: dict[str, Any]) -> dict[str, Any]:
    usage = response.get("usage", {})
    return usage if isinstance(usage, dict) else {}


def _repair_message(error: str) -> str:
    return (
        "Your previous answer failed the output protocol. Return exactly one corrected JSON object, "
        "with no Markdown or extra text. Preserve the input case_id and run_id. Protocol error: " + error
    )


class Runner:
    def __init__(
        self,
        provider: Provider,
        prompt: str,
        transport: Transport = http_transport,
        api_key: str | None = None,
    ) -> None:
        self.provider = provider
        self.prompt = prompt
        self.transport = transport
        self.api_key = api_key
        self.requests: list[dict[str, Any]] = []
        self.usage: list[dict[str, Any]] = []
        self.last_request_at: float | None = None

    def _pace(self) -> None:
        if self.last_request_at is not None:
            remaining = self.provider.request_interval_seconds - (time.monotonic() - self.last_request_at)
            if remaining > 0:
                time.sleep(remaining)
        self.last_request_at = time.monotonic()

    def _call(self, case: dict[str, Any], judge: str, model: str, messages: list[dict[str, str]], repair: bool) -> dict[str, Any]:
        body = _request(model, messages, self.provider, repair)
        if self.api_key is None:
            raise RuntimeError("API key is unavailable")
        for attempt in range(self.provider.transport_retries + 1):
            self._pace()
            audit = {
                "case_id": case["case_id"], "run_id": case["run_id"], "judge": judge,
                "repair": repair, "transport_attempt": attempt + 1,
                "endpoint": self.provider.endpoint, "request": body,
            }
            self.requests.append(audit)
            try:
                response = self.transport(
                    self.provider.endpoint,
                    {"Authorization": f"Bearer {self.api_key}", "Content-Type": "application/json"},
                    body,
                )
            except TransientProviderError as error:
                audit["transport_status"] = error.status
                audit["transient_error"] = str(error)
                self.usage.append({
                    "case_id": case["case_id"], "run_id": case["run_id"], "judge": judge,
                    "model": model, "repair": repair, "transport_attempt": attempt + 1,
                    "transport_status": error.status, "usage": {},
                })
                if attempt >= self.provider.transport_retries:
                    raise
                delay = error.retry_after if error.retry_after is not None else self.provider.retry_backoff_seconds
                if delay > 0:
                    time.sleep(delay)
                continue
            except Exception as error:
                audit["transport_status"] = getattr(error, "status", None)
                audit["transport_error"] = str(error)
                self.usage.append({
                    "case_id": case["case_id"], "run_id": case["run_id"], "judge": judge,
                    "model": model, "repair": repair, "transport_attempt": attempt + 1,
                    "transport_status": getattr(error, "status", None), "usage": {},
                })
                raise
            audit["transport_status"] = 200
            self.usage.append({
                "case_id": case["case_id"], "run_id": case["run_id"], "judge": judge,
                "model": model, "repair": repair, "transport_attempt": attempt + 1,
                "transport_status": 200, "usage": _usage(response),
            })
            return response
        raise AssertionError("bounded transport loop exited unexpectedly")

    def judge(self, case: dict[str, Any], judge: str, model: str, extra: str | None = None) -> tuple[dict[str, Any] | None, dict[str, Any] | None]:
        case_text = json.dumps(case, sort_keys=True, ensure_ascii=False)
        user = "Evaluate this blinded case:\n" + case_text
        if extra:
            user += "\n\n" + extra
        messages = [{"role": "system", "content": self.prompt}, {"role": "user", "content": user}]
        last_error = ""
        for attempt in range(2):
            try:
                response = self._call(case, judge, model, messages, attempt == 1)
                return parse_judge(_content(response), case), None
            except (ProtocolError, json.JSONDecodeError) as error:
                last_error = str(error)
                if attempt == 0:
                    messages = messages + [
                        {"role": "assistant", "content": _safe_content(locals().get("response"))},
                        {"role": "user", "content": _repair_message(last_error)},
                    ]
                    continue
            except Exception as error:  # Transport failure is recorded, not semantically retried.
                return None, {"case_id": case["case_id"], "run_id": case["run_id"], "judge": judge, "stage": "transport", "error": str(error)}
        return None, {
            "case_id": case["case_id"], "run_id": case["run_id"], "judge": judge,
            "stage": "format", "attempts": 2, "repair_attempted": True, "error": last_error,
        }


def _safe_content(response: Any) -> str:
    if not isinstance(response, dict):
        return ""
    try:
        value = response["choices"][0]["message"]["content"]
        return value if isinstance(value, str) else ""
    except (KeyError, IndexError, TypeError):
        return ""


def same_decision(a: dict[str, Any], b: dict[str, Any]) -> bool:
    return a["hard_gates"] == b["hard_gates"] and a["quality"] == b["quality"]


def _write(path: Path, records: list[dict[str, Any]], secrets: list[str]) -> None:
    with path.open("w", encoding="utf-8") as handle:
        for record in records:
            text = json.dumps(record, sort_keys=True, ensure_ascii=False)
            for secret in secrets:
                if secret:
                    text = text.replace(secret, "[REDACTED]")
            handle.write(text + "\n")


def run(
    cases: list[dict[str, Any]], provider: Provider, prompt: str, output: str | Path,
    *, dry_run: bool = False, use_adjudicator: bool = False,
    transport: Transport = http_transport, api_key: str | None = None,
) -> dict[str, int]:
    destination = Path(output)
    if destination.exists():
        raise FileExistsError(f"output directory already exists: {destination}")
    key = api_key if api_key is not None else os.environ.get(provider.api_key_env)
    if not dry_run and not key:
        raise ValueError(f"API key environment variable is unset: {provider.api_key_env}")
    destination.mkdir(parents=True)
    runner = Runner(provider, prompt, transport, key)
    outputs: dict[str, list[dict[str, Any]]] = {name: [] for name in OUTPUTS}

    if dry_run:
        for case in cases:
            for judge, model in (("a", provider.model_a), ("b", provider.model_b)):
                runner.requests.append({
                    "case_id": case["case_id"], "run_id": case["run_id"], "judge": judge,
                    "repair": False, "endpoint": provider.endpoint,
                    "request": _request(model, [
                        {"role": "system", "content": prompt},
                        {"role": "user", "content": "Evaluate this blinded case:\n" + json.dumps(case, sort_keys=True, ensure_ascii=False)},
                    ], provider),
                })
    else:
        for case in cases:
            a, error_a = runner.judge(case, "a", provider.model_a)
            b, error_b = runner.judge(case, "b", provider.model_b)
            if a is not None:
                outputs["judge-a.jsonl"].append(a)
            if b is not None:
                outputs["judge-b.jsonl"].append(b)
            outputs["errors.jsonl"].extend(item for item in (error_a, error_b) if item is not None)
            if a is None or b is None:
                continue
            if same_decision(a, b):
                outputs["adjudicated.jsonl"].append({**a, "adjudication": "judge_agreement"})
                continue
            outputs["disagreements.jsonl"].append({
                "case_id": case["case_id"], "run_id": case["run_id"], "judge_a": a, "judge_b": b,
            })
            if use_adjudicator:
                if not provider.model_c:
                    outputs["errors.jsonl"].append({
                        "case_id": case["case_id"], "run_id": case["run_id"], "judge": "c",
                        "stage": "configuration", "error": "adjudicator requested but adjudicator_model is not configured",
                    })
                    continue
                extra = (
                    "Judges A and B disagreed. Independently adjudicate their hard_gates and quality using the case evidence. "
                    "Return the normal judge-v2 object.\nJudge A:\n" + json.dumps(a, ensure_ascii=False) +
                    "\nJudge B:\n" + json.dumps(b, ensure_ascii=False)
                )
                c, error_c = runner.judge(case, "c", provider.model_c, extra)
                if c is not None:
                    outputs["adjudicated.jsonl"].append({**c, "adjudication": "third_judge"})
                if error_c is not None:
                    outputs["errors.jsonl"].append(error_c)

    outputs["token_usage.jsonl"] = runner.usage
    secrets = [key or ""]
    for name, records in outputs.items():
        _write(destination / name, records, secrets)
    _write(destination / "requests.jsonl", runner.requests, secrets)
    return {name: len(records) for name, records in outputs.items()}


def _select(records: list[dict[str, Any]], case_ids: list[str], limit: int | None) -> list[dict[str, Any]]:
    if case_ids:
        wanted = set(case_ids)
        selected = [record for record in records if record.get("case_id") in wanted]
        missing = wanted - {record.get("case_id") for record in selected}
        if missing:
            raise ValueError(f"case IDs not found: {', '.join(sorted(missing))}")
    else:
        selected = records
    return selected[:limit] if limit is not None else selected


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("cases", help="blinded cases.jsonl")
    parser.add_argument("--prompt", default=str(Path(__file__).with_name("prompts") / "judge-v2.md"))
    parser.add_argument("--provider-config", required=True, help="JSON config containing endpoint/models and API-key env name")
    parser.add_argument("--output", required=True, help="new, independent output directory")
    parser.add_argument("--api-key-env", help="override the config's API-key environment variable name")
    parser.add_argument("--dry-run", action="store_true", help="write requests without sending them")
    parser.add_argument("--limit", type=int)
    parser.add_argument("--case-id", action="append", default=[])
    parser.add_argument("--adjudicate", action="store_true", help="use configured third judge on disagreements")
    args = parser.parse_args(argv)
    if args.limit is not None and args.limit < 0:
        parser.error("--limit must be non-negative")
    records, failures = read_jsonl(args.cases)
    if failures:
        parser.error("input is not valid JSONL: " + json.dumps(failures, ensure_ascii=False))
    try:
        selected = _select(records, args.case_id, args.limit)
        provider = load_provider(args.provider_config, args.api_key_env)
        prompt = Path(args.prompt).read_text(encoding="utf-8")
        counts = run(selected, provider, prompt, args.output, dry_run=args.dry_run, use_adjudicator=args.adjudicate)
    except (OSError, ValueError, json.JSONDecodeError) as error:
        parser.error(str(error))
    json.dump({"cases": len(selected), "dry_run": args.dry_run, "outputs": counts}, sys.stdout, sort_keys=True)
    sys.stdout.write("\n")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
