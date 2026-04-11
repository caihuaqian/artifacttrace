#!/usr/bin/env python3
"""A/B comparison: file history ON vs OFF on dev task (add coupon feature).
After each run, saves the generated code for quality comparison."""

import asyncio, json, os, sys, time, glob, subprocess, shutil
sys.path.insert(0, '/tmp/pylibs')
import websockets

WS_URL = "ws://127.0.0.1:8089/ws"
WORKSPACE = "/home/v-zezhouwang/learn/artifacttrace"
SETTINGS_PATH = f"{WORKSPACE}/.at/settings.json"
TASK_DIR = f"{WORKSPACE}/tasks/dev-task-test"
SUMMARY_WAIT = 40  # seconds to wait for summary generation

COORDINATOR_PROMPT = (
    "Read all .js files in src/ directory (including subdirectories: models/, routes/, middleware/, utils/). "
    "Understand the architecture of this Express.js e-commerce system. "
    "Identify the main components: models, routes, middleware, utilities. "
    "Provide a brief architecture overview."
)

WORKER_PROMPT = (
    "Add a coupon/discount code feature to this e-commerce system. You need to:\n"
    "1. Create a Coupon model (src/models/Coupon.js) with fields: code, discountType (percentage/fixed), "
    "discountValue, minOrderAmount, maxUses, currentUses, expiresAt, isActive\n"
    "2. Create coupon routes (src/routes/coupons.js) with CRUD endpoints and a validate endpoint\n"
    "3. Modify the Order model to support coupon application in calculateTotals\n"
    "4. Register the new routes in app.js\n"
    "Implement complete validation logic and error handling."
)

# ============================================================================

def set_file_history_enabled(enabled: bool):
    with open(SETTINGS_PATH) as f:
        settings = json.load(f)
    settings["enableFileHistory"] = enabled
    with open(SETTINGS_PATH, "w") as f:
        json.dump(settings, f, indent=2)

def restart_server():
    subprocess.run("pgrep -f 'target/release/at' | xargs kill 2>/dev/null", shell=True)
    time.sleep(3)
    env = os.environ.copy()
    env["PATH"] = os.path.expanduser("~/.cargo/bin") + ":" + env["PATH"]
    env["RUST_LOG"] = "debug"
    subprocess.Popen(
        [f"{WORKSPACE}/target/release/at", "serve", "--settings", SETTINGS_PATH],
        stdout=open(f"{WORKSPACE}/at_{int(time.time())}.log", "w"),
        stderr=subprocess.STDOUT, env=env, cwd=WORKSPACE
    )
    time.sleep(4)
    print(f"    Server restarted (PID: {subprocess.getoutput('pgrep -f target/release/at')})")

def reset_workspace():
    """Restore original source code and clean run data."""
    # Remove any generated files
    if os.path.exists(f"{TASK_DIR}/src"):
        shutil.rmtree(f"{TASK_DIR}/src")
    shutil.copytree(f"{TASK_DIR}/src_original", f"{TASK_DIR}/src")
    # Clean run data
    subprocess.run(f"rm -rf {TASK_DIR}/.at {TASK_DIR}/tasks", shell=True)
    print("    Workspace reset to original state")

def save_generated_code(label):
    """Copy src/ to output dir for quality comparison."""
    out = f"{TASK_DIR}/output_fh_{label.lower()}"
    if os.path.exists(out):
        shutil.rmtree(out)
    shutil.copytree(f"{TASK_DIR}/src", out)
    print(f"    Code saved to output_fh_{label.lower()}/")

async def ws_connect():
    ws = await websockets.connect(WS_URL)
    await asyncio.wait_for(ws.recv(), timeout=10)
    return ws

async def run_and_wait(task_id, agent_id, prompt, run_mode=None, parent_agent_id=None,
                       timeout_sec=600):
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
                if et == "run_completed":
                    status = "completed"; break
                if et == "run_failed":
                    status = "failed"; break
        except asyncio.TimeoutError:
            elapsed = int(time.time() - start)
            if elapsed % 30 == 0:
                print(f"      ... waiting ({elapsed}s)")
            continue
    await ws.close()
    return status

def get_run_stats(task_id):
    stats = {}
    for rd in sorted(glob.glob(f"{WORKSPACE}/tasks/{task_id}/.at/run/*/")):
        trace = os.path.join(rd, "trace.jsonl")
        if not os.path.exists(trace):
            continue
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
                "run_dir": os.path.basename(rd.rstrip("/"))
            }
    return stats

# ============================================================================

async def run_one_test(label, task_id="dev-task-test"):
    print(f"\n  --- Phase 1: Coordinator reads codebase ---")
    status = await run_and_wait(task_id, "coordinator", COORDINATOR_PROMPT)
    print(f"    Coordinator status: {status}")
    if status != "completed":
        return None

    print(f"    Waiting {SUMMARY_WAIT}s for summaries...")
    await asyncio.sleep(SUMMARY_WAIT)

    print(f"\n  --- Phase 2: Worker adds coupon feature (delegate) ---")
    status = await run_and_wait(task_id, "worker", WORKER_PROMPT,
                                 run_mode="delegate", parent_agent_id="coordinator")
    print(f"    Worker status: {status}")
    if status != "completed":
        return None

    # Save generated code
    save_generated_code(label)

    return get_run_stats(task_id)

# ============================================================================

async def main():
    print("=" * 70)
    print("  A/B Comparison: File History ON vs OFF (Dev Task)")
    print("  Task: Add coupon feature to e-commerce system")
    print("=" * 70)

    # Verify original backup exists
    if not os.path.exists(f"{TASK_DIR}/src_original"):
        print("ERROR: src_original/ not found. Run backup first.")
        return

    results = {}

    for enabled, label in [(True, "ON"), (False, "OFF")]:
        print(f"\n{'='*70}")
        print(f"  RUN: File History {label}")
        print(f"{'='*70}")

        set_file_history_enabled(enabled)
        reset_workspace()
        restart_server()

        stats = await run_one_test(label)
        if stats:
            results[label] = stats
            print(f"\n  Quick stats ({label}):")
            for agent, s in stats.items():
                reads = sum(1 for t in s["tool_calls"] if "read_file" in t)
                writes = sum(1 for t in s["tool_calls"] if "write_file" in t)
                patches = sum(1 for t in s["tool_calls"] if "apply_patch" in t)
                print(f"    {agent}: in={s['input']:,} out={s['output']:,} "
                      f"reads={reads} writes={writes} patches={patches}")

        await asyncio.sleep(3)

    # Kill server
    subprocess.run("pgrep -f 'target/release/at' | xargs kill 2>/dev/null", shell=True)

    # ================================================================
    print(f"\n\n{'='*70}")
    print("  COMPARISON RESULTS")
    print(f"{'='*70}")

    if "ON" in results and "OFF" in results:
        on = results["ON"]
        off = results["OFF"]

        print(f"\n  {'':30s} {'FH ON':>12s} {'FH OFF':>12s} {'Savings':>10s}")
        print(f"  {'-'*66}")

        for agent in ["coordinator", "worker"]:
            if agent in on and agent in off:
                on_in = on[agent]["input"]
                off_in = off[agent]["input"]
                savings = ((off_in - on_in) / off_in * 100) if off_in > 0 else 0
                print(f"  {agent + ' input tokens':30s} {on_in:>12,} {off_in:>12,} {savings:>9.1f}%")
                print(f"  {agent + ' output tokens':30s} {on[agent]['output']:>12,} {off[agent]['output']:>12,}")

                on_reads = sum(1 for t in on[agent]["tool_calls"] if "read_file" in t)
                off_reads = sum(1 for t in off[agent]["tool_calls"] if "read_file" in t)
                print(f"  {agent + ' read_file calls':30s} {on_reads:>12} {off_reads:>12}")
                print()

        # Totals
        on_total = sum(s["input"] for s in on.values())
        off_total = sum(s["input"] for s in off.values())
        total_savings = ((off_total - on_total) / off_total * 100) if off_total > 0 else 0
        print(f"  {'='*66}")
        print(f"  {'TOTAL input tokens':30s} {on_total:>12,} {off_total:>12,} {total_savings:>9.1f}%")

        # Tool detail
        for lbl in ["ON", "OFF"]:
            if "worker" in results[lbl]:
                tools = results[lbl]["worker"]["tool_calls"]
                force_count = sum(1 for t in tools if "force" in t)
                read_count = sum(1 for t in tools if "read_file" in t)
                write_count = sum(1 for t in tools if "write_file" in t)
                patch_count = sum(1 for t in tools if "apply_patch" in t)
                print(f"\n  Worker tools (FH {lbl}): {read_count} reads, {write_count} writes, "
                      f"{patch_count} patches, {force_count} force=true")

        # Code comparison hint
        print(f"\n  Code saved for quality comparison:")
        print(f"    FH ON:  {TASK_DIR}/output_fh_on/")
        print(f"    FH OFF: {TASK_DIR}/output_fh_off/")

    else:
        print("  Incomplete results:")
        for lbl, stats in results.items():
            print(f"\n  {lbl}:")
            for agent, s in stats.items():
                print(f"    {agent}: input={s['input']:,} output={s['output']:,}")

    # Save results JSON
    with open(f"{TASK_DIR}/ab_results.json", "w") as f:
        json.dump(results, f, indent=2)
    print(f"\n  Raw results saved to {TASK_DIR}/ab_results.json")

if __name__ == "__main__":
    asyncio.run(main())
