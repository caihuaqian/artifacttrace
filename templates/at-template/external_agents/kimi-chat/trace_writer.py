#!/usr/bin/env python3
"""
trace_writer.py - JSONL trace 文件写入工具

用于 runner.sh 中正确处理 JSON 转义，避免手动 bash 脚本出错。

使用方式:
  python3 trace_writer.py <trace_file> <command> [args...]

命令:
  started <event_id> <timestamp> <run_id> <agent_id> <model_call_id> <session_id> <prompt_file> <command_type>
  completed <event_id> <timestamp> <run_id> <agent_id> <model_call_id> <session_id> <response_file> <duration>
  failed <event_id> <timestamp> <run_id> <agent_id> <model_call_id> <session_id> <duration> <error_msg>
"""

import json
import sys
import os

def write_model_call_started(trace_file, args):
    """写入 model_call_started 事件"""
    event_id = args[0]
    timestamp = int(args[1])
    run_id = args[2]
    agent_id = args[3]
    model_call_id = args[4]
    session_id = args[5]
    prompt_file = args[6]
    command_type = args[7] if len(args) > 7 else 'send'

    # 从文件读取 prompt
    prompt = ""
    prompt_size = 0
    if os.path.exists(prompt_file):
        with open(prompt_file, 'r', encoding='utf-8') as f:
            prompt = f.read()
        prompt_size = len(prompt.encode('utf-8'))

    event = {
        'event_id': event_id,
        'event_type': 'model_call_started',
        'timestamp': timestamp,
        'run_id': run_id,
        'agent_id': agent_id,
        'model_call_id': model_call_id,
        'tail': {
            'inputs': [{
                'data_type': 'user_input',
                'data_id': run_id,
                'ref_type': 'prompt_injection',
                'size': prompt_size,
                'content': prompt
            }],
            'algorithm': {
                'algo_type': 'external_call',
                'algo_id': 'kimi_chat'
            },
            'configuration': {
                'command': command_type,
                'session_id': session_id
            }
        }
    }
    with open(trace_file, 'a', encoding='utf-8') as f:
        f.write(json.dumps(event, ensure_ascii=False) + '\n')

def write_model_call_completed(trace_file, args):
    """写入 model_call_completed 事件"""
    event_id = args[0]
    timestamp = int(args[1])
    run_id = args[2]
    agent_id = args[3]
    model_call_id = args[4]
    session_id = args[5]
    response_file = args[6]
    duration = int(args[7])

    # 从文件读取 response
    response = ""
    response_size = 0
    if os.path.exists(response_file):
        with open(response_file, 'r', encoding='utf-8') as f:
            response = f.read()
        response_size = len(response.encode('utf-8'))

    # 限制 content 长度（避免 trace 太大）
    max_content_len = 5000
    content = response[:max_content_len] if len(response) > max_content_len else response

    event = {
        'event_id': event_id,
        'event_type': 'model_call_completed',
        'timestamp': timestamp,
        'run_id': run_id,
        'agent_id': agent_id,
        'model_call_id': model_call_id,
        'tail': {
            'inputs': [],
            'algorithm': {
                'algo_type': 'external_call',
                'algo_id': 'kimi_chat'
            },
            'configuration': {
                'session_id': session_id
            }
        },
        'head': {
            'outputs': [{
                'data_type': 'text',
                'data_id': model_call_id,
                'ref_type': 'context_pass',
                'size': response_size,
                'content': content
            }],
            'side_effects': [],
            'status': 'success',
            'duration_ms': duration
        }
    }
    with open(trace_file, 'a', encoding='utf-8') as f:
        f.write(json.dumps(event, ensure_ascii=False) + '\n')

def write_model_call_failed(trace_file, args):
    """写入 model_call_failed 事件"""
    event_id = args[0]
    timestamp = int(args[1])
    run_id = args[2]
    agent_id = args[3]
    model_call_id = args[4]
    session_id = args[5]
    duration = int(args[6])
    error_msg = args[7] if len(args) > 7 else 'Response timeout'

    event = {
        'event_id': event_id,
        'event_type': 'model_call_failed',
        'timestamp': timestamp,
        'run_id': run_id,
        'agent_id': agent_id,
        'model_call_id': model_call_id,
        'tail': {
            'inputs': [],
            'algorithm': {
                'algo_type': 'external_call',
                'algo_id': 'kimi_chat'
            },
            'configuration': {
                'session_id': session_id
            }
        },
        'head': {
            'status': 'failed',
            'error': error_msg,
            'duration_ms': duration
        }
    }
    with open(trace_file, 'a', encoding='utf-8') as f:
        f.write(json.dumps(event, ensure_ascii=False) + '\n')

def main():
    if len(sys.argv) < 3:
        print("用法: trace_writer.py <trace_file> <command> [args...]", file=sys.stderr)
        print("命令: started <event_id> <timestamp> <run_id> <agent_id> <model_call_id> <session_id> <prompt_file> <command_type>", file=sys.stderr)
        print("      completed <event_id> <timestamp> <run_id> <agent_id> <model_call_id> <session_id> <response_file> <duration>", file=sys.stderr)
        print("      failed <event_id> <timestamp> <run_id> <agent_id> <model_call_id> <session_id> <duration> <error_msg>", file=sys.stderr)
        sys.exit(1)

    trace_file = sys.argv[1]
    command = sys.argv[2]
    args = sys.argv[3:]

    if command == 'started':
        if len(args) < 8:
            print("started 需要至少 8 个参数", file=sys.stderr)
            sys.exit(1)
        write_model_call_started(trace_file, args)
    elif command == 'completed':
        if len(args) < 8:
            print("completed 需要至少 8 个参数", file=sys.stderr)
            sys.exit(1)
        write_model_call_completed(trace_file, args)
    elif command == 'failed':
        if len(args) < 7:
            print("failed 需要至少 7 个参数", file=sys.stderr)
            sys.exit(1)
        write_model_call_failed(trace_file, args)
    else:
        print(f"未知命令: {command}", file=sys.stderr)
        sys.exit(1)

if __name__ == '__main__':
    main()