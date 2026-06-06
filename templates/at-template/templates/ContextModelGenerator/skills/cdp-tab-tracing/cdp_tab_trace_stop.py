"""
CDP Tab Trace Stop Client - 停止 trace 的客户端。

使用方式：
    python cdp_tab_trace_stop.py --server http://127.0.0.1:8765
"""
import argparse
import json
import sys
import urllib.request
import urllib.error

from trace_runtime import DEFAULT_SERVER_HOST, DEFAULT_SERVER_PORT


def main():
    parser = argparse.ArgumentParser(description='CDP Tab Trace Stop Client')
    parser.add_argument(
        '--server',
        default=f'http://{DEFAULT_SERVER_HOST}:{DEFAULT_SERVER_PORT}',
        help='Server 地址 (默认: http://127.0.0.1:8765)'
    )
    parser.add_argument('--trace-id', default='', help='Trace ID（可选，默认停止当前活跃 trace）')

    args = parser.parse_args()

    # 组装请求体
    body = {}
    if args.trace_id:
        body['traceId'] = args.trace_id

    # 发送请求
    url = f'{args.server}/stop'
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