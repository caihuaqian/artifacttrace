#!/usr/bin/env python3
"""Real-world code review test: coordinator reads codebase, delegates security review to worker."""

import asyncio, json, os, sys, time, glob
sys.path.insert(0, '/tmp/pylibs')
import websockets

WS_URL = "ws://127.0.0.1:8089/ws"
WORKSPACE = "/home/v-zezhouwang/learn/artifacttrace"
TASK_ID = "code-review-test"
SUMMARY_WAIT = 20

async def ws_connect():
    ws = await websockets.connect(WS_URL)
    await asyncio.wait_for(ws.recv(), timeout=10)
    return ws

async def run_and_wait(task_id, agent_id, prompt, timeout_sec=300, max_retries=1):
    for attempt in range(max_retries + 1):
        ws = await ws_connect()
        await ws.send(json.dumps({"type": "tasks.subscribe", "id": f"sub-{time.time()}", "payload": {"task_id": task_id}}))
        await ws.send(json.dumps({
            "type": "runs.start", "id": f"run-{time.time()}",
            "payload": {"task_id": task_id, "agent_id": agent_id, "mode": "task",
                        "inputs": {"prompt": prompt}}
        }))
        start = time.time()
        status = "timeout"
        while time.time() - start < timeout_sec:
            try:
                raw = await asyncio.wait_for(ws.recv(), timeout=5)
                d = json.loads(raw)
                if d.get("type") == "run.event":
                    et = d.get("payload", {}).get("event_type", "")
                    if et == "run_completed": status = "completed"; break
                    if et == "run_failed": status = "failed"; break
            except asyncio.TimeoutError:
                continue
        await ws.close()
        if status == "completed":
            return status
        if attempt < max_retries:
            print(f"    Retry ({attempt+1})...")
            await asyncio.sleep(3)
    return status

async def run_delegate(task_id, agent_id, prompt, parent_agent_id, timeout_sec=300):
    ws = await ws_connect()
    await ws.send(json.dumps({"type": "tasks.subscribe", "id": f"sub-{time.time()}", "payload": {"task_id": task_id}}))
    await ws.send(json.dumps({
        "type": "runs.start", "id": f"run-{time.time()}",
        "payload": {
            "task_id": task_id, "agent_id": agent_id, "mode": "task",
            "run_mode": "delegate", "parent_agent_id": parent_agent_id, "depth": 1,
            "inputs": {"prompt": prompt}
        }
    }))
    start = time.time()
    status = "timeout"
    while time.time() - start < timeout_sec:
        try:
            raw = await asyncio.wait_for(ws.recv(), timeout=5)
            d = json.loads(raw)
            if d.get("type") == "run.event":
                et = d.get("payload", {}).get("event_type", "")
                if et == "run_completed": status = "completed"; break
                if et == "run_failed": status = "failed"; break
        except asyncio.TimeoutError:
            continue
    await ws.close()
    return status

def get_run_tokens(task_id):
    results = []
    for rd in sorted(glob.glob(f"{WORKSPACE}/tasks/{task_id}/.at/run/*/")):
        trace = os.path.join(rd, "trace.jsonl")
        if not os.path.exists(trace): continue
        total_in = total_out = 0
        agent = "?"
        tool_calls = []
        with open(trace) as f:
            for line in f:
                d = json.loads(line)
                et = d.get("event_type", "")
                if et == "run_started":
                    agent = d.get("agent_id", "?")
                if et == "tool_call_started":
                    algo = d.get("tail", {}).get("algorithm", {}).get("algo_id", "")
                    args = d.get("tail", {}).get("configuration", {}).get("arguments", {})
                    tool_calls.append(f"{algo}({json.dumps(args)})" if args else algo)
                if et == "run_completed":
                    tu = d.get("head", {}).get("token_usage", {})
                    total_in = tu.get("input", 0)
                    total_out = tu.get("output", 0)
        results.append({
            "run": os.path.basename(rd.rstrip("/")),
            "agent": agent, "input": total_in, "output": total_out,
            "tools": tool_calls
        })
    return results

def check_history_interception(task_id):
    """Return list of runs where history interception occurred."""
    intercepted = []
    for rd in sorted(glob.glob(f"{WORKSPACE}/tasks/{task_id}/.at/run/*/")):
        trace = os.path.join(rd, "trace.jsonl")
        if os.path.exists(trace):
            with open(trace) as f:
                content = f.read()
            if "has_history" in content or "Previous agents" in content:
                intercepted.append(os.path.basename(rd.rstrip("/")))
    return intercepted

def get_agent_response(task_id, run_name):
    """Get the final text response from a run."""
    trace = f"{WORKSPACE}/tasks/{task_id}/.at/run/{run_name}/trace.jsonl"
    if not os.path.exists(trace):
        return None
    last_text = ""
    with open(trace) as f:
        for line in f:
            d = json.loads(line)
            if d.get("event_type") == "model_call_completed":
                outputs = d.get("head", {}).get("outputs", [])
                for o in outputs:
                    if o.get("data_type") == "text" and o.get("content"):
                        last_text = o["content"]
    return last_text

async def main():
    print("=" * 60)
    print("Real-World Code Review: File History in Action")
    print("=" * 60)

    src_files = glob.glob(f"{WORKSPACE}/tasks/{TASK_ID}/src/*.js")
    total_size = sum(os.path.getsize(f) for f in src_files)
    print(f"\nProject: {len(src_files)} files, {total_size // 1024}KB total")
    for f in sorted(src_files):
        print(f"  {os.path.basename(f)} ({os.path.getsize(f)} bytes)")

    # ================================================================
    # Phase 1: Coordinator reads all files
    # ================================================================
    print(f"\n{'='*60}")
    print("PHASE 1: Coordinator reads and understands the codebase")
    print("=" * 60)

    status = await run_and_wait(TASK_ID, "coordinator",
        "Read all .js files in the src/ directory (server.js, user_service.js, auth.js, database.js, logger.js). "
        "For each file, understand its role and key implementation details. "
        "After reading all files, provide a brief architecture overview.")
    print(f"  Status: {status}")

    if status != "completed":
        print("  ABORT")
        return

    # Wait for all file history summaries
    print(f"  Waiting {SUMMARY_WAIT}s for file history summaries...")
    await asyncio.sleep(SUMMARY_WAIT)

    # Check file history created
    jsonl_files = glob.glob(f"{WORKSPACE}/tasks/{TASK_ID}/tasks/{TASK_ID}/.at/file_history/coordinator/*.jsonl")
    print(f"  File histories created: {len(jsonl_files)}")
    for jf in jsonl_files:
        print(f"    {os.path.basename(jf)}")

    # ================================================================
    # Phase 2: Worker does security review (delegate mode)
    # ================================================================
    print(f"\n{'='*60}")
    print("PHASE 2: Worker performs security review (delegate mode)")
    print("=" * 60)

    status = await run_delegate(TASK_ID, "worker",
        "You are a security reviewer. Read all .js files in src/ and identify security vulnerabilities. "
        "Focus on: SQL injection, authentication issues, sensitive data exposure, "
        "access control problems, and cryptographic weaknesses. "
        "List each issue with severity (Critical/High/Medium/Low), affected file, and recommendation.",
        parent_agent_id="coordinator")
    print(f"  Status: {status}")

    # ================================================================
    # Results
    # ================================================================
    print(f"\n{'='*60}")
    print("RESULTS")
    print("=" * 60)

    # Token comparison
    runs = get_run_tokens(TASK_ID)
    coord_runs = [r for r in runs if r["agent"] == "coordinator" and r["input"] > 0]
    worker_runs = [r for r in runs if r["agent"] == "worker" and r["input"] > 0]

    if coord_runs:
        cr = coord_runs[-1]
        print(f"\n  Coordinator: {cr['input']:,} input tokens, {cr['output']:,} output tokens")
        print(f"    Tools: {', '.join(cr['tools'][:10])}")

    if worker_runs:
        wr = worker_runs[-1]
        print(f"\n  Worker:      {wr['input']:,} input tokens, {wr['output']:,} output tokens")
        print(f"    Tools: {', '.join(wr['tools'][:10])}")

    if coord_runs and worker_runs:
        savings = (1 - worker_runs[-1]["input"] / coord_runs[-1]["input"]) * 100
        print(f"\n  Token savings (worker vs coordinator): {savings:.1f}%")

    # History interception
    intercepted = check_history_interception(TASK_ID)
    print(f"\n  Runs with history interception: {len(intercepted)}")
    for ri in intercepted:
        print(f"    {ri}")

    # Injection check
    inject_found = False
    try:
        with open(f"{WORKSPACE}/at.log") as f:
            for line in f:
                if "Injected file history from parent agent" in line and "coordinator" in line:
                    inject_found = True
                    break
    except FileNotFoundError:
        pass
    print(f"  Layer 2.5 injection: {'PASS' if inject_found else 'NOT DETECTED'}")

    # Worker's review output
    if worker_runs:
        response = get_agent_response(TASK_ID, worker_runs[-1]["run"])
        if response:
            print(f"\n{'='*60}")
            print("WORKER'S SECURITY REVIEW")
            print("=" * 60)
            print(response[:2000])
            if len(response) > 2000:
                print(f"\n... ({len(response)} chars total)")

    print(f"\n{'='*60}")

if __name__ == "__main__":
    asyncio.run(main())
