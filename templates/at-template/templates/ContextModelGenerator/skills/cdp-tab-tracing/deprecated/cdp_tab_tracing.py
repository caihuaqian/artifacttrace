from pathlib import Path
from playwright.sync_api import sync_playwright
import argparse
import gzip
import json
import signal
import threading
import time

PRESET_CATEGORIES = {
    'ui-js-network': [
        'devtools.timeline',
        'v8',
        'blink',
        'loading',
        'netlog',
        '-disabled-by-default-v8.gc',
        '-benchmark',
        '-toplevel',
    ]
}


class TraceStopRequested(Exception):
    pass


def parse_args():
    parser = argparse.ArgumentParser(
        description='通过 CDP 对指定 tab 启停 Chrome tracing，支持双命令 / 双进程的人控流程。'
    )
    parser.add_argument('--action', choices=['start', 'stop'], required=True)
    parser.add_argument('--cdp-port', default='9222')
    parser.add_argument('--target-hint', default='')
    parser.add_argument('--output-dir', default='outputs/evidence')
    parser.add_argument('--output-basename', default='cdp-tab-trace')
    parser.add_argument('--trace-preset', default='ui-js-network')
    parser.add_argument('--trace-categories', default='')
    parser.add_argument('--session-file', default='outputs/evidence/cdp-tab-trace.session.json')
    parser.add_argument('--compress', action='store_true')
    parser.add_argument('--poll-interval-ms', type=int, default=500)
    return parser.parse_args()


def resolve_categories(trace_preset: str, trace_categories: str):
    if trace_categories.strip():
        return [item.strip() for item in trace_categories.split(',') if item.strip()]
    if trace_preset not in PRESET_CATEGORIES:
        raise ValueError(f'未知 trace preset: {trace_preset}')
    return PRESET_CATEGORIES[trace_preset]


def pick_page(browser, target_hint: str):
    pages = []
    for context in browser.contexts:
        pages.extend(context.pages)
    if not pages:
        raise RuntimeError('未发现任何已打开页面')

    page = pages[0]
    matched = []
    if target_hint:
        for candidate in pages:
            title = ''
            url = ''
            try:
                title = candidate.title()
            except Exception:
                pass
            try:
                url = candidate.url
            except Exception:
                pass
            if target_hint in title or target_hint in url:
                matched.append({
                    'page': candidate,
                    'title': title,
                    'url': url,
                })
        if matched:
            page = matched[0]['page']
    return page, matched


def build_paths(output_dir: str, output_basename: str, compress: bool):
    base_dir = Path(output_dir)
    base_dir.mkdir(parents=True, exist_ok=True)
    suffix = '.json.gz' if compress else '.json'
    return {
        'trace': base_dir / f'{output_basename}.trace{suffix}',
        'network': base_dir / f'{output_basename}.network.json',
        'metadata': base_dir / f'{output_basename}.metadata.json',
    }


def ensure_parent(path_str: str):
    Path(path_str).parent.mkdir(parents=True, exist_ok=True)


def write_json(path: Path, payload):
    path.write_text(json.dumps(payload, ensure_ascii=False, indent=2), encoding='utf-8')


def read_stream(cdp_session, stream_handle: str) -> str:
    chunks = []
    while True:
        response = cdp_session.send('IO.read', {'handle': stream_handle})
        chunks.append(response.get('data', ''))
        if response.get('eof'):
            break
    cdp_session.send('IO.close', {'handle': stream_handle})
    return ''.join(chunks)


def stop_signal_path(session_path: Path) -> Path:
    return session_path.with_suffix(session_path.suffix + '.stop')


def state_path(session_path: Path) -> Path:
    return session_path.with_suffix(session_path.suffix + '.state.json')


def update_state(session_path: Path, payload):
    write_json(state_path(session_path), payload)


def start_trace(args):
    categories = resolve_categories(args.trace_preset, args.trace_categories)
    session_path = Path(args.session_file)
    ensure_parent(str(session_path))
    stop_path = stop_signal_path(session_path)
    if stop_path.exists():
        stop_path.unlink()

    stop_event = threading.Event()

    def handle_signal(signum, frame):
        stop_event.set()

    signal.signal(signal.SIGINT, handle_signal)
    signal.signal(signal.SIGTERM, handle_signal)

    with sync_playwright() as p:
        browser = p.chromium.connect_over_cdp(f'http://127.0.0.1:{args.cdp_port}')
        page, matched = pick_page(browser, args.target_hint)
        page.bring_to_front()
        cdp_session = page.context.new_cdp_session(page)

        network_events = []

        def on_request(request):
            network_events.append({
                'type': 'request',
                'timestamp': time.time(),
                'url': request.url,
                'method': request.method,
                'resourceType': request.resource_type,
            })

        def on_response(response):
            network_events.append({
                'type': 'response',
                'timestamp': time.time(),
                'url': response.url,
                'status': response.status,
                'ok': response.ok,
            })

        page.on('request', on_request)
        page.on('response', on_response)

        cdp_session.send('Tracing.start', {
            'transferMode': 'ReturnAsStream',
            'categories': ','.join(categories),
        })

        session_data = {
            'cdpPort': args.cdp_port,
            'targetHint': args.target_hint,
            'tracePreset': args.trace_preset,
            'traceCategories': categories,
            'sessionFile': str(session_path),
            'outputDir': args.output_dir,
            'outputBasename': args.output_basename,
            'compress': args.compress,
            'pollIntervalMs': args.poll_interval_ms,
            'title': page.title(),
            'url': page.url,
            'pid': None,
            'matchedCandidates': [
                {'title': item['title'], 'url': item['url']} for item in matched
            ] if args.target_hint else [],
        }
        write_json(session_path, session_data)
        update_state(session_path, {
            'status': 'running',
            'message': 'Tracing 已启动，等待 stop 命令投递停止信号。',
            'title': session_data['title'],
            'url': session_data['url'],
            'traceCategories': categories,
            'stopSignalFile': str(stop_path),
            'sessionFile': str(session_path),
            'startedAt': time.time(),
        })
        print(json.dumps({
            'ok': True,
            'action': 'start',
            'message': 'Tracing 已启动；请保持本进程运行，人工操作页面后执行 stop 命令。',
            'sessionFile': str(session_path),
            'stateFile': str(state_path(session_path)),
            'stopSignalFile': str(stop_path),
            'title': session_data['title'],
            'url': session_data['url'],
            'traceCategories': categories,
        }, ensure_ascii=False, indent=2), flush=True)

        try:
            while not stop_event.is_set():
                if stop_path.exists():
                    stop_event.set()
                    break
                time.sleep(max(args.poll_interval_ms, 100) / 1000)

            trace_complete = {'stream': None}

            def on_tracing_complete(params):
                trace_complete['stream'] = params.get('stream')

            cdp_session.on('Tracing.tracingComplete', on_tracing_complete)
            cdp_session.send('Tracing.end')

            deadline = time.time() + 30
            while trace_complete['stream'] is None and time.time() < deadline:
                time.sleep(0.1)
            if trace_complete['stream'] is None:
                raise RuntimeError('等待 Tracing.tracingComplete 超时')

            paths = build_paths(args.output_dir, args.output_basename, args.compress)
            trace_text = read_stream(cdp_session, trace_complete['stream'])
            if args.compress:
                with gzip.open(paths['trace'], 'wt', encoding='utf-8') as f:
                    f.write(trace_text)
            else:
                paths['trace'].write_text(trace_text, encoding='utf-8')

            paths['network'].write_text(json.dumps(network_events, ensure_ascii=False, indent=2), encoding='utf-8')
            metadata = {
                'ok': True,
                'action': 'stop-finalized-by-start-process',
                'cdpPort': args.cdp_port,
                'title': page.title(),
                'url': page.url,
                'tracePreset': args.trace_preset,
                'traceCategories': categories,
                'outputs': {
                    'trace': str(paths['trace']),
                    'network': str(paths['network']),
                    'metadata': str(paths['metadata']),
                },
            }
            write_json(paths['metadata'], metadata)
            update_state(session_path, {
                'status': 'completed',
                'message': 'Tracing 已结束并落盘。',
                'outputs': metadata['outputs'],
                'finishedAt': time.time(),
            })
            print(json.dumps(metadata, ensure_ascii=False, indent=2), flush=True)
        except Exception as exc:
            update_state(session_path, {
                'status': 'failed',
                'message': str(exc),
                'failedAt': time.time(),
            })
            raise
        finally:
            if stop_path.exists():
                stop_path.unlink()
            browser.close()


def stop_trace(args):
    session_path = Path(args.session_file)
    if not session_path.exists():
        raise RuntimeError(f'session 文件不存在: {session_path}')
    session_data = json.loads(session_path.read_text(encoding='utf-8'))
    stop_path = stop_signal_path(session_path)
    current_state_path = state_path(session_path)

    if current_state_path.exists():
        current_state = json.loads(current_state_path.read_text(encoding='utf-8'))
        if current_state.get('status') == 'completed':
            print(json.dumps({
                'ok': True,
                'action': 'stop',
                'message': 'Tracing 之前已经结束，无需重复 stop。',
                'stateFile': str(current_state_path),
                'outputs': current_state.get('outputs', {}),
            }, ensure_ascii=False, indent=2))
            return

    stop_payload = {
        'requestedAt': time.time(),
        'sessionFile': str(session_path),
        'message': 'stop 命令已请求 start 进程结束 tracing。',
    }
    write_json(stop_path, stop_payload)
    update_state(session_path, {
        'status': 'stop-requested',
        'message': 'stop 命令已写入停止信号，等待 start 进程结束 tracing 并写出结果。',
        'stopSignalFile': str(stop_path),
        'requestedAt': stop_payload['requestedAt'],
    })
    print(json.dumps({
        'ok': True,
        'action': 'stop',
        'message': '已写入停止信号；请等待 start 进程自行结束 tracing 并落盘。',
        'sessionFile': str(session_path),
        'stateFile': str(current_state_path),
        'stopSignalFile': str(stop_path),
        'outputDir': session_data.get('outputDir'),
        'outputBasename': session_data.get('outputBasename'),
    }, ensure_ascii=False, indent=2))


def main():
    args = parse_args()
    if args.action == 'start':
        start_trace(args)
    else:
        stop_trace(args)


if __name__ == '__main__':
    main()
