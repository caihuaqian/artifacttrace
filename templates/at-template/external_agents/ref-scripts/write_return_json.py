#!/usr/bin/env python3
"""
写入 return.json 输出文件

return.json 是 runner.sh 执行完成后必须输出的文件，
告知框架执行结果。

用法:
    # 在 runner.sh 中作为 heredoc 使用:
    python3 << 'PYEOF'
    import sys
    sys.path.insert(0, "$SCRIPT_DIR")
    from write_return_json import write_return_json

    write_return_json(
        status="completed",
        summary="已完成任务",
        full_message_path="output/full_message.md",
        session_id="$SESSION_ID"
    )
    PYEOF

    # 或直接执行:
    python3 write_return_json.py --completed --summary "任务完成"
"""

import json
import os
import argparse
from typing import Optional, Dict, Any


def write_return_json(
    status: str,
    summary: Optional[str] = None,
    full_message_path: Optional[str] = None,
    file_updates_path: Optional[str] = None,
    artifacts_dir: Optional[str] = None,
    next_action_hint: Optional[str] = None,
    session_id: Optional[str] = None,
    error: Optional[str] = None,
    run_id: Optional[str] = None,
    agent_id: Optional[str] = None,
    output_dir: Optional[str] = None,
) -> Dict[str, Any]:
    """
    写入 return.json 文件

    Args:
        status: 执行状态，可选值:
            - completed: 执行完成
            - failed: 执行失败
            - running: 仍在运行
            - blocked: 遇到阻塞
            - takeover_ready: 已生成接管入口
            - timeout: 超时
        summary: 执行摘要（简短描述）
        full_message_path: 完整回复文件路径（相对于 output_dir）
        file_updates_path: 文件变更记录路径
        artifacts_dir: 产物目录路径
        next_action_hint: 下一步建议
        session_id: Session ID（用于后续调用）
        error: 错误信息（status 为 failed 时）
        run_id: Run ID（默认从环境变量读取）
        agent_id: Agent ID（默认从环境变量读取）
        output_dir: 输出目录（默认从环境变量读取）

    Returns:
        生成的 return.json 内容字典
    """
    if run_id is None:
        run_id = os.environ.get("RUN_ID", "")
    if agent_id is None:
        agent_id = os.environ.get("AGENT_ID", "")
    if output_dir is None:
        output_dir = os.environ.get("OUTPUT_DIR", "")

    data = {
        "runId": run_id,
        "agentId": agent_id,
        "status": status,
    }

    if session_id:
        data["sessionId"] = session_id
    if summary:
        data["summary"] = summary
    if full_message_path:
        data["fullMessagePath"] = full_message_path
    if file_updates_path:
        data["fileUpdatesPath"] = file_updates_path
    if artifacts_dir:
        data["artifactsDir"] = artifacts_dir
    if next_action_hint:
        data["nextActionHint"] = next_action_hint
    if error:
        data["error"] = error

    output_path = os.path.join(output_dir, "return.json")
    with open(output_path, "w") as f:
        json.dump(data, f, ensure_ascii=False, indent=2)

    return data


def write_custom_env_vars(
    env_vars: Dict[str, str],
    output_dir: Optional[str] = None,
) -> str:
    """
    写入 custom_env_vars.sh 文件（init 命令时使用）

    Args:
        env_vars: 需要持久化的环境变量字典
            通常包含 SESSION_ID 和其他用户自定义变量
        output_dir: 输出目录

    Returns:
        生成的文件路径
    """
    if output_dir is None:
        output_dir = os.environ.get("OUTPUT_DIR", "")

    output_path = os.path.join(output_dir, "custom_env_vars.sh")

    lines = ["#!/bin/bash", "# custom_env_vars.sh - 由 runner.sh init 生成"]
    for key, value in env_vars.items():
        lines.append(f"export {key}=\"{value}\"")

    with open(output_path, "w") as f:
        f.write("\n".join(lines) + "\n")

    return output_path


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description="写入 return.json")
    parser.add_argument(
        "--status",
        choices=["completed", "failed", "running", "blocked", "takeover_ready", "timeout"],
        required=True,
        help="执行状态",
    )
    parser.add_argument("--summary", help="执行摘要")
    parser.add_argument("--full-message", help="完整回复路径")
    parser.add_argument("--file-updates", help="文件变更路径")
    parser.add_argument("--artifacts", help="产物目录路径")
    parser.add_argument("--next-action", help="下一步建议")
    parser.add_argument("--session-id", help="Session ID")
    parser.add_argument("--error", help="错误信息")

    # 快捷参数
    parser.add_argument("--completed", action="store_true", help="标记为完成")
    parser.add_argument("--failed", action="store_true", help="标记为失败")

    args = parser.parse_args()

    status = args.status
    if args.completed:
        status = "completed"
    elif args.failed:
        status = "failed"

    data = write_return_json(
        status=status,
        summary=args.summary,
        full_message_path=args.full_message,
        file_updates_path=args.file_updates,
        artifacts_dir=args.artifacts,
        next_action_hint=args.next_action,
        session_id=args.session_id,
        error=args.error,
    )

    print(f"Written return.json: {json.dumps(data, ensure_ascii=False)}")