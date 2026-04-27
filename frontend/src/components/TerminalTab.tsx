//! Terminal Tab Component - xterm.js WebSocket Terminal
//!
//! Renders a web terminal using xterm.js, connected to PTY via WebSocket.
//! Endpoint: ws://host/ws/terminal/{tool_context_id}
//!
//! Lifecycle:
//! - On mount: create xterm + ws
//! - On tab switch (different toolContextId): close old ws, open new ws (keep xterm)
//! - On tab close (component unmount): dispose xterm + close ws
//!
//! React Strict Mode note:
//! In dev mode, React mounts/unmounts/remounts to check cleanup.
//! We use delayed cleanup to avoid disposing xterm on the first (fake) unmount.

import { useEffect, useRef, useState } from 'react';
import { Terminal } from '@xterm/xterm';
import { FitAddon } from '@xterm/addon-fit';
import { WebLinksAddon } from '@xterm/addon-web-links';
import '@xterm/xterm/css/xterm.css';
import { useEditorStore } from '../store/editor';
import type { TerminalTabInfo } from '../store/editor/types';
import { toolsCancel } from '../services/runApi';

interface TerminalTabProps {
  tab: {
    fileId: string;
    terminalInfo?: TerminalTabInfo;
  };
}

export function TerminalTab({ tab }: TerminalTabProps) {
  const terminalRef = useRef<HTMLDivElement>(null);
  const xtermRef = useRef<Terminal | null>(null);
  const fitAddonRef = useRef<FitAddon | null>(null);
  const wsRef = useRef<WebSocket | null>(null);
  const reconnectTimeoutRef = useRef<number | null>(null);

  const [initialized, setInitialized] = useState(false);
  const { updateTerminalStatus } = useEditorStore();

  const terminalInfo = tab.terminalInfo;
  if (!terminalInfo) {
    return <div style={{ padding: 16, color: '#fff' }}>Invalid terminal tab - missing info</div>;
  }

  const { toolContextId, status } = terminalInfo;

  // 1. Create xterm.js (key ensures fresh instance for each toolContextId)
  useEffect(() => {
    if (!terminalRef.current) {
      return;
    }

    const terminal = new Terminal({
      fontSize: 14,
      fontFamily: 'Menlo, Monaco, "Courier New", monospace',
      theme: {
        background: '#1e1e1e',
        foreground: '#d4d4d4',
        cursor: '#ffffff',
        selectionBackground: '#264f78',
      },
      cursorBlink: true,
      scrollback: 10000,
      smoothScrollDuration: 50,
    });

    const fitAddon = new FitAddon();
    const webLinksAddon = new WebLinksAddon();
    terminal.loadAddon(fitAddon);
    terminal.loadAddon(webLinksAddon);
    terminal.open(terminalRef.current);
    fitAddon.fit();

    xtermRef.current = terminal;
    fitAddonRef.current = fitAddon;
    setInitialized(true);

    // Send pty_resize to backend
    const sendResize = () => {
      if (wsRef.current && wsRef.current.readyState === WebSocket.OPEN && terminal.cols && terminal.rows) {
        wsRef.current.send(JSON.stringify({
          type: 'pty_resize',
          cols: terminal.cols,
          rows: terminal.rows,
        }));
      }
    };

    // Handle resize - fit xterm and notify backend
    const handleResize = () => {
      if (fitAddonRef.current) {
        fitAddonRef.current.fit();
        sendResize();
      }
    };

    // 监听窗口 resize
    window.addEventListener('resize', handleResize);

    // 监听容器 resize（Editor 分割条调整）
    const resizeObserver = new ResizeObserver(() => {
      handleResize();
    });
    if (terminalRef.current) {
      resizeObserver.observe(terminalRef.current);
    }

    // Track IME composition state - must block input during composition
    // to prevent cursor jumping issues with CLI animations (like Claude's spinner)
    let isComposing = false;
    terminalRef.current.addEventListener('compositionstart', () => {
      isComposing = true;
    });
    terminalRef.current.addEventListener('compositionend', () => {
      isComposing = false;
    });

    // Handle user input - block during IME composition
    terminal.onData((data) => {
      // Skip input during IME composition - xterm.js will buffer it
      if (isComposing) return;

      if (wsRef.current && wsRef.current.readyState === WebSocket.OPEN) {
        const bytes = new TextEncoder().encode(data);
        const binaryString = Array.from(bytes, b => String.fromCharCode(b)).join('');
        const base64Data = btoa(binaryString);
        wsRef.current.send(JSON.stringify({
          type: 'pty_input',
          data: base64Data,
        }));
      }
    });

    // Cleanup on unmount
    return () => {
      window.removeEventListener('resize', handleResize);
      resizeObserver.disconnect();
      if (wsRef.current) {
        wsRef.current.close();
      }
      if (xtermRef.current) {
        xtermRef.current.dispose();
        xtermRef.current = null;
      }
      fitAddonRef.current = null;
      wsRef.current = null;
      setInitialized(false);
    };
  }, []); // Empty deps - component will be recreated when key changes

  // 2. WebSocket connection (key ensures fresh instance for each toolContextId)
  useEffect(() => {
    if (!xtermRef.current) {
      return;
    }

    const terminal = xtermRef.current;
    const wsUrl = `${location.protocol === 'https:' ? 'wss:' : 'ws:'}//${location.host}/ws/terminal/${toolContextId}`;
    const ws = new WebSocket(wsUrl);
    wsRef.current = ws;

    ws.onopen = () => {
      terminal.writeln('\x1b[32m[Connected to PTY]\x1b[0m');
      // 发送初始 resize
      if (terminal.cols && terminal.rows) {
        ws.send(JSON.stringify({
          type: 'pty_resize',
          cols: terminal.cols,
          rows: terminal.rows,
        }));
      }
    };

    ws.onmessage = (event) => {
      try {
        const msg = JSON.parse(event.data);
        handleMessage(msg, terminal);
      } catch (e) {
        terminal.writeln('\x1b[31m[Malformed message]\x1b[0m');
      }
    };

    ws.onerror = () => {
      terminal.writeln('\x1b[31m[WebSocket error]\x1b[0m');
    };

    ws.onclose = () => {
      if (status === 'running') {
        terminal.writeln('\x1b[33m[Disconnected - reconnecting...]\x1b[0m');
        // Reconnect logic could be added here if needed
      } else {
        terminal.writeln('\x1b[33m[Disconnected]\x1b[0m');
      }
    };

    const handleMessage = (msg: any, terminal: Terminal) => {
      switch (msg.type) {
        case 'pty_clear':
          // 清空 xterm（resize 前服务端发送）
          terminal.clear();
          break;

        case 'pty_history':
          if (msg.encoding === 'base64' && msg.data) {
            const binaryString = atob(msg.data);
            const bytes = Uint8Array.from(binaryString, c => c.charCodeAt(0));
            const decoded = new TextDecoder('utf-8').decode(bytes);
            terminal.write(decoded);
            terminal.scrollToBottom();
          } else if (msg.data) {
            terminal.write(msg.data);
            terminal.scrollToBottom();
          }
          break;

        case 'pty_output':
          if (msg.encoding === 'base64' && msg.data) {
            const binaryString = atob(msg.data);
            const bytes = Uint8Array.from(binaryString, c => c.charCodeAt(0));
            const decoded = new TextDecoder('utf-8').decode(bytes);
            terminal.write(decoded);
            terminal.scrollToBottom();
          } else if (msg.data) {
            terminal.write(msg.data);
            terminal.scrollToBottom();
          }
          break;

        case 'pty_closed':
          const exitCode = msg.exit_code ?? -1;
          const statusText = msg.status ?? 'completed';
          terminal.writeln('');
          if (statusText === 'completed') {
            terminal.writeln(`\x1b[32m[Process exited with code ${exitCode}]\x1b[0m`);
          } else if (statusText === 'failed') {
            terminal.writeln(`\x1b[31m[Process failed with code ${exitCode}]\x1b[0m`);
          } else if (statusText === 'cancelled') {
            terminal.writeln(`\x1b[33m[Process cancelled]\x1b[0m`);
          }
          updateTerminalStatus(toolContextId, statusText);
          if (wsRef.current) wsRef.current.close();
          break;
      }
    };

    // Cleanup on unmount
    return () => {
      if (reconnectTimeoutRef.current) {
        window.clearTimeout(reconnectTimeoutRef.current);
        reconnectTimeoutRef.current = null;
      }
      if (wsRef.current) {
        wsRef.current.close();
        wsRef.current = null;
      }
    };
  }, [toolContextId, status, updateTerminalStatus]);

  return (
    <div style={{ display: 'flex', flexDirection: 'column', height: '100%', background: '#1e1e1e' }}>
      <div ref={terminalRef} style={{ flex: 1, padding: 8, minHeight: 0 }} />
      <div style={{ padding: '4px 8px', background: '#252526', color: '#cccccc', fontSize: 12, display: 'flex', alignItems: 'center', justifyContent: 'space-between' }}>
        <span>
          {toolContextId.slice(0, 12)}... | {status === 'running' ? 'Running' : status === 'completed' ? 'Completed' : status === 'failed' ? 'Failed' : 'Cancelled'}
          {!initialized && ' | Initializing...'}
        </span>
        {status === 'running' && (
          <button
            onClick={async () => {
              try {
                const result = await toolsCancel(toolContextId, true);
                if (result.cancelled) {
                  updateTerminalStatus(toolContextId, 'cancelled');
                  if (wsRef.current) wsRef.current.close();
                }
              } catch (e) {
                console.error('[TerminalTab] Cancel failed:', e);
              }
            }}
            style={{ padding: '2px 8px', background: '#d32f2f', color: '#fff', border: 'none', borderRadius: 2, cursor: 'pointer' }}
          >
            Cancel
          </button>
        )}
      </div>
    </div>
  );
}