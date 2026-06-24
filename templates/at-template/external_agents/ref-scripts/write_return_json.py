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
        message="已完成任务",
        duration_ms=1200,
        model_call_id="$MODEL_CALL_ID",
        session_id="$SESSION_ID"
    )
    PYEOF

    # 或直接执行:
    python3 write_return_json.py --completed --message "任务完成" --duration-ms 1200
"""

import json
import os
import argparse
from typing import Optional, Dict, Any


VALID_RETURN_STATUSES = ("completed", "failed", "takeover_ready")


def write_return_json(
    status: str,
    message: Optional[str] = None,
    duration_ms: int = 0,
    session_id: Optional[str] = None,
    model_call_id: Optional[str] = None,
    reply_content: Optional[str] = None,
    takeover_type: Optional[str] = None,
    takeover_command: Optional[str] = None,
    takeover_url: Optional[str] = None,
    session_status: Optional[str] = None,
    last_run_id: Optional[str] = None,
    can_takeover: Optional[bool] = None,
    error: Optional[str] = None,
    run_id: Optional[str] = None,
    output_dir: Optional[str] = None,
) -> Dict[str, Any]:
    """
    写入 return.json 文件

    Args:
        status: 执行状态，可选值:
            - completed: 执行完成
            - failed: 执行失败
            - takeover_ready: 已生成接管入口
        message: 执行摘要（简短描述），与 runner.sh 当前输出保持一致
        duration_ms: 执行耗时，毫秒
        session_id: Session ID（用于后续调用）
        model_call_id: 模型调用 ID（send/update-context 时使用）
        reply_content: 回复正文（send/update-context 可选冗余字段）
        takeover_type: 接管类型，cli 或 web
        takeover_command: CLI 接管命令
        takeover_url: Web 接管 URL
        session_status: status 命令返回的 session 状态
        last_run_id: 最近一次 run ID
        can_takeover: 是否可接管
        error: 错误信息（status 为 failed 时）
        run_id: Run ID（默认从环境变量读取）
        output_dir: 输出目录（默认从环境变量读取）

    Returns:
        生成的 return.json 内容字典
    """
    if run_id is None:
        run_id = os.environ.get("RUN_ID", "")
    if output_dir is None:
        output_dir = os.environ.get("OUTPUT_DIR", "")
    if session_id is None:
        session_id = os.environ.get("SESSION_ID", "")
    if status not in VALID_RETURN_STATUSES:
        raise ValueError(f"invalid status: {status!r}; expected one of {', '.join(VALID_RETURN_STATUSES)}")

    data = {
        "runId": run_id,
        "sessionId": session_id,
        "status": status,
        "message": message or "",
        "duration_ms": duration_ms,
    }

    if model_call_id:
        data["modelCallId"] = model_call_id
    if reply_content:
        data["replyContent"] = reply_content
    if takeover_type:
        data["takeoverType"] = takeover_type
    if takeover_command:
        data["takeoverCommand"] = takeover_command
    if takeover_url:
        data["takeoverUrl"] = takeover_url
    if session_status:
        data["sessionStatus"] = session_status
    if last_run_id:
        data["lastRunId"] = last_run_id
    if can_takeover is not None:
        data["canTakeover"] = can_takeover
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
        choices=VALID_RETURN_STATUSES,
        required=False,
        help="执行状态",
    )
    parser.add_argument("--message", default="", help="简要描述")
    parser.add_argument("--duration-ms", type=int, default=0, help="执行耗时（毫秒）")
    parser.add_argument("--session-id", help="Session ID")
    parser.add_argument("--model-call-id", help="模型调用 ID")
    parser.add_argument("--reply-content", help="回复正文（可选冗余字段）")
    parser.add_argument("--takeover-type", choices=["cli", "web"], help="接管类型")
    parser.add_argument("--takeover-command", help="CLI 接管命令")
    parser.add_argument("--takeover-url", help="Web 接管 URL")
    parser.add_argument("--session-status", help="Session 状态")
    parser.add_argument("--last-run-id", help="最近一次 Run ID")
    parser.add_argument("--can-takeover", action="store_true", help="标记为可接管")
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
    if not status:
        parser.error("--status is required unless --completed or --failed is used")

    data = write_return_json(
        status=status,
        message=args.message,
        duration_ms=args.duration_ms,
        session_id=args.session_id,
        model_call_id=args.model_call_id,
        reply_content=args.reply_content,
        takeover_type=args.takeover_type,
        takeover_command=args.takeover_command,
        takeover_url=args.takeover_url,
        session_status=args.session_status,
        last_run_id=args.last_run_id,
        can_takeover=args.can_takeover if args.can_takeover else None,
        error=args.error,
    )

    print(f"Written return.json: {json.dumps(data, ensure_ascii=False)}")
