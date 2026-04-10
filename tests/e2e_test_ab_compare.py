#!/usr/bin/env python3
"""A/B comparison: file history ON vs OFF on the same code review task."""

import asyncio, json, os, sys, time, glob, subprocess, signal
sys.path.insert(0, '/tmp/pylibs')
import websockets

WS_URL = "ws://127.0.0.1:8089/ws"
WORKSPACE = "/home/v-zezhouwang/learn/artifacttrace"
SETTINGS_PATH = f"{WORKSPACE}/.at/settings.json"
SUMMARY_WAIT = 25  # seconds to wait for summary generation

# ============================================================================
# Helpers
# ============================================================================

def set_file_history_enabled(enabled: bool):
    with open(SETTINGS_PATH) as f:
        settings = json.load(f)
    settings["enableFileHistory"] = enabled
    with open(SETTINGS_PATH, "w") as f:
        json.dump(settings, f, indent=2)

def restart_server():
    # Kill existing
    subprocess.run("pgrep -f 'target/release/at' | xargs kill 2>/dev/null", shell=True)
    time.sleep(2)
    # Start new
    env = os.environ.copy()
    env["PATH"] = os.path.expanduser("~/.cargo/bin") + ":" + env["PATH"]
    env["RUST_LOG"] = "debug"
    subprocess.Popen(
        [f"{WORKSPACE}/target/release/at", "serve", "--settings", SETTINGS_PATH],
        stdout=open(f"{WORKSPACE}/at.log", "w"), stderr=subprocess.STDOUT,
        env=env, cwd=WORKSPACE
    )
    time.sleep(3)

def clean_task_data():
    subprocess.run(f"rm -rf {WORKSPACE}/tasks/code-review-test/.at {WORKSPACE}/tasks/code-review-test/tasks",
                   shell=True)

async def ws_connect():
    ws = await websockets.connect(WS_URL)
    await asyncio.wait_for(ws.recv(), timeout=10)
    return ws

async def run_and_wait(task_id, agent_id, prompt, run_mode=None, parent_agent_id=None,
                       timeout_sec=300, max_retries=1):
    for attempt in range(max_retries + 1):
        ws = await ws_connect()
        await ws.send(json.dumps({
            "type": "tasks.subscribe", "id": f"sub-{time.time()}",
            "payload": {"task_id": task_id}
        }))
        payload = {
            "task_id": task_id, "agent_id": agent_id, "mode": "task",
            "inputs": {"prompt": prompt}
        }
        if run_mode:
            payload["run_mode"] = run_mode
        if parent_agent_id:
            payload["parent_agent_id"] = parent_agent_id
            payload["depth"] = 1
        await ws.send(json.dumps({
            "type": "runs.start", "id": f"run-{time.time()}", "payload": payload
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
            print(f"      Retry ({attempt+1})...")
            await asyncio.sleep(3)
    return status

def get_run_stats(task_id):
    """Get per-agent token stats from all runs."""
    stats = {}
    for rd in sorted(glob.glob(f"{WORKSPACE}/tasks/{task_id}/.at/run/*/")):
        trace = os.path.join(rd, "trace.jsonl")
        if not os.path.exists(trace): continue
        agent = "?"
        total_in = total_out = 0
        tool_calls = []
        model_calls = 0
        with open(trace) as f:
            for line in f:
                d = json.loads(line)
                et = d.get("event_type", "")
                if et == "run_started":
                    agent = d.get("agent_id", "?")
                if et == "tool_call_started":
                    algo = d.get("tail", {}).get("algorithm", {}).get("algo_id", "")
                    args = d.get("tail", {}).get("configuration", {}).get("arguments", {})
                    force = args.get("force", False)
                    tool_calls.append(f"{algo}{'(force)' if force else ''}")
                if et == "model_call_completed":
                    model_calls += 1
                if et == "run_completed":
                    tu = d.get("head", {}).get("token_usage", {})
                    total_in = tu.get("input", 0)
                    total_out = tu.get("output", 0)
        if total_in > 0:
            stats[agent] = {
                "input": total_in, "output": total_out,
                "model_calls": model_calls, "tool_calls": tool_calls,
                "run": os.path.basename(rd.rstrip("/"))
            }
    return stats

# ============================================================================
# Run one full test
# ============================================================================

async def run_test(label, task_id="code-review-test"):
    print(f"\n  --- Phase 1: Coordinator reads codebase ---")
    status = await run_and_wait(task_id, "coordinator",
        "Read all .js files in src/ (server.js, user_service.js, auth.js, database.js, logger.js). "
        "For each file, understand its role. Then provide a brief architecture overview.")
    print(f"    Status: {status}")
    if status != "completed":
        return None

    # Wait for summaries (only matters when enabled)
    print(f"    Waiting {SUMMARY_WAIT}s for summaries...")
    await asyncio.sleep(SUMMARY_WAIT)

    print(f"\n  --- Phase 2: Worker security review (delegate) ---")
    status = await run_and_wait(task_id, "worker",
        "You are a security reviewer. Read all .js files in src/ and identify security vulnerabilities. "
        "Focus on: SQL injection, authentication issues, sensitive data exposure, access control. "
        "List each issue with severity, affected file, and recommendation.",
        run_mode="delegate", parent_agent_id="coordinator")
    print(f"    Status: {status}")
    if status != "completed":
        return None

    return get_run_stats(task_id)

# ============================================================================
# Main
# ============================================================================

async def main():
    print("=" * 65)
    print("  A/B Comparison: File History ON vs OFF")
    print("=" * 65)

    results = {}

    for enabled, label in [(True, "ON"), (False, "OFF")]:
        print(f"\n{'='*65}")
        print(f"  RUN: File History {label}")
        print(f"{'='*65}")

        # Configure
        set_file_history_enabled(enabled)
        clean_task_data()
        restart_server()

        stats = await run_test(label)
        if stats:
            results[label] = stats

        # Small delay between runs
        await asyncio.sleep(2)

    # Kill server
    subprocess.run("pgrep -f 'target/release/at' | xargs kill 2>/dev/null", shell=True)

    # ================================================================
    # Print comparison
    # ================================================================
    print(f"\n\n{'='*65}")
    print("  COMPARISON RESULTS")
    print(f"{'='*65}")

    if "ON" in results and "OFF" in results:
        on = results["ON"]
        off = results["OFF"]

        print(f"\n  {'':30s} {'FH ON':>12s} {'FH OFF':>12s} {'Savings':>10s}")
        print(f"  {'-'*64}")

        for agent in ["coordinator", "worker"]:
            if agent in on and agent in off:
                on_in = on[agent]["input"]
                off_in = off[agent]["input"]
                on_out = on[agent]["output"]
                off_out = off[agent]["output"]
                savings = ((off_in - on_in) / off_in * 100) if off_in > 0 else 0

                print(f"  {agent + ' input tokens':30s} {on_in:>12,} {off_in:>12,} {savings:>9.1f}%")
                print(f"  {agent + ' output tokens':30s} {on_out:>12,} {off_out:>12,}")
                print(f"  {agent + ' model calls':30s} {on[agent]['model_calls']:>12} {off[agent]['model_calls']:>12}")
                print()

        # Worker detail
        for label_key in ["ON", "OFF"]:
            if "worker" in results[label_key]:
                tools = results[label_key]["worker"]["tool_calls"]
                force_count = sum(1 for t in tools if "force" in t)
                read_count = sum(1 for t in tools if "read_file" in t)
                print(f"  Worker tools (FH {label_key}): {read_count} read_file calls, {force_count} with force=true")

        print(f"\n  {'='*64}")
        if "worker" in on and "worker" in off:
            on_total = on["coordinator"]["input"] + on["worker"]["input"]
            off_total = off["coordinator"]["input"] + off["worker"]["input"]
            total_savings = ((off_total - on_total) / off_total * 100) if off_total > 0 else 0
            print(f"  {'TOTAL input tokens':30s} {on_total:>12,} {off_total:>12,} {total_savings:>9.1f}%")
    else:
        print("  Incomplete results, cannot compare")
        for label_key, stats in results.items():
            print(f"\n  {label_key}:")
            for agent, s in stats.items():
                print(f"    {agent}: input={s['input']:,}, output={s['output']:,}, model_calls={s['model_calls']}")

    print()

if __name__ == "__main__":
    asyncio.run(main())
