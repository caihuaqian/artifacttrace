"""
公共逻辑模块：从 cdp_tab_tracing.py 抽取，供 server 和 client 复用。
"""
from pathlib import Path
import json
import gzip

# 预设的 trace categories
PRESET_CATEGORIES = {
    'ui-js-network': [
        'devtools.timeline',  # DevTools 时间线（FunctionCall、EventDispatch、Paint）
        'v8',                 # V8 引擎事件（JS 执行）
        'blink',              # Blink 渲染引擎（Layout、Style）
        'loading',            # 页面加载事件
        'netlog',             # 网络请求日志
        # 排除不需要的类别
        '-disabled-by-default-v8.gc',  # 排除 GC 事件
        '-benchmark',                   # 排除性能基准测试事件
        '-toplevel',                    # 排除 Chrome 内部任务调度
    ]
}

# 默认 server 配置
DEFAULT_SERVER_HOST = '127.0.0.1'
DEFAULT_SERVER_PORT = 8765


def resolve_categories(trace_preset: str, trace_categories: str) -> list:
    """
    解析 trace categories。

    Args:
        trace_preset: 预设名称，如 'ui-js-network'
        trace_categories: 逗号分隔的自定义 categories

    Returns:
        categories 列表
    """
    if trace_categories and trace_categories.strip():
        return [item.strip() for item in trace_categories.split(',') if item.strip()]
    if trace_preset not in PRESET_CATEGORIES:
        raise ValueError(f'未知 trace preset: {trace_preset}')
    return PRESET_CATEGORIES[trace_preset]


def pick_page(browser, target_hint: str):
    """
    从 browser 中选择匹配的 page。

    Args:
        browser: Playwright browser 对象
        target_hint: 匹配标题或 URL 的提示字符串

    Returns:
        (page, matched) 元组，matched 是候选列表
    """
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


def build_paths(output_dir: str, output_basename: str, compress: bool) -> dict:
    """
    构建输出文件路径。

    Args:
        output_dir: 输出目录
        output_basename: 输出文件基础名
        compress: 是否压缩

    Returns:
        路径字典 {'trace': Path, 'network': Path, 'metadata': Path}
    """
    base_dir = Path(output_dir)
    base_dir.mkdir(parents=True, exist_ok=True)
    suffix = '.json.gz' if compress else '.json'
    return {
        'trace': base_dir / f'{output_basename}.trace{suffix}',
        'network': base_dir / f'{output_basename}.network.json',
        'metadata': base_dir / f'{output_basename}.metadata.json',
    }


def ensure_parent(path_str: str):
    """确保路径的父目录存在。"""
    Path(path_str).parent.mkdir(parents=True, exist_ok=True)


def write_json(path: Path, payload):
    """写入 JSON 文件。"""
    path.write_text(json.dumps(payload, ensure_ascii=False, indent=2), encoding='utf-8')


def read_json(path: Path):
    """读取 JSON 文件。"""
    return json.loads(path.read_text(encoding='utf-8'))


def read_stream(cdp_session, stream_handle: str) -> str:
    """
    通过 CDP IO.read 读取 stream。

    Args:
        cdp_session: CDP session 对象
        stream_handle: stream handle

    Returns:
        完整的 stream 内容
    """
    chunks = []
    while True:
        response = cdp_session.send('IO.read', {'handle': stream_handle})
        chunks.append(response.get('data', ''))
        if response.get('eof'):
            break
    cdp_session.send('IO.close', {'handle': stream_handle})
    return ''.join(chunks)


def write_trace_file(path: Path, content: str, compress: bool):
    """
    写入 trace 文件。

    Args:
        path: 文件路径
        content: trace 内容
        compress: 是否压缩
    """
    if compress:
        with gzip.open(path, 'wt', encoding='utf-8') as f:
            f.write(content)
    else:
        path.write_text(content, encoding='utf-8')