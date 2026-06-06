"""
CDP Tab Trace Server - 常驻后台服务，持有 tracing 生命周期和页面注入脚本监听。

启动方式：
    python cdp_tab_trace_server.py --host 127.0.0.1 --port 8765
"""
import argparse
import json
import os
import time
import uuid
from http.server import HTTPServer, BaseHTTPRequestHandler
from urllib.parse import urlparse
import threading

from playwright.sync_api import sync_playwright
from trace_runtime import (
    resolve_categories,
    pick_page,
    build_paths,
    write_json,
    read_stream,
    write_trace_file,
    DEFAULT_SERVER_HOST,
    DEFAULT_SERVER_PORT,
)


# 监听的事件类型（页面注入脚本监听）
EVENT_TYPES_TO_CAPTURE = ['click', 'input', 'keydown', 'keyup', 'change', 'submit', 'focus', 'blur', 'scroll']

# 注入脚本的唯一标识符（避免与页面变量冲突)
CAPTURE_NAMESPACE = '__cdp_trace_capture_'


class TraceServer:
    """Trace 服务核心逻辑。"""

    def __init__(self):
        self.server_started_at = time.time()
        self.active_trace = None
        self.last_completed_trace = None
        self.last_error = None

        # 运行时对象（不序列化）
        self.playwright = None
        self.browser = None
        self.page = None
        self.cdp_session = None
        self.network_events = []

    def start_trace(self, params: dict) -> dict:
        """
        启动一个新的 trace。

        Args:
            params: 请求参数，包含 cdpPort, targetHint, outputDir, enableInteractionCapture 等

        Returns:
            结果字典
        """
        # 检查是否已有活跃 trace
        if self.active_trace is not None:
            return {
                'ok': False,
                'error': 'active_trace_exists',
                'message': f'已有活跃 trace: {self.active_trace["traceId"]}',
                'activeTraceId': self.active_trace['traceId'],
            }

        try:
            cdp_port = params.get('cdpPort', '9222')
            target_hint = params.get('targetHint', '')
            output_dir = params.get('outputDir', 'outputs/evidence')
            output_basename = params.get('outputBasename', 'cdp-tab-trace')
            trace_preset = params.get('tracePreset', 'ui-js-network')
            trace_categories = params.get('traceCategories', [])
            compress = params.get('compress', False)
            enable_interaction_capture = params.get('enableInteractionCapture', True)

            # 解析 categories
            categories = resolve_categories(
                trace_preset,
                ','.join(trace_categories) if isinstance(trace_categories, list) else trace_categories
            )

            # 初始化 Playwright 并连接
            if self.playwright is None:
                self.playwright = sync_playwright().start()

            self.browser = self.playwright.chromium.connect_over_cdp(
                f'http://127.0.0.1:{cdp_port}'
            )
            self.page, matched = pick_page(self.browser, target_hint)
            self.page.bring_to_front()

            # 创建 CDP session 用于 Tracing
            self.cdp_session = self.page.context.new_cdp_session(self.page)

            # 注册网络事件
            self.network_events = []

            def on_request(request):
                event = {
                    'type': 'request',
                    'timestamp': time.time(),
                    'url': request.url,
                    'method': request.method,
                    'resourceType': request.resource_type,
                    'headers': dict(request.headers),
                }
                post_data = request.post_data
                if post_data:
                    try:
                        import json as json_module
                        event['postData'] = json_module.loads(post_data)
                    except Exception:
                        event['postDataRaw'] = post_data[:1000]
                self.network_events.append(event)

            def on_response(response):
                self.network_events.append({
                    'type': 'response',
                    'timestamp': time.time(),
                    'url': response.url,
                    'status': response.status,
                    'ok': response.ok,
                    'headers': dict(response.headers),
                })

            self.page.on('request', on_request)
            self.page.on('response', on_response)

            # 启动 Tracing
            self.cdp_session.send('Tracing.start', {
                'transferMode': 'ReturnAsStream',
                'categories': ','.join(categories),
            })

            # 注入交互事件监听脚本
            if enable_interaction_capture:
                self._inject_interaction_listener()

            # 创建 trace 记录
            trace_id = str(uuid.uuid4())
            self.active_trace = {
                'traceId': trace_id,
                'status': 'running',
                'cdpPort': cdp_port,
                'targetHint': target_hint,
                'outputDir': output_dir,
                'outputBasename': output_basename,
                'tracePreset': trace_preset,
                'traceCategories': categories,
                'compress': compress,
                'enableInteractionCapture': enable_interaction_capture,
                'title': self.page.title(),
                'url': self.page.url,
                'startedAt': time.time(),
                'matched': [
                    {'title': m['title'], 'url': m['url']} for m in matched
                ] if matched else [],
            }

            return {
                'ok': True,
                'traceId': trace_id,
                'status': 'running',
                'title': self.active_trace['title'],
                'url': self.active_trace['url'],
                'traceCategories': categories,
                'enableInteractionCapture': enable_interaction_capture,
                'message': 'Tracing 已启动',
            }

        except Exception as e:
            self.last_error = str(e)
            self._cleanup_runtime()
            return {
                'ok': False,
                'error': 'start_failed',
                'message': str(e),
            }

    def _inject_interaction_listener(self):
        """
        注入页面脚本监听用户交互事件。

        使用捕获阶段（useCapture=true），在事件到达目标元素前记录，
        完全不干扰页面原有事件处理。
        """
        ns = CAPTURE_NAMESPACE

        # 注入脚本到页面（使用 f-string，避免 %s 计数问题）
        script = f'''() => {{
            // 创建命名空间，避免污染页面全局变量
            window['{ns}'] = {{
                events: [],
                getXPath: function(element) {{
                    if (!element) return '';
                    if (element.id) return '//*[@id="' + element.id + '"]';
                    if (element.name) return '//*[@name="' + element.name + '"]';
                    var path = [];
                    var current = element;
                    while (current && current.nodeType === Node.ELEMENT_NODE) {{
                        var tagName = current.tagName.toLowerCase();
                        var siblings = current.parentNode ?
                            Array.from(current.parentNode.children).filter(c => c.tagName === current.tagName) : [];
                        if (siblings.length > 1) {{
                            var index = siblings.indexOf(current) + 1;
                            path.unshift(tagName + '[' + index + ']');
                        }} else {{
                            path.unshift(tagName);
                        }}
                        current = current.parentNode;
                        if (path.length > 10) {{
                            path.unshift('...');
                            break;
                        }}
                    }}
                    return '/' + path.join('/');
                }},
                getCssSelector: function(element) {{
                    if (!element) return '';
                    var tagName = element.tagName.toLowerCase();
                    if (element.id) return '#' + element.id;
                    if (element.name) return tagName + '[name="' + element.name + '"]';
                    if (element.className && typeof element.className === 'string') {{
                        var firstClass = element.className.split(' ')[0];
                        if (firstClass) return tagName + '.' + firstClass;
                    }}
                    return tagName;
                }},
                captureEvent: function(e) {{
                    var target = e.target;
                    if (!target || !target.tagName) return;
                    var eventRecord = {{
                        type: e.type,
                        timestamp: Date.now() / 1000,
                        target: {{
                            tagName: target.tagName,
                            xpath: window['{ns}'].getXPath(target),
                            cssSelector: window['{ns}'].getCssSelector(target),
                        }},
                    }};
                    var attrs = {{}};
                    if (target.id) attrs.id = target.id;
                    if (target.name) attrs.name = target.name;
                    if (target.className && typeof target.className === 'string') {{
                        attrs.class = target.className.split(' ')[0];
                    }}
                    if (target.type) attrs.type = target.type;
                    if (target.href && target.tagName === 'A') attrs.href = target.href;
                    if (attrs && Object.keys(attrs).length > 0) {{
                        eventRecord.target.attributes = attrs;
                    }}
                    if (target.textContent) {{
                        eventRecord.target.text = target.textContent.trim().substring(0, 50);
                    }}
                    if (e.type === 'input' || e.type === 'change' || e.type === 'keydown') {{
                        if (target.value) eventRecord.value = target.value.substring(0, 100);
                    }}
                    if (e.type === 'click' || e.type === 'mousedown') {{
                        eventRecord.coordinates = {{
                            clientX: e.clientX,
                            clientY: e.clientY
                        }};
                    }}
                    if (e.type === 'scroll') {{
                        eventRecord.scrollPosition = {{
                            scrollTop: target.scrollTop || window.scrollY,
                            scrollLeft: target.scrollLeft || window.scrollX
                        }};
                    }}
                    try {{
                        var stack = new Error().stack;
                        if (stack) {{
                            var stackLines = stack.split('\\n').slice(2, 5);
                            eventRecord.stackTrace = stackLines.map(line => line.trim()).filter(l => l);
                        }}
                    }} catch(err) {{}}
                    window['{ns}'].events.push(eventRecord);
                    if (window['{ns}'].events.length > 1000) {{
                        window['{ns}'].events.shift();
                    }}
                }}
            }};
            var eventsToListen = ['click', 'input', 'keydown', 'keyup', 'change', 'submit', 'focus', 'blur', 'scroll'];
            eventsToListen.forEach(function(eventType) {{
                document.addEventListener(eventType, window['{ns}'].captureEvent, true);
                if (eventType === 'scroll') {{
                    window.addEventListener(eventType, window['{ns}'].captureEvent, true);
                }}
            }});
            console.log('[CDP Trace] 交互监听脚本已注入');
        }}'''

        self.page.evaluate(script)
        print('[Server] 交互监听脚本已注入')

    def stop_trace(self, params: dict) -> dict:
        """
        停止当前活跃的 trace。

        Args:
            params: 请求参数，可选包含 traceId

        Returns:
            结果字典
        """
        if self.active_trace is None:
            return {
                'ok': False,
                'error': 'no_active_trace',
                'message': '当前没有活跃的 trace',
            }

        trace_id = params.get('traceId')
        if trace_id and trace_id != self.active_trace['traceId']:
            return {
                'ok': False,
                'error': 'trace_id_mismatch',
                'message': f'traceId 不匹配，当前活跃: {self.active_trace["traceId"]}',
            }

        try:
            self.active_trace['status'] = 'stopping'

            # 获取页面记录的交互事件
            interaction_events = []
            if self.active_trace.get('enableInteractionCapture'):
                try:
                    interaction_events = self.page.evaluate(
                        f'() => window["{CAPTURE_NAMESPACE}"]?.events || []'
                    )
                    print(f'[Server] 获取到 {len(interaction_events)} 个交互事件')
                except Exception as e:
                    print(f'[Server] 获取交互事件失败: {e}')
                    interaction_events = []

            # 等待 Tracing.tracingComplete
            trace_complete = {'stream': None}

            def on_tracing_complete(params):
                trace_complete['stream'] = params.get('stream')

            self.cdp_session.on('Tracing.tracingComplete', on_tracing_complete)
            self.cdp_session.send('Tracing.end')

            # 等待完成（最多 60 秒）
            deadline = time.time() + 60
            while trace_complete['stream'] is None and time.time() < deadline:
                if self.page:
                    self.page.wait_for_timeout(100)
                else:
                    time.sleep(0.1)

            if trace_complete['stream'] is None:
                raise RuntimeError('等待 Tracing.tracingComplete 超时')

            # 读取 trace 数据
            paths = build_paths(
                self.active_trace['outputDir'],
                self.active_trace['outputBasename'],
                self.active_trace['compress']
            )
            trace_text = read_stream(self.cdp_session, trace_complete['stream'])
            write_trace_file(paths['trace'], trace_text, self.active_trace['compress'])

            # 写入网络事件
            paths['network'].write_text(
                json.dumps(self.network_events, ensure_ascii=False, indent=2),
                encoding='utf-8'
            )

            # 写入交互事件（interactions.json）
            interactions_path = paths['metadata'].parent / f'{self.active_trace["outputBasename"]}.interactions.json'
            interactions_path.write_text(
                json.dumps(interaction_events, ensure_ascii=False, indent=2),
                encoding='utf-8'
            )

            # 写入 metadata
            metadata = {
                'ok': True,
                'traceId': self.active_trace['traceId'],
                'cdpPort': self.active_trace['cdpPort'],
                'title': self.page.title() if self.page else '',
                'url': self.page.url if self.page else '',
                'tracePreset': self.active_trace['tracePreset'],
                'traceCategories': self.active_trace['traceCategories'],
                'enableInteractionCapture': self.active_trace['enableInteractionCapture'],
                'startedAt': self.active_trace['startedAt'],
                'stoppedAt': time.time(),
                'interactionCount': len(interaction_events),
                'outputs': {
                    'trace': str(paths['trace']),
                    'network': str(paths['network']),
                    'interactions': str(interactions_path),
                    'metadata': str(paths['metadata']),
                },
            }
            write_json(paths['metadata'], metadata)

            # 更新状态
            self.active_trace['status'] = 'completed'
            self.active_trace['stoppedAt'] = time.time()
            self.active_trace['outputs'] = metadata['outputs']
            self.last_completed_trace = self.active_trace.copy()

            result = {
                'ok': True,
                'traceId': self.active_trace['traceId'],
                'status': 'completed',
                'message': 'Tracing 已结束并落盘',
                'interactionCount': len(interaction_events),
                'outputs': metadata['outputs'],
            }

            # 清理
            self._cleanup_runtime()
            self.active_trace = None

            return result

        except Exception as e:
            self.last_error = str(e)
            if self.active_trace:
                self.active_trace['status'] = 'failed'
                self.active_trace['error'] = str(e)
            self._cleanup_runtime()
            return {
                'ok': False,
                'error': 'stop_failed',
                'message': str(e),
            }

    def get_status(self) -> dict:
        """获取服务器状态。"""
        return {
            'ok': True,
            'serverStartedAt': self.server_started_at,
            'serverCwd': os.path.abspath(os.getcwd()),
            'hasActiveTrace': self.active_trace is not None,
            'activeTrace': self.active_trace,
            'lastCompletedTrace': self.last_completed_trace,
            'lastError': self.last_error,
        }

    def _cleanup_runtime(self):
        """清理运行时对象。"""
        # 移除注入的监听脚本
        if self.page and self.active_trace and self.active_trace.get('enableInteractionCapture'):
            try:
                self.page.evaluate('''() => {
                    var ns = window["%s"];
                    if (ns) {
                        var eventsToListen = ['click', 'input', 'keydown', 'keyup', 'change', 'submit', 'focus', 'blur', 'scroll'];
                        eventsToListen.forEach(function(eventType) {
                            document.removeEventListener(eventType, ns.captureEvent, true);
                            if (eventType === 'scroll') {
                                window.removeEventListener(eventType, ns.captureEvent, true);
                            }
                        });
                        delete window["%s"];
                        console.log('[CDP Trace] 交互监听已移除');
                    }
                }''' % (CAPTURE_NAMESPACE, CAPTURE_NAMESPACE))
            except Exception:
                pass

        # 清理 CDP session
        try:
            if self.cdp_session:
                try:
                    self.cdp_session.detach()
                except Exception:
                    pass
                self.cdp_session = None
        except Exception:
            pass

        try:
            if self.browser:
                try:
                    self.browser.close()
                except Exception:
                    pass
                self.browser = None
        except Exception:
            pass

        self.page = None
        self.network_events = []


# 全局服务器实例
trace_server = TraceServer()


class TraceHTTPRequestHandler(BaseHTTPRequestHandler):
    """HTTP 请求处理器。"""

    def log_message(self, format, *args):
        """自定义日志格式。"""
        print(f"[{time.strftime('%Y-%m-%d %H:%M:%S')}] {args[0]}")

    def _send_json_response(self, data: dict, status: int = 200):
        """发送 JSON 响应。"""
        self.send_response(status)
        self.send_header('Content-Type', 'application/json; charset=utf-8')
        self.end_headers()
        self.wfile.write(json.dumps(data, ensure_ascii=False, indent=2).encode('utf-8'))

    def _read_json_body(self) -> dict:
        """读取 JSON 请求体。"""
        content_length = int(self.headers.get('Content-Length', 0))
        if content_length == 0:
            return {}
        body = self.rfile.read(content_length)
        return json.loads(body.decode('utf-8'))

    def do_GET(self):
        """处理 GET 请求。"""
        parsed_path = urlparse(self.path).path

        if parsed_path == '/healthz':
            self._send_json_response({
                'ok': True,
                'version': '1.0.0',
                'features': ['tracing', 'interactionCapture'],
            })
        elif parsed_path == '/status':
            self._send_json_response(trace_server.get_status())
        else:
            self._send_json_response({
                'ok': False,
                'error': 'not_found',
                'message': f'未知的路径: {parsed_path}',
            }, 404)

    def do_POST(self):
        """处理 POST 请求。"""
        parsed_path = urlparse(self.path).path

        try:
            if parsed_path == '/start':
                params = self._read_json_body()
                result = trace_server.start_trace(params)
                status = 200 if result.get('ok') else 400
                self._send_json_response(result, status)

            elif parsed_path == '/stop':
                params = self._read_json_body()
                result = trace_server.stop_trace(params)
                status = 200 if result.get('ok') else 400
                self._send_json_response(result, status)

            else:
                self._send_json_response({
                    'ok': False,
                    'error': 'not_found',
                    'message': f'未知的路径: {parsed_path}',
                }, 404)

        except json.JSONDecodeError as e:
            self._send_json_response({
                'ok': False,
                'error': 'invalid_json',
                'message': str(e),
            }, 400)
        except Exception as e:
            self._send_json_response({
                'ok': False,
                'error': 'internal_error',
                'message': str(e),
            }, 500)


def main():
    parser = argparse.ArgumentParser(description='CDP Tab Trace Server')
    parser.add_argument('--host', default=DEFAULT_SERVER_HOST)
    parser.add_argument('--port', type=int, default=DEFAULT_SERVER_PORT)
    args = parser.parse_args()

    server_address = (args.host, args.port)
    httpd = HTTPServer(server_address, TraceHTTPRequestHandler)

    print(f'CDP Tab Trace Server 启动于 http://{args.host}:{args.port}')
    print('API 端点:')
    print(f'  GET  /healthz - 健康检查')
    print(f'  GET  /status  - 查询状态')
    print(f'  POST /start   - 启动 trace')
    print(f'  POST /stop    - 停止 trace')
    print('功能:')
    print('  - Chrome Tracing（性能分析）')
    print('  - 页面注入脚本（UI 交互事件捕获，含 xpath/selector）')
    print('按 Ctrl+C 停止服务器')

    try:
        httpd.serve_forever()
    except KeyboardInterrupt:
        print('\n正在停止服务器...')
        if trace_server.active_trace:
            print('检测到活跃 trace，正在尝试停止...')
            trace_server.stop_trace({})
        if trace_server.playwright:
            trace_server.playwright.stop()
        httpd.shutdown()
        print('服务器已停止')


if __name__ == '__main__':
    main()