#!/usr/bin/env python3
"""paper-graph skill: thin wrapper over the Paper-Searcher agentic chat API.

Usage:
    python search.py --message "找 3D Gaussian Splatting 的论文"
    python search.py --session-id <uuid> --message "我要实时、单 GPU 的"

Environment:
    PAPER_GRAPH_API_KEY   required. Bearer token / body api_key (same value).
    PAPER_GRAPH_BASE_URL  optional. Default: http://8.130.70.72:443/paper-search

Output:
    Compact JSON on stdout with keys: session_id, is_complete, response,
    search_complete, papers (only when is_complete=true).
    Exits non-zero on HTTP/network error or missing API key.
"""
from __future__ import annotations

import argparse
import json
import os
import sys
import urllib.error
import urllib.request

DEFAULT_BASE_URL = "http://8.130.70.72:443/paper-search"
REQUEST_TIMEOUT = 300  # seconds; LLM calls can be slow


def main() -> int:
    parser = argparse.ArgumentParser(description="Query the paper-graph agent.")
    parser.add_argument("--message", required=True, help="User message for this turn.")
    parser.add_argument(
        "--session-id",
        default=None,
        help="Session UUID from a previous response; omit to start a new session.",
    )
    parser.add_argument(
        "--base-url",
        default=os.environ.get("PAPER_GRAPH_BASE_URL", DEFAULT_BASE_URL),
        help="Override the API base URL (or set PAPER_GRAPH_BASE_URL).",
    )
    args = parser.parse_args()

    api_key = os.environ.get("PAPER_GRAPH_API_KEY")
    if not api_key:
        print(
            "error: PAPER_GRAPH_API_KEY is not set. Export it or add it to .env "
            "before calling this skill.",
            file=sys.stderr,
        )
        return 2

    payload: dict = {
        "agent_type": "paper-search",
        "api_key": api_key,
        "message": args.message,
    }
    if args.session_id:
        payload["session_id"] = args.session_id

    req = urllib.request.Request(
        url=args.base_url.rstrip("/") + "/api/chat",
        data=json.dumps(payload).encode("utf-8"),
        method="POST",
        headers={
            "Authorization": f"Bearer {api_key}",
            "Content-Type": "application/json",
        },
    )

    try:
        with urllib.request.urlopen(req, timeout=REQUEST_TIMEOUT) as resp:
            raw = resp.read().decode("utf-8")
    except urllib.error.HTTPError as exc:
        body = exc.read().decode("utf-8", errors="replace")
        print(f"error: HTTP {exc.code}: {body}", file=sys.stderr)
        return 3
    except urllib.error.URLError as exc:
        print(f"error: network: {exc.reason}", file=sys.stderr)
        return 4

    try:
        data = json.loads(raw)
    except json.JSONDecodeError:
        print(f"error: non-JSON response: {raw[:500]}", file=sys.stderr)
        return 5

    if not data.get("success", False):
        print(f"error: api returned success=false: {raw[:500]}", file=sys.stderr)
        return 6

    agent_state = data.get("agent_state", {}) or {}
    is_complete = bool(agent_state.get("is_complete"))

    summary: dict = {
        "session_id": data.get("session_id"),
        "is_complete": is_complete,
        "search_complete": bool(agent_state.get("search_complete")),
        "response": data.get("response", ""),
    }
    if is_complete:
        result = agent_state.get("result") or {}
        summary["papers_count"] = result.get("papers_count", 0)
        summary["papers"] = result.get("papers", [])

    json.dump(summary, sys.stdout, ensure_ascii=False, indent=2)
    sys.stdout.write("\n")
    return 0


if __name__ == "__main__":
    sys.exit(main())
