#!/usr/bin/env python3
"""
解析 injection_plan.json 并加载文件内容

用法:
    # 在 runner.sh 中作为 heredoc 使用:
    python3 << 'PYEOF'
    import sys
    sys.path.insert(0, "$SCRIPT_DIR")
    from load_injection_plan import load_files_inline, get_upload_files

    # inline 方式加载（用于嵌入到提示词）
    content = load_files_inline()
    print(content)
    PYEOF

    # 或直接执行获取上传文件列表:
    python3 load_injection_plan.py --upload-list
"""

import json
import os
import argparse

DEFAULT_TRUNCATE_SIZE = 5000
DEFAULT_TRUNCATE_HEAD = 2500
DEFAULT_TRUNCATE_TAIL = 2500
UPLOAD_SIZE_THRESHOLD = 10240  # 10KB


def load_files_inline(
    plan_path: str = None,
    cwd: str = None,
    truncate_size: int = DEFAULT_TRUNCATE_SIZE,
    truncate_head: int = DEFAULT_TRUNCATE_HEAD,
    truncate_tail: int = DEFAULT_TRUNCATE_TAIL,
) -> str:
    """
    从 injection_plan.json 加载文件内容，以 inline 方式输出

    Args:
        plan_path: injection_plan.json 的路径，默认从环境变量 INJECTION_PLAN_FILE 读取
        cwd: 工作目录，默认从环境变量 CWD 读取
        truncate_size: 大文件截断阈值
        truncate_head: 截断后保留的头部大小
        truncate_tail: 截断后保留的尾部大小

    Returns:
        格式化的文件内容字符串，如:
        【TASK.md】
        任务内容...

        【src/main.rs】
        文件内容...
    """
    if plan_path is None:
        plan_path = os.environ.get("INJECTION_PLAN_FILE", "")
    if cwd is None:
        cwd = os.environ.get("CWD", "")

    if not plan_path or not os.path.exists(plan_path):
        return ""

    with open(plan_path) as f:
        plan = json.load(f)

    output_parts = []

    # 处理 task_items
    for item in plan.get("task_items", []):
        if item.get("inject_mode") == "none":
            continue
        content = _load_file(item["path"], cwd, truncate_size, truncate_head, truncate_tail)
        if content:
            output_parts.append(f"【{item['path']}】\n{content}")

    # 处理 working_items
    for item in plan.get("working_items", []):
        if item.get("inject_mode") == "none":
            continue
        content = _load_file(item["path"], cwd, truncate_size, truncate_head, truncate_tail)
        if content:
            output_parts.append(f"【{item['path']}】\n{content}")

    # 处理 manual_items（用户手动添加的文件）
    for item in plan.get("manual_items", []):
        content = _load_file(item["path"], cwd, truncate_size, truncate_head, truncate_tail)
        if content:
            output_parts.append(f"【{item['path']} - 手动添加】\n{content}")

    return "\n\n".join(output_parts)


def get_upload_files(
    plan_path: str = None,
    cwd: str = None,
    size_threshold: int = UPLOAD_SIZE_THRESHOLD,
) -> list:
    """
    从 injection_plan.json 获取需要上传的大文件列表

    只返回 inject_mode == "full" 且文件大小超过阈值（默认10KB）的文件

    Args:
        plan_path: injection_plan.json 的路径
        cwd: 工作目录
        size_threshold: 文件大小阈值（字节）

    Returns:
        需要上传的文件绝对路径列表
    """
    if plan_path is None:
        plan_path = os.environ.get("INJECTION_PLAN_FILE", "")
    if cwd is None:
        cwd = os.environ.get("CWD", "")

    if not plan_path or not os.path.exists(plan_path):
        return []

    with open(plan_path) as f:
        plan = json.load(f)

    upload_files = []

    # 收集所有需要上传的文件
    for category in ["task_items", "working_items", "manual_items"]:
        for item in plan.get(category, []):
            if item.get("inject_mode") != "full":
                continue
            path = item["path"]
            full_path = os.path.join(cwd, path) if not path.startswith("/") else path
            try:
                size = os.path.getsize(full_path)
                if size > size_threshold:
                    upload_files.append(full_path)
            except:
                pass

    return upload_files


def _load_file(
    path: str,
    cwd: str,
    truncate_size: int,
    truncate_head: int,
    truncate_tail: int,
) -> str:
    """加载单个文件，必要时截断"""
    full_path = os.path.join(cwd, path) if not path.startswith("/") else path
    try:
        with open(full_path, "r") as f:
            content = f.read()
        if len(content) > truncate_size:
            content = (
                content[:truncate_head]
                + "\n... [内容已截断] ...\n"
                + content[-truncate_tail:]
            )
        return content
    except Exception as e:
        return ""


def get_estimated_tokens(plan_path: str = None) -> int:
    """获取预估的 token 数"""
    if plan_path is None:
        plan_path = os.environ.get("INJECTION_PLAN_FILE", "")

    if not plan_path or not os.path.exists(plan_path):
        return 0

    with open(plan_path) as f:
        plan = json.load(f)

    return plan.get("total_estimated_tokens", 0)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description="解析 injection_plan.json")
    parser.add_argument("--inline", action="store_true", help="输出 inline 格式的文件内容")
    parser.add_argument("--upload-list", action="store_true", help="输出需要上传的文件列表")
    parser.add_argument("--tokens", action="store_true", help="输出预估 token 数")
    parser.add_argument("--plan-path", help="injection_plan.json 路径")
    parser.add_argument("--cwd", help="工作目录")

    args = parser.parse_args()

    if args.inline:
        print(load_files_inline(args.plan_path, args.cwd))
    elif args.upload_list:
        files = get_upload_files(args.plan_path, args.cwd)
        print("\n".join(files))
    elif args.tokens:
        print(get_estimated_tokens(args.plan_path))
    else:
        parser.print_help()