#!/usr/bin/env python3
"""E2E tests demonstrating File History advantages:
1. Large file token savings (before/after comparison)
2. Multi-agent delegate with file history injection
"""

import asyncio, json, os, sys, time, glob
sys.path.insert(0, '/tmp/pylibs')
import websockets

WS_URL = "ws://127.0.0.1:8089/ws"
WORKSPACE = "/home/v-zezhouwang/learn/artifacttrace"
SUMMARY_WAIT = 30  # seconds to wait for summary LLM

# ============================================================================
# Helpers
# ============================================================================

async def ws_connect():
    ws = await websockets.connect(WS_URL)
    await asyncio.wait_for(ws.recv(), timeout=10)
    return ws

async def create_task(title):
    ws = await ws_connect()
    msg_id = f"req-{int(time.time()*1000)}"
    unique_title = f"{title}-{int(time.time())}"
    await ws.send(json.dumps({"type": "tasks.create", "id": msg_id, "payload": {"title": unique_title}}))
    while True:
        data = json.loads(await asyncio.wait_for(ws.recv(), timeout=10))
        if data.get("id") == msg_id:
            await ws.close()
            if not data.get("success"):
                raise RuntimeError(f"Task creation failed: {data}")
            return data["payload"]["task"]["id"]

async def run_and_wait(task_id, agent_id, prompt, timeout_sec=180, max_retries=2):
    """Start a run and wait for completion. Retry on failure."""
    for attempt in range(max_retries + 1):
        ws = await ws_connect()
        sub_id = f"sub-{int(time.time()*1000)}"
        await ws.send(json.dumps({"type": "tasks.subscribe", "id": sub_id, "payload": {"task_id": task_id}}))
        run_id = f"run-{int(time.time()*1000)}"
        await ws.send(json.dumps({
            "type": "runs.start", "id": run_id,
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
                    if et == "run_completed":
                        status = "completed"
                        break
                    if et == "run_failed":
                        status = "failed"
                        break
            except asyncio.TimeoutError:
                continue
        await ws.close()
        if status == "completed":
            return status
        if attempt < max_retries:
            print(f"    Run {status}, retrying ({attempt+1}/{max_retries})...")
            await asyncio.sleep(5)
    return status

def get_run_tokens(task_id):
    """Extract token usage from each run's trace.jsonl. Returns list of (run_dir, input_tokens, output_tokens)."""
    results = []
    run_dirs = sorted(glob.glob(f"{WORKSPACE}/tasks/{task_id}/.at/run/*/"))
    for rd in run_dirs:
        trace = os.path.join(rd, "trace.jsonl")
        if not os.path.exists(trace):
            continue
        total_input = 0
        total_output = 0
        with open(trace) as f:
            for line in f:
                if not line.strip():
                    continue
                d = json.loads(line)
                if d.get("event_type") == "run_completed":
                    tu = d.get("head", {}).get("token_usage", {})
                    total_input = tu.get("input", 0)
                    total_output = tu.get("output", 0)
        results.append((os.path.basename(rd), total_input, total_output))
    return results

def check_trace_for_history(task_id):
    """Check if any trace contains file history interception."""
    run_dirs = sorted(glob.glob(f"{WORKSPACE}/tasks/{task_id}/.at/run/*/"))
    for rd in reversed(run_dirs):
        trace = os.path.join(rd, "trace.jsonl")
        if os.path.exists(trace):
            with open(trace) as f:
                content = f.read()
            if "has_history" in content or "Previous agents" in content:
                return True, os.path.basename(rd)
    return False, None

def find_jsonl(task_id):
    results = []
    for p in [f"{WORKSPACE}/tasks/{task_id}/.at/file_history/**/*.jsonl",
              f"{WORKSPACE}/tasks/{task_id}/tasks/{task_id}/.at/file_history/**/*.jsonl"]:
        results.extend(glob.glob(p, recursive=True))
    return results

def generate_large_file(path, target_kb=50):
    """Generate a realistic large code file."""
    lines = []
    lines.append("// Large application configuration and utility module")
    lines.append("// Auto-generated for testing purposes\n")

    # Generate realistic-looking code content
    for i in range(200):
        lines.append(f"/// Process item #{i} in the data pipeline.")
        lines.append(f"/// This function handles validation, transformation, and storage.")
        lines.append(f"function processItem{i}(data) {{")
        lines.append(f'  const config = {{ id: {i}, name: "item_{i}", enabled: {str(i % 2 == 0).lower()}, priority: {i % 5} }};')
        lines.append(f'  if (!data || !data.value) {{ throw new Error("Invalid data for item {i}"); }}')
        lines.append(f"  const result = transform(data, config);")
        lines.append(f'  logger.info(`Processed item {i}: ${{result.status}}`);')
        lines.append(f"  return {{ ...result, processedAt: Date.now(), configId: {i} }};")
        lines.append(f"}}\n")

    content = "\n".join(lines)
    # Pad if needed
    while len(content.encode()) < target_kb * 1024:
        content += f"\n// Additional configuration line: {len(content)}\n"

    with open(path, "w") as f:
        f.write(content)
    return len(content.encode())

# ============================================================================
# Test 1: Large File Token Savings
# ============================================================================

async def test_large_file_token_savings():
    print("=" * 60)
    print("TEST 1: Large File Token Savings Comparison")
    print("=" * 60)

    task_id = await create_task("advantage-token-test")
    task_dir = f"{WORKSPACE}/tasks/{task_id}"
    os.makedirs(task_dir, exist_ok=True)

    # Generate large file
    file_path = os.path.join(task_dir, "app.js")
    file_size = generate_large_file(file_path)
    print(f"\nTask: {task_id}")
    print(f"File: app.js ({file_size // 1024}KB)")

    # Run 1: First read (no history)
    print(f"\n--- Run 1: First read (no history) ---")
    status = await run_and_wait(task_id, "test-agent",
        "Read app.js and give me a high-level overview of what this module does.")
    print(f"  Status: {status}")
    if status != "completed":
        print("  ABORT: Run 1 failed")
        return None

    # Wait for summary generation
    print(f"  Waiting {SUMMARY_WAIT}s for summary LLM...")
    await asyncio.sleep(SUMMARY_WAIT)

    # Verify JSONL created
    jsonl = find_jsonl(task_id)
    if not jsonl:
        print("  Waiting 30s more...")
        await asyncio.sleep(30)
        jsonl = find_jsonl(task_id)

    if jsonl:
        print(f"  File history created: {os.path.basename(jsonl[0])}")
    else:
        print("  WARNING: No file history JSONL found (summary may still be generating)")

    # Run 2: Second read (with history)
    print(f"\n--- Run 2: Second read (with history) ---")
    status = await run_and_wait(task_id, "test-agent",
        "Read app.js and give me a high-level overview of what this module does.")
    print(f"  Status: {status}")
    if status != "completed":
        print("  ABORT: Run 2 failed")
        return None

    # Compare tokens
    tokens = get_run_tokens(task_id)
    print(f"\n--- Token Comparison ---")

    # Filter to only completed runs (skip retries with 0 tokens)
    valid_runs = [(name, inp, out) for name, inp, out in tokens if inp > 0]

    if len(valid_runs) >= 2:
        run1_name, run1_input, run1_output = valid_runs[0]
        run2_name, run2_input, run2_output = valid_runs[-1]  # Last completed run

        print(f"  Run 1 ({run1_name}): {run1_input:,} input tokens, {run1_output:,} output tokens")
        print(f"  Run 2 ({run2_name}): {run2_input:,} input tokens, {run2_output:,} output tokens")

        if run1_input > 0:
            savings = (1 - run2_input / run1_input) * 100
            print(f"\n  Token savings: {savings:.1f}%")
            if savings > 50:
                print(f"  PASS: Significant token reduction achieved!")
            elif savings > 0:
                print(f"  PARTIAL: Some token reduction ({savings:.1f}%)")
            else:
                print(f"  INFO: No reduction (history interception may not have triggered)")
        return savings if run1_input > 0 else 0
    else:
        print(f"  Only {len(valid_runs)} valid runs found, cannot compare")
        for name, inp, out in tokens:
            print(f"    {name}: {inp} input, {out} output")
        return None

    # Also check if interception happened
    found, run_name = check_trace_for_history(task_id)
    if found:
        print(f"  History interception confirmed in {run_name}")

# ============================================================================
# Test 2: Multi-Agent Delegate
# ============================================================================

async def test_delegate_file_history():
    print("\n" + "=" * 60)
    print("TEST 2: Multi-Agent Delegate with File History")
    print("=" * 60)

    task_id = await create_task("advantage-delegate-test")
    task_dir = f"{WORKSPACE}/tasks/{task_id}"
    os.makedirs(task_dir, exist_ok=True)

    # Create a data file
    file_path = os.path.join(task_dir, "report.txt")
    generate_large_file(file_path, target_kb=30)
    print(f"\nTask: {task_id}")
    print(f"File: report.txt (~30KB)")

    # Step 1: Coordinator reads file
    print(f"\n--- Step 1: Coordinator reads file ---")
    status = await run_and_wait(task_id, "coordinator",
        "Read report.txt and summarize what you see.")
    print(f"  Status: {status}")
    if status != "completed":
        print("  ABORT: Coordinator run failed")
        return False, False

    # Wait for summary generation
    print(f"  Waiting {SUMMARY_WAIT}s for summary LLM...")
    await asyncio.sleep(SUMMARY_WAIT)

    # Verify file history exists
    jsonl = find_jsonl(task_id)
    if not jsonl:
        print("  Waiting 30s more for summary...")
        await asyncio.sleep(30)
        jsonl = find_jsonl(task_id)

    if jsonl:
        print(f"  Coordinator's file history created: {os.path.basename(jsonl[0])}")
    else:
        print(f"  WARNING: No file history created")

    # Step 2: Manually start worker with run_mode=delegate + parent_agent_id=coordinator
    print(f"\n--- Step 2: Worker run with delegate mode ---")
    ws = await ws_connect()
    sub_id = f"sub-{int(time.time()*1000)}"
    await ws.send(json.dumps({"type": "tasks.subscribe", "id": sub_id, "payload": {"task_id": task_id}}))
    run_id = f"run-{int(time.time()*1000)}"
    await ws.send(json.dumps({
        "type": "runs.start", "id": run_id,
        "payload": {
            "task_id": task_id,
            "agent_id": "worker",
            "mode": "task",
            "run_mode": "delegate",
            "parent_agent_id": "coordinator",
            "depth": 1,
            "inputs": {"prompt": "Read report.txt and tell me how many functions are defined."}
        }
    }))

    start = time.time()
    status = "timeout"
    while time.time() - start < 180:
        try:
            raw = await asyncio.wait_for(ws.recv(), timeout=5)
            d = json.loads(raw)
            if d.get("type") == "run.event":
                et = d.get("payload", {}).get("event_type", "")
                if et == "run_completed":
                    status = "completed"
                    break
                if et == "run_failed":
                    status = "failed"
                    break
        except asyncio.TimeoutError:
            continue
    await ws.close()
    print(f"  Status: {status}")

    # Check logs for file history injection
    inject_found = False
    try:
        with open(f"{WORKSPACE}/at.log") as f:
            for line in f:
                if "Injected file history from parent agent" in line and "coordinator" in line:
                    inject_found = True
                    break
    except FileNotFoundError:
        pass

    print(f"\n--- Results ---")
    print(f"  File history injection to worker: {'PASS' if inject_found else 'NOT DETECTED'}")

    # Check if worker's trace has history interception
    worker_interception = False
    run_dirs = sorted(glob.glob(f"{WORKSPACE}/tasks/{task_id}/.at/run/*/"))
    for rd in reversed(run_dirs):
        trace = os.path.join(rd, "trace.jsonl")
        if os.path.exists(trace):
            with open(trace) as f:
                content = f.read()
            if "has_history" in content or "Previous agents" in content:
                worker_interception = True
                print(f"  Worker received history interception: PASS (in {os.path.basename(rd)})")
                break

    if not worker_interception:
        print(f"  Worker history interception: NOT DETECTED")

    # Token comparison: coordinator vs worker
    tokens = get_run_tokens(task_id)
    valid = [(n, i, o) for n, i, o in tokens if i > 0]
    if len(valid) >= 2:
        coord_name, coord_input, _ = valid[0]
        work_name, work_input, _ = valid[-1]
        print(f"\n  Coordinator ({coord_name}): {coord_input:,} input tokens")
        print(f"  Worker ({work_name}): {work_input:,} input tokens")
        if coord_input > 0:
            savings = (1 - work_input / coord_input) * 100
            print(f"  Worker token savings vs coordinator: {savings:.1f}%")

    return inject_found, worker_interception

# ============================================================================
# Main
# ============================================================================

async def main():
    print("\n" + "#" * 60)
    print("#  File History Advantage Demonstration")
    print("#" * 60 + "\n")

    # Test 1
    savings = await test_large_file_token_savings()

    # Test 2
    inject_found, worker_interception = await test_delegate_file_history()

    # Final summary
    print("\n" + "=" * 60)
    print("FINAL SUMMARY")
    print("=" * 60)
    if savings is not None:
        print(f"  Token savings on large file: {savings:.1f}%")
    else:
        print(f"  Token savings: Could not measure")
    print(f"  Delegate file history injection: {'PASS' if inject_found else 'FAIL'}")
    print(f"  Worker history interception: {'PASS' if worker_interception else 'FAIL'}")
    print("=" * 60)

if __name__ == "__main__":
    asyncio.run(main())
