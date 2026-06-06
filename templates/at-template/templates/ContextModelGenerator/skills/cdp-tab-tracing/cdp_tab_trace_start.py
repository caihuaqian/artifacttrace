"""
CDP Tab Trace Start Client - 启动 trace 的客户端。

使用方式：
    python cdp_tab_trace_start.py \
        --server http://127.0.0.1:8765 \
        --cdp-port 9222 \
        --target-hint 'dashboard' \
        --output-dir outputs/evidence \
        --output-basename my-trace
"""
import argparse
import json
import sys
import urllib.request
import urllib.error

from trace_runtime import DEFAULT_SERVER_HOST, DEFAULT_SERVER_PORT


def main():
    parser = argparse.ArgumentParser(description='CDP Tab Trace Start Client')
    parser.add_argument(
        '--server',
        default=f'http://{DEFAULT_SERVER_HOST}:{DEFAULT_SERVER_PORT}',
        help='Server 地址 (默认: http://127.0.0.1:8765)'
    )
    parser.add_argument('--cdp-port', default='9222', help='CDP 端口')
    parser.add_argument('--target-hint', default='', help='目标页面提示')
    parser.add_argument('--output-dir', default='outputs/evidence', help='输出目录')
    parser.add_argument('--output-basename', default='cdp-tab-trace', help='输出文件基础名')
    parser.add_argument('--trace-preset', default='ui-js-network', help='Trace 预设')
    parser.add_argument('--trace-categories', default='', help='自定义 trace categories（逗号分隔）')
    parser.add_argument('--compress', action='store_true', help='是否压缩 trace 文件')

    args = parser.parse_args()

    # 组装请求体
    body = {
        'cdpPort': args.cdp_port,
        'targetHint': args.target_hint,
        'outputDir': args.output_dir,
        'outputBasename': args.output_basename,
        'tracePreset': args.trace_preset,
        'traceCategories': args.trace_categories.split(',') if args.trace_categories else [],
        'compress': args.compress,
    }

    # 发送请求
    url = f'{args.server}/start'
    req = urllib.request.Request(
        url,
        data=json.dumps(body).encode('utf-8'),
        headers={'Content-Type': 'application/json'},
        method='POST',
    )

    try:
        with urllib.request.urlopen(req) as response:
            result = json.loads(response.read().decode('utf-8'))
            print(json.dumps(result, ensure_ascii=False, indent=2))
            if not result.get('ok'):
                sys.exit(1)
    except urllib.error.HTTPError as e:
        error_body = e.read().decode('utf-8')
        try:
            error_data = json.loads(error_body)
            print(json.dumps(error_data, ensure_ascii=False, indent=2))
        except json.JSONDecodeError:
            print(json.dumps({
                'ok': False,
                'error': 'http_error',
                'statusCode': e.code,
                'message': error_body,
            }, ensure_ascii=False, indent=2))
        sys.exit(1)
    except urllib.error.URLError as e:
        print(json.dumps({
            'ok': False,
            'error': 'connection_error',
            'message': str(e.reason),
        }, ensure_ascii=False, indent=2))
        sys.exit(1)


if __name__ == '__main__':
    main()