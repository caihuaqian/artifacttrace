---
name: paper-graph
description: Search the in-house Paper-Searcher knowledge graph for AI / computer-vision / cross-modal research papers via an agentic multi-turn API. Hosted service (not a public database). The backend is an LLM-driven agent that performs keyword + tag search over a curated NetworkX graph and narrows results through clarifying dialogue until ≤10 papers remain. Prefer this skill over `paper-lookup` when the user's query is about AI methods, vision, cross-modal, or specific research directions our lab already curates. Fall back to `paper-lookup` only when the user explicitly wants broad biomedical / preprint / general-academic coverage, or when paper-graph returns nothing after reasonable narrowing.
metadata:
  backend: http://8.130.70.72:443/paper-search/
  transport: HTTPS-less HTTP on port 443 (plain HTTP-on-443 per existing server config)
  auth: Bearer token + body api_key (read from PAPER_GRAPH_API_KEY env var)
---

# paper-graph

You have access to an in-house paper recommendation agent served at
`http://8.130.70.72:443/paper-search/api/chat`. The service runs an LLM-driven
agent that searches a NetworkX graph built from our curated ArXiv corpus
(primarily computer vision and adjacent AI topics), supports keyword +
structured-tag filtering, and iteratively narrows results via dialogue until
≤ 10 papers remain.

This is **not a one-shot REST endpoint**. It is a multi-turn chat. Each exchange
belongs to a `session_id`; the first call opens the session, subsequent calls
continue it. Completion is signalled by `agent_state.is_complete == true`.

## When to use

Use `paper-graph` **first** when the user's query is about:

- AI / machine-learning methods, architectures, training recipes
- Computer vision: detection, segmentation, reconstruction, 3D / NeRF / Gaussian Splatting, diffusion, VLM, etc.
- Cross-modal / multi-modal research
- "Find me papers that do X technique" or "what are the mainstream methods for Y task"

Fall back to `paper-lookup` (the public-database skill) only when:

- The user explicitly wants biomedical, health, or non-CS literature
- The user wants preprints by date, DOI lookups, or citation graphs
- `paper-graph` yields nothing after 2–3 narrowing turns

## Interaction contract

### Request body (every call)

```json
{
  "agent_type": "paper-search",
  "api_key": "<PAPER_GRAPH_API_KEY>",
  "message": "<user-visible message or narrowing answer>",
  "session_id": "<UUID returned by the first call; omit on first call>"
}
```

Headers: `Authorization: Bearer <PAPER_GRAPH_API_KEY>` (same value as `api_key`),
`Content-Type: application/json`.

### Response shape

```json
{
  "success": true,
  "session_id": "uuid-v4",
  "response": "agent's natural-language reply (may be a clarifying question OR the final paper list)",
  "agent_state": {
    "is_complete": false,
    "search_complete": false,
    "result": {
      "query": "...",
      "papers_found": true,
      "papers_count": N,
      "papers": [
        {
          "index": 123,
          "title": "...",
          "authors": "...",
          "task": "...",
          "methods": "...",
          "datasets": "...",
          "relevance_score": 0.87,
          "paper_link": "https://arxiv.org/...",
          "code_link": "https://github.com/..."
        }
      ]
    }
  }
}
```

- `agent_state.result` only appears when `is_complete == true`.
- While `is_complete == false`, `response` typically contains **tag statistics**
  (how many papers fall under each architecture / hardware / task tag) and a
  **clarifying question**. Relay these to the user and then feed their answer
  back in the next call under the same `session_id`.

### Typical dialogue shape

1. User says: *"帮我找 3D Gaussian Splatting 的论文"*
2. First call → `is_complete=false`, agent returns ~100 candidates, asks
   whether the user cares about real-time vs. quality / single-GPU vs. multi-GPU / etc.
3. You relay the clarifying question to the user.
4. User answers: *"real-time, single GPU"*
5. Second call (same `session_id`, `message` = user's answer) → agent
   applies tag filters, usually collapses to ≤ 10 papers, returns
   `is_complete=true` with the final `papers` array.
6. Write each paper into `./relatedwork/` per the research template's workflow.

If the agent hits ≤ 10 papers before asking anything, step 2 itself returns
`is_complete=true`.

## Auth & environment

The API key must be supplied out-of-band. **Do not embed it in this skill file
or in generated artifacts.** It lives in one of:

- `PAPER_GRAPH_API_KEY` environment variable (preferred)
- Workspace-level `.env` as `PAPER_GRAPH_API_KEY=...`

If the key is absent, stop and ask the operator to provide it rather than
trying to hit the endpoint without auth.

## How to call it

The easiest path is the bundled helper:

```bash
# first turn
python scripts/search.py --message "帮我找 3D Gaussian Splatting 的论文"
# → prints JSON to stdout; note the session_id

# follow-up turn (same session)
python scripts/search.py \
    --session-id <uuid-from-previous-response> \
    --message "我要实时、单 GPU 的"
```

The script:

- reads `PAPER_GRAPH_API_KEY` (and optional `PAPER_GRAPH_BASE_URL`, default
  `http://8.130.70.72:443/paper-search`) from the environment
- sets the Bearer header and body `api_key` consistently
- prints a compact JSON summary: `{session_id, is_complete, response, papers?}`
- exits non-zero on HTTP error so you can detect failures

If you must call the endpoint directly (e.g., diagnosing), use `curl`:

```bash
curl -sS -X POST "$PAPER_GRAPH_BASE_URL/api/chat" \
  -H "Authorization: Bearer $PAPER_GRAPH_API_KEY" \
  -H "Content-Type: application/json" \
  -d "{\"agent_type\":\"paper-search\",\"api_key\":\"$PAPER_GRAPH_API_KEY\",\"message\":\"...\",\"session_id\":\"...\"}"
```

## Behaviour rules

- **Do not re-issue a new `session_id` mid-conversation.** Keep the one the
  first response gave you until `is_complete=true` or the user changes topic.
- **Do not call the endpoint in a tight loop.** Each call invokes an LLM and
  costs tokens. When the response carries a clarifying question, stop and
  actually ask the user.
- **Trust the completion flag, not text heuristics.** Only treat results as
  final when `agent_state.is_complete == true` and `result.papers` is present.
- On non-200, inspect `error_code`:
  - `MISSING_API_KEY` / `INVALID_API_KEY` → auth misconfig, stop.
  - network timeout → retry once with the same `session_id`; the backend is
    session-stateful and tolerates retries.

## Failure fallback

If two narrowing turns still leave the user dissatisfied (e.g., the graph
simply doesn't cover the topic), say so and hand off to `paper-lookup` for
public-database coverage.
