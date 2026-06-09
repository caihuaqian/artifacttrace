#!/usr/bin/env python3
"""
获取 OPL Web Token

通过 CDP 协议从 lds.opl.chat 获取 localStorage.token

使用方式:
    python get_opl_web_token.py --cdp-endpoint http://127.0.0.1:9222

前提条件:
    Chrome 需要以 --remote-allow-origins=* 启动，否则 WebSocket 连接会被拒绝
"""

import argparse
import json
import requests
import time
import sys


def get_web_token(cdp_endpoint: str) -> str:
    """
    通过 CDP 协议获取 lds.opl.chat 的 localStorage.token

    Args:
        cdp_endpoint: CDP 端点地址

    Returns:
        web_token 字符串
    """
    # 1. 获取现有页面列表
    pages_url = f"{cdp_endpoint}/json"
    response = requests.get(pages_url)

    if response.status_code != 200:
        raise Exception(f"CDP 端点不可用: {response.status_code}")

    pages = response.json()
    print(f"现有页面数量: {len(pages)}")

    # 2. 尝试使用现有页面或创建新标签页
    existing_page = None
    for page in pages:
        if 'lds.opl.chat' in page.get('url', ''):
            existing_page = page
            print(f"找到现有 lds.opl.chat 页面: {page.get('id', '')[:20]}...")
            break

    if existing_page:
        page_id = existing_page['id']
        ws_url = existing_page['webSocketDebuggerUrl']
        need_close = False
    else:
        # 创建新标签页 - 使用 PUT 方法
        target_url = f"{cdp_endpoint}/json/new?https://lds.opl.chat/"
        response = requests.put(target_url)

        print(f"CDP /json/new 响应状态: {response.status_code}")

        if response.status_code != 200:
            raise Exception(f"创建新页面失败: {response.status_code} - {response.text[:100]}")

        try:
            new_page = response.json()
        except json.JSONDecodeError:
            raise Exception(f"CDP /json/new 返回非 JSON 响应: {response.text[:100]}")

        if 'id' not in new_page:
            raise Exception("创建新页面失败: 无 page ID")

        page_id = new_page['id']
        ws_url = new_page['webSocketDebuggerUrl']
        need_close = True
        print(f"新页面 ID: {page_id}")

    # 3. 等待页面加载
    time.sleep(3)

    # 4. 使用 WebSocket 执行 JavaScript
    try:
        import websocket

        print(f"连接 WebSocket: {ws_url}")
        ws = websocket.create_connection(ws_url, timeout=10)

        # 发送 Runtime.evaluate 命令
        command = {
            "id": 1,
            "method": "Runtime.evaluate",
            "params": {
                "expression": "localStorage.getItem('token')"
            }
        }
        ws.send(json.dumps(command))

        # 接收结果
        result = ws.recv()
        result_data = json.loads(result)

        ws.close()

        if 'result' in result_data and 'result' in result_data['result']:
            value = result_data['result']['result'].get('value')
            if value:
                print(f"获取到 token: {value[:20]}...")
                return value
            else:
                raise Exception("localStorage.token 不存在或为空，请确保已在 lds.opl.chat 登录")
        else:
            # 检查是否有错误
            if 'error' in result_data:
                raise Exception(f"CDP 错误: {result_data['error']}")
            raise Exception(f"获取 token 失败: {result_data}")

    except ImportError:
        print("需要安装 websocket-client: pip install websocket-client")
        raise

    except Exception as e:
        if "403 Forbidden" in str(e) or "Rejected an incoming WebSocket" in str(e):
            raise Exception(
                "WebSocket CORS 被拒绝。请确保 Chrome 启动时带有 --remote-allow-origins=* 参数。\n"
                "可以通过 API POST /api/chrome/start 启动正确配置的 Chrome。"
            )
        raise

    finally:
        # 5. 关闭页面（仅关闭新创建的页面）
        if need_close:
            close_url = f"{cdp_endpoint}/json/close/{page_id}"
            requests.get(close_url)
            print(f"已关闭新创建的页面")


def main():
    parser = argparse.ArgumentParser(description='获取 OPL Web Token')
    parser.add_argument('--cdp-endpoint', default='http://127.0.0.1:9222',
                        help='CDP 端点地址')

    args = parser.parse_args()

    try:
        token = get_web_token(args.cdp_endpoint)

        # 输出 JSON 格式供 Rust 解析（最后一行）
        result = {"success": True, "web_token": token}
        print(json.dumps(result))
        return 0

    except Exception as e:
        result = {"success": False, "error": str(e)}
        print(json.dumps(result))
        return 1


if __name__ == '__main__':
    sys.exit(main())