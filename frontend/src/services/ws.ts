//! WebSocket 客户端服务

export interface WsMessage {
  type: string;
  id?: string;
  payload?: unknown;
  success?: boolean;
  error?: { code: string; message: string };
  timestamp: number;
}

export type MessageHandler = (message: WsMessage) => void;

class WebSocketClient {
  private ws: WebSocket | null = null;
  private url: string;
  private handlers: Map<string, MessageHandler[]> = new Map();
  private pendingRequests: Map<string, {
    resolve: (value: WsMessage) => void;
    reject: (error: Error) => void;
    timeout: ReturnType<typeof setTimeout>;
  }> = new Map();
  private reconnectTimer: ReturnType<typeof setTimeout> | null = null;
  private isConnected = false;
  private connectingPromise: Promise<void> | null = null;

  constructor(url: string) {
    this.url = url;
  }

  connect(): Promise<void> {
    // If already connected, return immediately
    if (this.isConnected && this.ws?.readyState === WebSocket.OPEN) {
      return Promise.resolve();
    }

    // If currently connecting, return the existing promise
    if (this.connectingPromise) {
      return this.connectingPromise;
    }

    this.connectingPromise = new Promise((resolve, reject) => {
      this.ws = new WebSocket(this.url);

      this.ws.onopen = () => {
        this.isConnected = true;
        this.connectingPromise = null;
        console.log('[WS] Connected');
        resolve();
      };

      this.ws.onerror = (error) => {
        console.error('[WS] Error:', error);
        this.connectingPromise = null;
        reject(new Error('WebSocket connection failed'));
      };

      this.ws.onclose = () => {
        this.isConnected = false;
        this.connectingPromise = null;
        console.log('[WS] Disconnected');
        this.cleanupPendingRequests();
        this.scheduleReconnect();
      };

      this.ws.onmessage = (event) => {
        // First: parse JSON
        let message: WsMessage;
        try {
          message = JSON.parse(event.data);
        } catch (e) {
          console.error('[WS] JSON parse failed:', e);
          console.error('[WS] Raw message:', event.data);
          console.error('[WS] Message length:', event.data?.length);
          return;
        }

        // Second: handle the parsed message (separate error handling)
        try {
          this.handleMessage(message);
        } catch (e) {
          console.error('[WS] Message handler failed:', e);
          console.error('[WS] Failed message:', message);
        }
      };
    });

    return this.connectingPromise;
  }

  private handleMessage(message: WsMessage) {
    // 处理 pending 请求
    if (message.id) {
      const pending = this.pendingRequests.get(message.id);
      if (pending) {
        clearTimeout(pending.timeout);
        this.pendingRequests.delete(message.id);
        if (message.success) {
          pending.resolve(message);
        } else {
          pending.reject(new Error(message.error?.message || 'Unknown error'));
        }
        return;
      }
    }

    // 处理订阅的消息
    const handlers = this.handlers.get(message.type) || [];
    handlers.forEach(handler => handler(message));
  }

  private cleanupPendingRequests() {
    this.pendingRequests.forEach(({ reject, timeout }) => {
      clearTimeout(timeout);
      reject(new Error('WebSocket disconnected'));
    });
    this.pendingRequests.clear();
  }

  private scheduleReconnect() {
    if (this.reconnectTimer) return;
    this.reconnectTimer = setTimeout(() => {
      this.reconnectTimer = null;
      this.connect().catch(() => {
        // 重新连接失败，下次 onclose 会再次触发
      });
    }, 3000);
  }

  /// Send a message and wait for response
  /// @param type - Message type
  /// @param payload - Message payload
  /// @param timeoutMs - Optional timeout in milliseconds (default: 30000)
  async send(type: string, payload: unknown = {}, timeoutMs?: number): Promise<WsMessage> {
    // Auto-connect if not connected
    if (!this.isConnected || !this.ws || this.ws.readyState !== WebSocket.OPEN) {
      await this.connect();
    }

    return new Promise((resolve, reject) => {
      if (!this.ws || this.ws.readyState !== WebSocket.OPEN) {
        reject(new Error('WebSocket not connected'));
        return;
      }

      const id = this.generateId();
      const message = { type, id, payload };
      const timeout = timeoutMs ?? 30000;  // Default 30 seconds

      const timer = setTimeout(() => {
        this.pendingRequests.delete(id);
        reject(new Error('Request timeout'));
      }, timeout);

      this.pendingRequests.set(id, {
        resolve,
        reject,
        timeout: timer,
      });

      this.ws.send(JSON.stringify(message));
    });
  }

  subscribe(type: string, handler: MessageHandler): () => void {
    const handlers = this.handlers.get(type) || [];
    handlers.push(handler);
    this.handlers.set(type, handlers);

    return () => {
      const handlers = this.handlers.get(type) || [];
      const index = handlers.indexOf(handler);
      if (index > -1) {
        handlers.splice(index, 1);
      }
    };
  }

  private generateId(): string {
    return `${Date.now()}-${Math.random().toString(36).slice(2, 9)}`;
  }

  disconnect() {
    if (this.reconnectTimer) {
      clearTimeout(this.reconnectTimer);
      this.reconnectTimer = null;
    }
    if (this.ws) {
      this.ws.close();
      this.ws = null;
    }
  }

  getConnectionStatus(): boolean {
    return this.isConnected;
  }
}

// 单例实例
let wsClient: WebSocketClient | null = null;

/**
 * 获取 WebSocket URL
 *
 * 优先级：
 * 1. 环境变量 VITE_WS_URL（开发/构建时指定）
 * 2. window.__WS_URL__（运行时通过 config.js 注入）
 * 3. 自动检测（使用当前页面的 host）
 */
function getWsUrl(): string {
  // 1. 环境变量
  if (import.meta.env.VITE_WS_URL) {
    return import.meta.env.VITE_WS_URL;
  }

  // 2. 运行时配置（通过 index.html 中的 <script> 设置）
  if ((window as any).__WS_URL__) {
    return (window as any).__WS_URL__;
  }

  // 3. 自动检测：使用当前页面的 host
  const protocol = window.location.protocol === 'https:' ? 'wss:' : 'ws:';
  const host = window.location.host;
  return `${protocol}//${host}/ws`;
}

export function getWsClient(): WebSocketClient {
  if (!wsClient) {
    const url = getWsUrl();
    console.log('[WS] Connecting to:', url);
    wsClient = new WebSocketClient(url);
  }
  return wsClient;
}

export function connectWs(): Promise<void> {
  return getWsClient().connect();
}

export function disconnectWs(): void {
  getWsClient().disconnect();
}