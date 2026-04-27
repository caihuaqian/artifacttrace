#!/usr/bin/env python3
"""Test WebSocket terminal endpoint"""

import asyncio
import json
import sys

try:
    import websockets
except ImportError:
    print("Installing websockets...")
    import subprocess
    subprocess.run(["pip3", "install", "websockets"], check=True)
    import websockets

async def test_terminal_ws(tool_context_id: str):
    url = f"ws://localhost:8080/ws/terminal/{tool_context_id}"
    print(f"Connecting to: {url}")

    try:
        async with websockets.connect(url) as ws:
            print("Connected!")

            # Receive messages for up to 5 seconds
            try:
                while True:
                    msg = await asyncio.wait_for(ws.recv(), timeout=5.0)
                    print(f"\nReceived: {msg[:500]}...")  # Truncate long messages

                    # Parse JSON
                    try:
                        data = json.loads(msg)
                        print(f"  Type: {data.get('type')}")
                        if data.get('encoding') == 'base64' and data.get('data'):
                            import base64
                            decoded = base64.b64decode(data['data'])
                            print(f"  Decoded data ({len(decoded)} bytes):")
                            # Print first 200 bytes as string (may contain ANSI codes)
                            print(f"  {decoded[:200]}")
                    except json.JSONDecodeError:
                        print(f"  Raw: {msg[:100]}")

            except asyncio.TimeoutError:
                print("\nTimeout - no more messages received")

    except Exception as e:
        print(f"Error: {e}")

if __name__ == "__main__":
    tool_context_id = sys.argv[1] if len(sys.argv) > 1 else "tc_fbeca29f-c714-4303-9699-d9b811f66ca3"
    asyncio.run(test_terminal_ws(tool_context_id))