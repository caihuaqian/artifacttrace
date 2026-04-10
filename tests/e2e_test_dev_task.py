#!/usr/bin/env python3
"""A/B: Complex dev task — add coupon feature to e-commerce project.
Coordinator reads codebase, delegates to worker to implement the coupon model + routes.
"""

import asyncio, json, os, sys, time, glob, subprocess, re
sys.path.insert(0, '/tmp/pylibs')
import websockets

WS_URL = "ws://127.0.0.1:8089/ws"
WORKSPACE = "/home/v-zezhouwang/learn/artifacttrace"
SETTINGS = f"{WORKSPACE}/.at/settings.json"
TASK_ID = "dev-task-test"

def set_fh(enabled):
    with open(SETTINGS) as f: s = json.load(f)
    s["enableFileHistory"] = enabled
    with open(SETTINGS, "w") as f: json.dump(s, f, indent=2)

def restart():
    subprocess.run("pgrep -f 'target/release/at' | xargs kill 2>/dev/null", shell=True)
    time.sleep(2)
    env = os.environ.copy()
    env["PATH"] = os.path.expanduser("~/.cargo/bin") + ":" + env["PATH"]
    env["RUST_LOG"] = "debug"
    subprocess.Popen(
        [f"{WORKSPACE}/target/release/at", "serve", "--settings", SETTINGS],
        stdout=open(f"{WORKSPACE}/at.log", "w"), stderr=subprocess.STDOUT, env=env, cwd=WORKSPACE
    )
    time.sleep(3)

def clean():
    subprocess.run(f"rm -rf {WORKSPACE}/tasks/{TASK_ID}/.at {WORKSPACE}/tasks/{TASK_ID}/tasks", shell=True)
    # Also remove any files the worker might have created
    for f in glob.glob(f"{WORKSPACE}/tasks/{TASK_ID}/src/models/Coupon.js"):
        os.remove(f)
    for f in glob.glob(f"{WORKSPACE}/tasks/{TASK_ID}/src/routes/coupons.js"):
        os.remove(f)

async def ws_connect():
    ws = await websockets.connect(WS_URL)
    await asyncio.wait_for(ws.recv(), timeout=10)
    return ws

async def run_wait(task_id, agent_id, prompt, run_mode=None, parent_agent_id=None, timeout_sec=300):
    ws = await ws_connect()
    await ws.send(json.dumps({"type": "tasks.subscribe", "id": "s", "payload": {"task_id": task_id}}))
    payload = {"task_id": task_id, "agent_id": agent_id, "mode": "task", "inputs": {"prompt": prompt}}
    if run_mode: payload["run_mode"] = run_mode
    if parent_agent_id: payload["parent_agent_id"] = parent_agent_id; payload["depth"] = 1
    await ws.send(json.dumps({"type": "runs.start", "id": "r", "payload": payload}))
    start = time.time()
    while time.time() - start < timeout_sec:
        try:
            raw = await asyncio.wait_for(ws.recv(), timeout=5)
            d = json.loads(raw)
            if d.get("type") == "run.event":
                et = d.get("payload", {}).get("event_type", "")
                if et == "run_completed": await ws.close(); return "completed"
                if et == "run_failed": await ws.close(); return "failed"
        except asyncio.TimeoutError:
            continue
    await ws.close()
    return "timeout"

def get_all_stats(task_id):
    results = []
    for rd in sorted(glob.glob(f"{WORKSPACE}/tasks/{task_id}/.at/run/*/")):
        trace = os.path.join(rd, "trace.jsonl")
        if not os.path.exists(trace): continue
        agent = "?"
        total_in = total_out = model_calls = 0
        tools = []
        with open(trace) as f:
            for line in f:
                d = json.loads(line)
                et = d.get("event_type", "")
                if et == "run_started": agent = d.get("agent_id", "?")
                if et == "tool_call_started":
                    algo = d.get("tail", {}).get("algorithm", {}).get("algo_id", "")
                    args = d.get("tail", {}).get("configuration", {}).get("arguments", {})
                    tools.append(f"{algo}{'(F)' if args.get('force') else ''}")
                if et == "model_call_completed": model_calls += 1
                if et == "run_completed":
                    tu = d.get("head", {}).get("token_usage", {})
                    total_in = tu.get("input", 0); total_out = tu.get("output", 0)
        if total_in > 0:
            has_hist = "has_history" in open(trace).read()
            results.append({"agent": agent, "input": total_in, "output": total_out,
                           "model_calls": model_calls, "tools": tools, "has_hist": has_hist,
                           "force_count": sum(1 for t in tools if "(F)" in t),
                           "read_count": sum(1 for t in tools if "read_file" in t)})
    return results

def get_summary_tokens():
    total_in = total_out = 0
    try:
        with open(f"{WORKSPACE}/at.log") as f:
            for line in f:
                if "[SummaryTokens]" in line:
                    m = re.search(r'summary_input=(\d+) summary_output=(\d+)', line)
                    if m: total_in += int(m.group(1)); total_out += int(m.group(2))
    except: pass
    return total_in, total_out

COORD_PROMPT = """Read all JavaScript files in src/ to understand the e-commerce project architecture.
Read: src/app.js, src/models/Product.js, src/models/Order.js, src/models/User.js,
src/routes/products.js, src/routes/orders.js, src/routes/users.js, src/routes/cart.js,
src/middleware/auth.js, src/middleware/error.js, src/utils/validators.js, src/utils/email.js, src/utils/db.js.
After reading all files, provide an architecture summary."""

WORKER_PROMPT = """Add a coupon/discount code feature to this e-commerce system. You need to:
1. Create src/models/Coupon.js with a Mongoose schema (fields: code, discountType, discountValue, minOrderAmount, maxUses, usedCount, expiresAt, isActive)
2. Create src/routes/coupons.js with CRUD endpoints and a POST /api/coupons/validate endpoint
3. Read src/routes/orders.js and src/models/Order.js to understand the order flow, then modify Order.js to add a coupon field and update calculateTotals to apply discounts
Follow the existing code patterns and conventions you see in the project."""

async def run_one_test(label, fh_enabled):
    print(f"\n{'='*60}")
    print(f"  {label}: File History {'ON' if fh_enabled else 'OFF'}")
    print(f"{'='*60}")

    set_fh(fh_enabled)
    clean()
    restart()

    # Phase 1: coordinator reads codebase
    print(f"\n  Phase 1: Coordinator reads 13 files")
    s = await run_wait(TASK_ID, "coordinator", COORD_PROMPT)
    print(f"    Status: {s}")
    if s != "completed": return None

    if fh_enabled:
        print(f"    Waiting 90s for summaries...")
        await asyncio.sleep(90)
        fh_count = len(glob.glob(f"{WORKSPACE}/tasks/{TASK_ID}/tasks/{TASK_ID}/.at/file_history/coordinator/*.jsonl"))
        print(f"    File histories generated: {fh_count}/13")

    # Phase 2: worker implements coupon feature
    print(f"\n  Phase 2: Worker implements coupon feature (delegate)")
    s = await run_wait(TASK_ID, "worker", WORKER_PROMPT,
                       run_mode="delegate", parent_agent_id="coordinator")
    print(f"    Status: {s}")

    stats = get_all_stats(TASK_ID)
    slm_in, slm_out = get_summary_tokens()

    # Print per-agent stats
    for st in stats:
        print(f"\n    {st['agent']:12s}: in={st['input']:>7,} out={st['output']:>5,} "
              f"calls={st['model_calls']} reads={st['read_count']} force={st['force_count']} hist={st['has_hist']}")
    if slm_in > 0:
        print(f"    {'summary_llm':12s}: in={slm_in:>7,} out={slm_out:>5,}")

    # Check if coupon files were created
    coupon_model = os.path.exists(f"{WORKSPACE}/tasks/{TASK_ID}/src/models/Coupon.js")
    coupon_route = os.path.exists(f"{WORKSPACE}/tasks/{TASK_ID}/src/routes/coupons.js")
    print(f"\n    Coupon model created: {'YES' if coupon_model else 'NO'}")
    print(f"    Coupon routes created: {'YES' if coupon_route else 'NO'}")

    return {"stats": stats, "slm_in": slm_in, "slm_out": slm_out,
            "coupon_model": coupon_model, "coupon_route": coupon_route}

async def main():
    print("#" * 60)
    print("#  Complex Dev Task: Add Coupon Feature to E-Commerce")
    print("#" * 60)

    results = {}
    for fh_enabled, label in [(True, "ON"), (False, "OFF")]:
        r = await run_one_test(label, fh_enabled)
        if r: results[label] = r

    subprocess.run("pgrep -f 'target/release/at' | xargs kill 2>/dev/null", shell=True)

    # Comparison
    print(f"\n\n{'='*60}")
    print("  COMPARISON")
    print(f"{'='*60}")

    if "ON" in results and "OFF" in results:
        for label in ["ON", "OFF"]:
            r = results[label]
            coord = [s for s in r["stats"] if s["agent"] == "coordinator"]
            worker = [s for s in r["stats"] if s["agent"] == "worker"]
            c = coord[-1] if coord else None
            w = worker[-1] if worker else None

            print(f"\n  FH {label}:")
            if c: print(f"    Coordinator: {c['input']:>7,} in / {c['output']:>5,} out / {c['read_count']} reads")
            if w: print(f"    Worker:      {w['input']:>7,} in / {w['output']:>5,} out / {w['read_count']} reads / {w['force_count']} force")
            if r["slm_in"]: print(f"    Summary LLM: {r['slm_in']:>7,} in / {r['slm_out']:>5,} out")
            total = (c["input"] if c else 0) + (w["input"] if w else 0)
            print(f"    Total main:  {total:>7,} in")
            print(f"    Output:      model={c['coupon_model'] if label == 'ON' else r['coupon_model']} route={c['coupon_route'] if label == 'ON' else r['coupon_route']}")

        on_w = [s for s in results["ON"]["stats"] if s["agent"] == "worker"]
        off_w = [s for s in results["OFF"]["stats"] if s["agent"] == "worker"]
        if on_w and off_w:
            on_total = sum(s["input"] for s in results["ON"]["stats"])
            off_total = sum(s["input"] for s in results["OFF"]["stats"])
            savings = ((off_total - on_total) / off_total * 100) if off_total > 0 else 0
            print(f"\n  Worker input savings: {((off_w[-1]['input'] - on_w[-1]['input']) / off_w[-1]['input'] * 100):.1f}%")
            print(f"  Total input savings:  {savings:.1f}%")

    print()

if __name__ == "__main__":
    asyncio.run(main())
