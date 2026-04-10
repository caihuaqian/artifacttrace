#!/usr/bin/env python3
"""A/B: large file overview task — summary should be sufficient."""

import asyncio, json, os, sys, time, glob, subprocess
sys.path.insert(0, '/tmp/pylibs')
import websockets

WS_URL = "ws://127.0.0.1:8089/ws"
WORKSPACE = "/home/v-zezhouwang/learn/artifacttrace"
SETTINGS = f"{WORKSPACE}/.at/settings.json"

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

async def ws_connect():
    ws = await websockets.connect(WS_URL)
    await asyncio.wait_for(ws.recv(), timeout=10)
    return ws

async def create_task(title):
    ws = await ws_connect()
    mid = f"req-{int(time.time()*1000)}"
    await ws.send(json.dumps({"type": "tasks.create", "id": mid, "payload": {"title": f"{title}-{int(time.time())}"}}))
    while True:
        d = json.loads(await asyncio.wait_for(ws.recv(), timeout=10))
        if d.get("id") == mid:
            await ws.close()
            return d["payload"]["task"]["id"]

async def run_wait(task_id, agent_id, prompt, timeout_sec=300):
    ws = await ws_connect()
    await ws.send(json.dumps({"type": "tasks.subscribe", "id": "s", "payload": {"task_id": task_id}}))
    await ws.send(json.dumps({
        "type": "runs.start", "id": "r",
        "payload": {"task_id": task_id, "agent_id": agent_id, "mode": "task", "inputs": {"prompt": prompt}}
    }))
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

def generate_large_file(path, target_kb=80):
    lines = ["// Large application module\n"]
    for i in range(250):
        lines.append(f"/// Process item #{i}")
        lines.append(f"function processItem{i}(data) {{")
        lines.append(f'  const config = {{ id: {i}, name: "item_{i}", enabled: {str(i%2==0).lower()} }};')
        lines.append(f'  if (!data) throw new Error("Invalid data for item {i}");')
        lines.append(f"  return transform(data, config);")
        lines.append(f"}}\n")
    content = "\n".join(lines)
    while len(content.encode()) < target_kb * 1024:
        content += f"\n// Padding line {len(content)}\n"
    with open(path, "w") as f:
        f.write(content)
    return len(content.encode())

def get_stats(task_id):
    results = []
    for rd in sorted(glob.glob(f"{WORKSPACE}/tasks/{task_id}/.at/run/*/")):
        trace = os.path.join(rd, "trace.jsonl")
        if not os.path.exists(trace): continue
        total_in = total_out = model_calls = 0
        tools = []
        with open(trace) as f:
            for line in f:
                d = json.loads(line)
                et = d.get("event_type", "")
                if et == "tool_call_started":
                    algo = d.get("tail", {}).get("algorithm", {}).get("algo_id", "")
                    args = d.get("tail", {}).get("configuration", {}).get("arguments", {})
                    tools.append(f"{algo}{'(force)' if args.get('force') else ''}")
                if et == "model_call_completed":
                    model_calls += 1
                if et == "run_completed":
                    tu = d.get("head", {}).get("token_usage", {})
                    total_in = tu.get("input", 0)
                    total_out = tu.get("output", 0)
        if total_in > 0:
            results.append({"input": total_in, "output": total_out, "model_calls": model_calls,
                           "tools": tools, "force_count": sum(1 for t in tools if "force" in t)})
    return results

def get_summary_tokens_from_log():
    """Extract summary LLM token usage from at.log."""
    total_in = total_out = 0
    try:
        with open(f"{WORKSPACE}/at.log") as f:
            for line in f:
                if "[SummaryTokens]" in line:
                    import re
                    m = re.search(r'summary_input=(\d+) summary_output=(\d+)', line)
                    if m:
                        total_in += int(m.group(1))
                        total_out += int(m.group(2))
    except FileNotFoundError:
        pass
    return total_in, total_out

PROMPT = "Read app.js and give me a high-level overview of what this module does."

async def main():
    print("=" * 65)
    print("  A/B: Large File Overview (summary should be sufficient)")
    print("=" * 65)

    data = {}
    for enabled, label in [(True, "ON"), (False, "OFF")]:
        print(f"\n{'='*65}")
        print(f"  File History: {label}")
        print(f"{'='*65}")

        set_fh(enabled)
        restart()

        task_id = await create_task("overview-ab")
        task_dir = f"{WORKSPACE}/tasks/{task_id}"
        os.makedirs(task_dir, exist_ok=True)
        fsize = generate_large_file(os.path.join(task_dir, "app.js"))
        print(f"  Task: {task_id}, file: {fsize//1024}KB")

        # Run 1: first read
        print(f"\n  Run 1: First read")
        s = await run_wait(task_id, "test-agent", PROMPT)
        print(f"    Status: {s}")

        if enabled:
            print(f"    Waiting 60s for summaries...")
            await asyncio.sleep(60)

        # Run 2: second read (should use summary if FH ON)
        print(f"  Run 2: Second read")
        s = await run_wait(task_id, "test-agent", PROMPT)
        print(f"    Status: {s}")

        stats = get_stats(task_id)
        slm_in, slm_out = get_summary_tokens_from_log()
        data[label] = {"runs": stats, "slm_in": slm_in, "slm_out": slm_out}
        if len(stats) >= 2:
            r1, r2 = stats[0], stats[-1]
            print(f"\n  Run 1: {r1['input']:,} in / {r1['output']:,} out / {r1['model_calls']} calls / force={r1['force_count']}")
            print(f"  Run 2: {r2['input']:,} in / {r2['output']:,} out / {r2['model_calls']} calls / force={r2['force_count']}")
            if slm_in > 0:
                print(f"  Summary LLM: {slm_in:,} in / {slm_out:,} out")

    subprocess.run("pgrep -f 'target/release/at' | xargs kill 2>/dev/null", shell=True)

    # Comparison
    print(f"\n\n{'='*65}")
    print("  COMPARISON: Run 2 (second read)")
    print(f"{'='*65}")

    if "ON" in data and "OFF" in data and len(data["ON"]["runs"]) >= 2 and len(data["OFF"]["runs"]) >= 2:
        on_r2 = data["ON"]["runs"][-1]
        off_r2 = data["OFF"]["runs"][-1]
        on_slm_in = data["ON"]["slm_in"]
        on_slm_out = data["ON"]["slm_out"]
        savings = ((off_r2["input"] - on_r2["input"]) / off_r2["input"] * 100) if off_r2["input"] > 0 else 0

        print(f"\n  {'':25s} {'FH ON':>12s} {'FH OFF':>12s}")
        print(f"  {'-'*50}")
        print(f"  {'Main LLM input':25s} {on_r2['input']:>12,} {off_r2['input']:>12,}")
        print(f"  {'Main LLM output':25s} {on_r2['output']:>12,} {off_r2['output']:>12,}")
        print(f"  {'Model calls':25s} {on_r2['model_calls']:>12} {off_r2['model_calls']:>12}")
        print(f"  {'force=true calls':25s} {on_r2['force_count']:>12} {off_r2['force_count']:>12}")
        print(f"  {'-'*50}")
        print(f"  {'Summary LLM input':25s} {on_slm_in:>12,} {'0':>12s}")
        print(f"  {'Summary LLM output':25s} {on_slm_out:>12,} {'0':>12s}")
        print(f"\n  Main LLM token savings: {savings:.1f}%")
    else:
        print("  Incomplete data")

    print()

if __name__ == "__main__":
    asyncio.run(main())
