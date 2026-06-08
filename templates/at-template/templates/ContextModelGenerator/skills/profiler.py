import argparse
import json
import os
import subprocess
import sys
from datetime import datetime
from pathlib import Path
from typing import Optional

ROOT_DIR = Path(__file__).resolve().parents[1]
DEFAULT_OUTPUT_ROOT = 'platform-core/dev'
DEFAULT_SERVER = 'http://127.0.0.1:8765'


def now_ts() -> str:
    return datetime.now().strftime('%y_%m_%d_%H_%M_%S')


def run_command(command, env=None):
    result = subprocess.run(
        command,
        cwd=str(ROOT_DIR),
        env=env,
        capture_output=True,
        text=True,
    )

    stdout = result.stdout.strip()
    stderr = result.stderr.strip()
    payload = None
    if stdout:
        try:
            payload = json.loads(stdout)
        except json.JSONDecodeError:
            payload = None

    return {
        'returncode': result.returncode,
        'stdout': stdout,
        'stderr': stderr,
        'json': payload,
    }


def require_ok(step_name, command_result):
    payload = command_result.get('json')
    if command_result['returncode'] != 0:
        raise RuntimeError(
            f'{step_name} failed: returncode={command_result["returncode"]}, '
            f'stdout={command_result["stdout"]}, stderr={command_result["stderr"]}'
        )
    if not isinstance(payload, dict) or not payload.get('ok'):
        raise RuntimeError(
            f'{step_name} returned non-ok payload: stdout={command_result["stdout"]}, '
            f'stderr={command_result["stderr"]}'
        )
    return payload


def normalize_name(page_name: str, basename: Optional[str]) -> str:
    if basename:
        return basename
    if not page_name:
        raise ValueError('page-name 与 basename 不能同时为空')
    return page_name


def cmd_start(args):
    basename = normalize_name(args.page_name, args.basename)
    output_root = Path(args.output_root)

    pre_dir = output_root / f'{now_ts()}_capture_{args.page_name}_pre'
    pre_env = os.environ.copy()
    pre_env.update({
        'CDP_PORT': args.cdp_port,
        'TARGET_HINT': args.target_hint,
        'OUTPUT_DIR': str(pre_dir),
        'OUTPUT_BASENAME': basename,
    })
    pre_result = run_command(
        ['python3', 'skills/cdp-page-capture/cdp_page_capture.py'],
        env=pre_env,
    )
    pre_payload = require_ok('pre-profile capture', pre_result)

    trace_dir = output_root / f'{now_ts()}_trace_{args.page_name}'
    start_cmd = [
        'python3',
        'skills/cdp-tab-tracing/cdp_tab_trace_start.py',
        '--server', args.server,
        '--cdp-port', args.cdp_port,
        '--target-hint', args.target_hint,
        '--output-dir', str(trace_dir),
        '--output-basename', basename,
        '--trace-preset', args.trace_preset,
    ]
    if args.trace_categories:
        start_cmd.extend(['--trace-categories', args.trace_categories])
    if args.compress:
        start_cmd.append('--compress')

    start_result = run_command(start_cmd)
    start_payload = require_ok('trace start', start_result)

    result = {
        'ok': True,
        'mode': 'start',
        'cdpPort': args.cdp_port,
        'targetHint': args.target_hint,
        'pageName': args.page_name,
        'basename': basename,
        'preCaptureDir': str(pre_dir),
        'traceDir': str(trace_dir),
        'preCapture': pre_payload,
        'traceStart': start_payload,
    }
    print(json.dumps(result, ensure_ascii=False, indent=2))


def cmd_stop(args):
    basename = normalize_name(args.page_name, args.basename)
    output_root = Path(args.output_root)

    stop_cmd = [
        'python3',
        'skills/cdp-tab-tracing/cdp_tab_trace_stop.py',
        '--server', args.server,
    ]
    if args.trace_id:
        stop_cmd.extend(['--trace-id', args.trace_id])

    stop_result = run_command(stop_cmd)
    stop_payload = require_ok('trace stop', stop_result)

    post_dir = output_root / f'{now_ts()}_capture_{args.page_name}_post'
    post_env = os.environ.copy()
    post_env.update({
        'CDP_PORT': args.cdp_port,
        'TARGET_HINT': args.target_hint,
        'OUTPUT_DIR': str(post_dir),
        'OUTPUT_BASENAME': basename,
    })
    post_result = run_command(
        ['python3', 'skills/cdp-page-capture/cdp_page_capture.py'],
        env=post_env,
    )
    post_payload = require_ok('post-profile capture', post_result)

    result = {
        'ok': True,
        'mode': 'stop',
        'cdpPort': args.cdp_port,
        'targetHint': args.target_hint,
        'pageName': args.page_name,
        'basename': basename,
        'postCaptureDir': str(post_dir),
        'traceStop': stop_payload,
        'postCapture': post_payload,
    }
    print(json.dumps(result, ensure_ascii=False, indent=2))


def build_parser():
    parser = argparse.ArgumentParser(description='Profile helper for platform-core/dev evidence capture')
    parser.add_argument('--mode', choices=['start', 'stop'], required=True, help='执行 start 或 stop profile')
    parser.add_argument('--cdp-port', default='9222', help='CDP 端口')
    parser.add_argument('--target-hint', default='', help='目标页面提示')
    parser.add_argument('--page-name', required=True, help='页面语义名，用于目录命名')
    parser.add_argument('--basename', default='', help='输出文件 basename，默认与 page-name 一致')
    parser.add_argument('--output-root', default=DEFAULT_OUTPUT_ROOT, help='证据输出根目录')
    parser.add_argument('--server', default=DEFAULT_SERVER, help='trace server 地址')
    parser.add_argument('--trace-id', default='', help='stop 模式可选，指定 trace id')
    parser.add_argument('--trace-preset', default='ui-js-network', help='start 模式 trace preset')
    parser.add_argument('--trace-categories', default='', help='start 模式自定义 trace categories')
    parser.add_argument('--compress', action='store_true', help='start 模式是否压缩 trace 文件')
    return parser


def main():
    parser = build_parser()
    args = parser.parse_args()

    try:
        if args.mode == 'start':
            cmd_start(args)
        else:
            cmd_stop(args)
    except Exception as e:
        print(json.dumps({
            'ok': False,
            'mode': args.mode,
            'error': 'profiler_failed',
            'message': str(e),
        }, ensure_ascii=False, indent=2))
        sys.exit(1)


if __name__ == '__main__':
    main()
