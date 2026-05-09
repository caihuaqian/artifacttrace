#!/usr/bin/env python3
"""
写入 trace.jsonl 事件

TraceEvent 格式遵循 ArtifactTrace 的 DPML 模型设计。
主要事件类型：model_call_started, model_call_completed, model_call_failed

用法:
    # 在 runner.sh 中作为 heredoc 使用:
    python3 << 'PYEOF'
    import sys
    sys.path.insert(0, "$SCRIPT_DIR")
    from write_trace_events import write_model_call_events

    write_model_call_events(
        event_type="completed",
        model_call_id="$MODEL_CALL_ID",
        prompt="$PROMPT",
        reply_content="$REPLY",
        thinking_content="$THINKING",
        algo_type="kimi_chat",
        session_id="$SESSION_ID"
    )
    PYEOF

    # 或直接执行写入失败事件:
    python3 write_trace_events.py --failed --model-call-id "xxx" --error "timeout"
"""

import json
import os
import uuid
import argparse
from typing import Optional, List, Dict, Any


def get_timestamp() -> int:
    """获取当前时间戳（毫秒）"""
    import time
    return int(time.time() * 1000)


def write_model_call_started(
    model_call_id: str,
    prompt: str,
    algo_type: str = "external_call",
    algo_id: str = "unknown",
    session_id: Optional[str] = None,
    has_thinking: bool = False,
    run_id: Optional[str] = None,
    agent_id: Optional[str] = None,
    trace_file: Optional[str] = None,
    timestamp: Optional[int] = None,
) -> Dict[str, Any]:
    """
    写入 model_call_started 事件

    Args:
        model_call_id: 模型调用 ID
        prompt: 发送给模型的提示词
        algo_type: 算法类型（默认 external_call）
        algo_id: 算法 ID（如 kimi_chat, opl_chat, claude_local）
        session_id: 外部 session ID
        has_thinking: 是否包含思维链
        run_id: Run ID（默认从环境变量读取）
        agent_id: Agent ID（默认从环境变量读取）
        trace_file: trace.jsonl 路径（默认从环境变量读取）
        timestamp: 时间戳（默认当前时间）

    Returns:
        生成的事件字典
    """
    if run_id is None:
        run_id = os.environ.get("RUN_ID", "")
    if agent_id is None:
        agent_id = os.environ.get("AGENT_ID", "")
    if trace_file is None:
        trace_file = os.environ.get("RUN_DIR", "") + "/trace.jsonl"
    if timestamp is None:
        timestamp = get_timestamp()

    event_id = str(uuid.uuid4())

    event = {
        "event_id": event_id,
        "event_type": "model_call_started",
        "timestamp": timestamp,
        "run_id": run_id,
        "agent_id": agent_id,
        "model_call_id": model_call_id,
        "tail": {
            "inputs": [
                {
                    "data_type": "user_input",
                    "data_id": run_id,
                    "ref_type": "prompt_injection",
                    "size": len(prompt),
                    "content": prompt,
                }
            ],
            "algorithm": {"algo_type": algo_type, "algo_id": algo_id},
            "configuration": {"session_id": session_id, "has_thinking": has_thinking},
        },
    }

    with open(trace_file, "a") as f:
        f.write(json.dumps(event, ensure_ascii=False) + "\n")

    return event


def write_model_call_completed(
    model_call_id: str,
    reply_content: str,
    thinking_content: Optional[str] = None,
    start_timestamp: Optional[int] = None,
    algo_type: str = "external_call",
    algo_id: str = "unknown",
    session_id: Optional[str] = None,
    run_id: Optional[str] = None,
    agent_id: Optional[str] = None,
    trace_file: Optional[str] = None,
    timestamp: Optional[int] = None,
) -> Dict[str, Any]:
    """
    写入 model_call_completed 事件

    Args:
        model_call_id: 模型调用 ID（需与 started 事件一致）
        reply_content: 模型回复内容
        thinking_content: 思维链内容（如有）
        start_timestamp: 开始时间戳（用于计算 duration）
        algo_type: 算法类型
        algo_id: 算法 ID
        session_id: 外部 session ID
        run_id: Run ID
        agent_id: Agent ID
        trace_file: trace.jsonl 路径
        timestamp: 结束时间戳

    Returns:
        生成的事件字典
    """
    if run_id is None:
        run_id = os.environ.get("RUN_ID", "")
    if agent_id is None:
        agent_id = os.environ.get("AGENT_ID", "")
    if trace_file is None:
        trace_file = os.environ.get("RUN_DIR", "") + "/trace.jsonl"
    if timestamp is None:
        timestamp = get_timestamp()

    event_id = str(uuid.uuid4())
    duration_ms = 0
    if start_timestamp:
        duration_ms = timestamp - start_timestamp

    # 构建 outputs 数组
    outputs = []

    # 如果有思维链，添加思维链输出
    if thinking_content:
        outputs.append(
            {
                "data_type": "thinking_chain",
                "data_id": model_call_id + "_thinking",
                "ref_type": "context_pass",
                "size": len(thinking_content),
                "content": thinking_content,
            }
        )

    # 添加回复内容输出
    outputs.append(
        {
            "data_type": "text",
            "data_id": model_call_id,
            "ref_type": "context_pass",
            "size": len(reply_content),
            "content": reply_content,
        }
    )

    event = {
        "event_id": event_id,
        "event_type": "model_call_completed",
        "timestamp": timestamp,
        "run_id": run_id,
        "agent_id": agent_id,
        "model_call_id": model_call_id,
        "tail": {
            "inputs": [],
            "algorithm": {"algo_type": algo_type, "algo_id": algo_id},
            "configuration": {"session_id": session_id, "has_thinking": bool(thinking_content)},
        },
        "head": {
            "outputs": outputs,
            "status": "success",
            "duration_ms": duration_ms,
        },
    }

    with open(trace_file, "a") as f:
        f.write(json.dumps(event, ensure_ascii=False) + "\n")

    return event


def write_model_call_failed(
    model_call_id: str,
    error_message: str,
    start_timestamp: Optional[int] = None,
    algo_type: str = "external_call",
    algo_id: str = "unknown",
    session_id: Optional[str] = None,
    run_id: Optional[str] = None,
    agent_id: Optional[str] = None,
    trace_file: Optional[str] = None,
    timestamp: Optional[int] = None,
) -> Dict[str, Any]:
    """
    写入 model_call_failed 事件

    Args:
        model_call_id: 模型调用 ID
        error_message: 错误信息
        start_timestamp: 开始时间戳
        algo_type: 算法类型
        algo_id: 算法 ID
        session_id: 外部 session ID
        run_id: Run ID
        agent_id: Agent ID
        trace_file: trace.jsonl 路径
        timestamp: 结束时间戳

    Returns:
        生成的事件字典
    """
    if run_id is None:
        run_id = os.environ.get("RUN_ID", "")
    if agent_id is None:
        agent_id = os.environ.get("AGENT_ID", "")
    if trace_file is None:
        trace_file = os.environ.get("RUN_DIR", "") + "/trace.jsonl"
    if timestamp is None:
        timestamp = get_timestamp()

    event_id = str(uuid.uuid4())
    duration_ms = 0
    if start_timestamp:
        duration_ms = timestamp - start_timestamp

    event = {
        "event_id": event_id,
        "event_type": "model_call_failed",
        "timestamp": timestamp,
        "run_id": run_id,
        "agent_id": agent_id,
        "model_call_id": model_call_id,
        "tail": {
            "inputs": [],
            "algorithm": {"algo_type": algo_type, "algo_id": algo_id},
            "configuration": {"session_id": session_id},
        },
        "head": {
            "outputs": [],
            "status": "failed",
            "duration_ms": duration_ms,
            "error": error_message,
        },
    }

    with open(trace_file, "a") as f:
        f.write(json.dumps(event, ensure_ascii=False) + "\n")

    return event


def write_model_call_events(
    event_type: str,
    model_call_id: str,
    prompt: Optional[str] = None,
    reply_content: Optional[str] = None,
    thinking_content: Optional[str] = None,
    error_message: Optional[str] = None,
    start_timestamp: Optional[int] = None,
    algo_type: str = "external_call",
    algo_id: str = "unknown",
    session_id: Optional[str] = None,
) -> List[Dict[str, Any]]:
    """
    根据事件类型写入相应的 trace 事件

    Args:
        event_type: "started", "completed", 或 "failed"
        model_call_id: 模型调用 ID
        prompt: 提示词（started 时需要）
        reply_content: 回复内容（completed 时需要）
        thinking_content: 思维链内容（completed 时可选）
        error_message: 错误信息（failed 时需要）
        start_timestamp: 开始时间戳
        algo_type: 算法类型
        algo_id: 算法 ID
        session_id: Session ID

    Returns:
        生成的事件列表
    """
    events = []

    if event_type == "started":
        events.append(
            write_model_call_started(
                model_call_id=model_call_id,
                prompt=prompt or "",
                algo_type=algo_type,
                algo_id=algo_id,
                session_id=session_id,
            )
        )
    elif event_type == "completed":
        events.append(
            write_model_call_completed(
                model_call_id=model_call_id,
                reply_content=reply_content or "",
                thinking_content=thinking_content,
                start_timestamp=start_timestamp,
                algo_type=algo_type,
                algo_id=algo_id,
                session_id=session_id,
            )
        )
    elif event_type == "failed":
        events.append(
            write_model_call_failed(
                model_call_id=model_call_id,
                error_message=error_message or "unknown error",
                start_timestamp=start_timestamp,
                algo_type=algo_type,
                algo_id=algo_id,
                session_id=session_id,
            )
        )

    return events


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description="写入 trace.jsonl 事件")
    parser.add_argument("--started", action="store_true", help="写入 started 事件")
    parser.add_argument("--completed", action="store_true", help="写入 completed 事件")
    parser.add_argument("--failed", action="store_true", help="写入 failed 事件")
    parser.add_argument("--model-call-id", required=True, help="模型调用 ID")
    parser.add_argument("--prompt", help="提示词内容")
    parser.add_argument("--reply", help="回复内容")
    parser.add_argument("--thinking", help="思维链内容")
    parser.add_argument("--error", help="错误信息")
    parser.add_argument("--start-ts", type=int, help="开始时间戳")
    parser.add_argument("--algo-type", default="external_call", help="算法类型")
    parser.add_argument("--algo-id", default="unknown", help="算法 ID")
    parser.add_argument("--session-id", help="Session ID")

    args = parser.parse_args()

    if args.started:
        write_model_call_started(
            model_call_id=args.model_call_id,
            prompt=args.prompt or "",
            algo_type=args.algo_type,
            algo_id=args.algo_id,
            session_id=args.session_id,
        )
        print("Written model_call_started event")
    elif args.completed:
        write_model_call_completed(
            model_call_id=args.model_call_id,
            reply_content=args.reply or "",
            thinking_content=args.thinking,
            start_timestamp=args.start_ts,
            algo_type=args.algo_type,
            algo_id=args.algo_id,
            session_id=args.session_id,
        )
        print("Written model_call_completed event")
    elif args.failed:
        write_model_call_failed(
            model_call_id=args.model_call_id,
            error_message=args.error or "unknown error",
            start_timestamp=args.start_ts,
            algo_type=args.algo_type,
            algo_id=args.algo_id,
            session_id=args.session_id,
        )
        print("Written model_call_failed event")
    else:
        parser.print_help()