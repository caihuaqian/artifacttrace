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
export type ReconnectHandler = () => void;
export type ConnectHandler = () => void;

class WebSocketClient {
  private ws: WebSocket | null = null;
  private url: string;
  private handlers: Map<string, MessageHandler[]> = new Map();
  private reconnectHandlers: Set<ReconnectHandler> = new Set();
  private connectHandlers: Set<ConnectHandler> = new Set();
  private pendingRequests: Map<string, {
    resolve: (value: WsMessage) => void;
    reject: (error: Error) => void;
    timeout: ReturnType<typeof setTimeout>;
  }> = new Map();
  private reconnectTimer: ReturnType<typeof setTimeout> | null = null;
  private isConnected = false;
  private wasConnected = false;  // 标记是否曾经连接过（用于区分首次连接和重连）
  private connectingPromise: Promise<void> | null = null;
  private connectingResolve: (() => void) | null = null;
  private connectingReject: ((error: Error) => void) | null = null;
  private heartbeatTimer: ReturnType<typeof setInterval> | null = null;
  private intentionalDisconnect = false;  // Flag to prevent reconnect after intentional disconnect

  constructor(url: string) {
    this.url = url;
  }

  /// 注册重连回调 - 重连成功后会被调用，用于重新初始化状态
  onReconnect(handler: ReconnectHandler): () => void {
    this.reconnectHandlers.add(handler);
    return () => {
      this.reconnectHandlers.delete(handler);
    };
  }

  /// 注册首次连接回调 - 首次收到 connected 消息时调用
  onConnect(handler: ConnectHandler): () => void {
    this.connectHandlers.add(handler);
    return () => {
      this.connectHandlers.delete(handler);
    };
  }

  connect(): Promise<void> {
    console.log('[WS] connect() called, isConnected=', this.isConnected, 'ws=', this.ws ? 'exists' : 'null');

    // If already connected, return immediately
    if (this.isConnected && this.ws?.readyState === WebSocket.OPEN) {
      console.log('[WS] Already connected, returning immediately');
      return Promise.resolve();
    }

    // If currently connecting, return the existing promise
    if (this.connectingPromise) {
      console.log('[WS] Already connecting, returning existing promise');
      return this.connectingPromise;
    }

    console.log('[WS] Creating new WebSocket to:', this.url);
    this.connectingPromise = new Promise((resolve, reject) => {
      this.connectingResolve = resolve;
      this.connectingReject = reject;
      this.ws = new WebSocket(this.url);

      this.ws.onopen = () => {
        console.log('[WS] Socket opened, waiting for connected message...');
        // Don't resolve yet - wait for server's "connected" message
        // Start heartbeat to keep connection alive
        this.startHeartbeat();
      };

      this.ws.onerror = (error) => {
        console.error('[WS] Error:', error);
        this.stopHeartbeat();
        const reject = this.connectingReject;
        this.connectingPromise = null;
        this.connectingResolve = null;
        this.connectingReject = null;
        if (reject) {
          reject(new Error('WebSocket connection failed'));
        }
      };

      this.ws.onclose = () => {
        this.ws = null;  // Clear ws reference immediately
        this.isConnected = false;
        console.log('[WS] Disconnected');
        this.stopHeartbeat();
        this.cleanupPendingRequests();
        this.connectingPromise = null;
        this.connectingResolve = null;
        this.connectingReject = null;
        // Only schedule reconnect if this wasn't an intentional disconnect
        if (!this.intentionalDisconnect) {
          this.scheduleReconnect();
        }
      };

      this.ws.onmessage = (event) => {
        // First: parse JSON
        let message: WsMessage;
        try {
          message = JSON.parse(event.data);
        } catch (e) {
          console.error('[WS] JSON parse failed:', e);
          console.error('[WS] Raw message:', event.data);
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
    // Handle "connected" message from server - this is the real connection success
    if (message.type === 'connected') {
      const isReconnect = this.wasConnected;
      this.isConnected = true;
      this.wasConnected = true;
      this.intentionalDisconnect = false;  // Reset flag - allow reconnect if disconnected later
      this.connectingPromise = null;
      console.log('[WS] Server connected', isReconnect ? '(reconnect)' : '(first connect)',
        'sessionId:', (message.payload as any)?.sessionId);

      // Resolve the connect promise
      if (this.connectingResolve) {
        this.connectingResolve();
        this.connectingResolve = null;
        this.connectingReject = null;
      }

      // Call appropriate handlers
      if (isReconnect) {
        this.invokeReconnectHandlers();
      } else {
        this.invokeConnectHandlers();
      }
      return;
    }

    // 收到 pong 响应，连接活跃（心跳成功）
    if (message.type === 'ping' && message.success) {
      console.log('[WS] Heartbeat pong received');
      return;
    }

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
    console.log('[WS] Scheduling reconnect in 2 seconds...');
    this.reconnectTimer = setTimeout(() => {
      this.reconnectTimer = null;
      console.log('[WS] Attempting reconnect...');
      this.connect().catch((e) => {
        console.error('[WS] Reconnect failed:', e);
        // 重新连接失败，下次 onclose 会再次触发 scheduleReconnect
      });
    }, 2000);  // 2 seconds - faster reconnect for better user experience
  }

  /// Send a message and wait for response
  /// @param type - Message type
  /// @param payload - Message payload
  /// @param timeoutMs - Optional timeout in milliseconds (default: 30000)
  async send(type: string, payload: unknown = {}, timeoutMs?: number): Promise<WsMessage> {
    console.log('[WS] send() called: type=', type, 'payload=', payload);

    // Auto-connect if not connected
    if (!this.ws || this.ws.readyState !== WebSocket.OPEN) {
      console.log('[WS] Not connected, calling connect()...');
      await this.connect();
      console.log('[WS] connect() completed, now sending...');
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

  /// 调用所有重连回调
  private invokeReconnectHandlers() {
    console.log('[WS] Invoking reconnect handlers');
    this.reconnectHandlers.forEach(handler => {
      try {
        handler();
      } catch (e) {
        console.error('[WS] Reconnect handler failed:', e);
      }
    });
  }

  /// 调用所有首次连接回调
  private invokeConnectHandlers() {
    console.log('[WS] Invoking connect handlers');
    this.connectHandlers.forEach(handler => {
      try {
        handler();
      } catch (e) {
        console.error('[WS] Connect handler failed:', e);
      }
    });
  }

  /// Start heartbeat timer - send ping every 25 seconds
  private startHeartbeat() {
    if (this.heartbeatTimer) return;
    this.heartbeatTimer = setInterval(() => {
      if (this.ws && this.ws.readyState === WebSocket.OPEN) {
        // Send ping to keep connection alive
        this.ws.send(JSON.stringify({ type: 'ping' }));
        console.log('[WS] Sent heartbeat ping');
      }
    }, 25000); // 25 seconds (backend timeout is 120s, interval 30s)
  }

  private stopHeartbeat() {
    if (this.heartbeatTimer) {
      clearInterval(this.heartbeatTimer);
      this.heartbeatTimer = null;
    }
  }

  disconnect() {
    this.intentionalDisconnect = true;  // Prevent auto reconnect
    this.stopHeartbeat();
    if (this.reconnectTimer) {
      clearTimeout(this.reconnectTimer);
      this.reconnectTimer = null;
    }
    if (this.ws) {
      this.ws.close();
      this.ws = null;
    }
    this.isConnected = false;
    this.connectingPromise = null;
    this.connectingResolve = null;
    this.connectingReject = null;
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

/// 注册 WebSocket 重连回调 - 重连成功后调用，用于重新初始化状态
export function onWsReconnect(handler: ReconnectHandler): () => void {
  return getWsClient().onReconnect(handler);
}