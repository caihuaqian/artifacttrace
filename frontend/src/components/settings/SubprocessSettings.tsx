//! Subprocess Settings Page
//!
//! Layout: Left = Process Tree (FileTree style), Right = Terminal Panel (xterm.js + WebSocket)
//!
//! Categories:
//! - MCP Server (from persistent_services.json, type mcp_stdio/mcp_http)
//! - Chrome (from persistent_services.json, type chrome)
//! - Daemon (from persistent_services.json, type daemon)
//! - Background (running processes not in persistent_services, like shell tasks)
//!
//! Uses:
//! - listPersistentServices API for configured services
//! - toolsListRunning API for running processes
//! - start/stopPersistentService API for control

import { useState, useEffect, useRef } from 'react';
import { useTranslation } from 'react-i18next';
import { Terminal } from '@xterm/xterm';
import { FitAddon } from '@xterm/addon-fit';
import { WebLinksAddon } from '@xterm/addon-web-links';
import '@xterm/xterm/css/xterm.css';
import {
  Button,
  Tag,
  Typography,
  Spin,
  Empty,
  message,
} from 'antd';
import {
  ReloadOutlined,
  StopOutlined,
  CloseOutlined,
  LoadingOutlined,
  ApiOutlined,
  CodeOutlined,
  GlobalOutlined,
  CloudServerOutlined,
  PlayCircleOutlined,
  ChromeOutlined,
} from '@ant-design/icons';
import {
  toolsListRunning,
  toolsCancel,
  listPersistentServices,
  startPersistentService,
  stopPersistentService,
  type BackgroundToolStatusInfo,
  type PersistentServiceConfig,
} from '../../services/api';

const { Text } = Typography;

/// Combined node for tree display
interface TreeNode {
  key: string;
  label: string;
  pid?: number;
  status: 'running' | 'stopped' | 'configured';
  icon: React.ReactNode;
  isConfigured: boolean; // from persistent_services.json
  isRunning: boolean; // from ToolContextRegistry
  toolContextId?: string;
  serviceConfig?: PersistentServiceConfig;
  processInfo?: BackgroundToolStatusInfo;
  children: TreeNode[];
}

/// Tab type for subprocess terminal
interface SubprocessTab {
  id: string;
  name: string;
  pid?: number;
  status: 'running' | 'completed' | 'failed' | 'cancelled';
}

/// Build tree from persistent services + running processes
function buildCombinedTree(
  services: PersistentServiceConfig[],
  processes: BackgroundToolStatusInfo[]
): TreeNode[] {
  // Create lookup for running processes by persistent_name
  const runningByPersistentName: Record<string, BackgroundToolStatusInfo> = {};
  for (const proc of processes) {
    // ToolContext has persistent_name field for persistent services
    if (proc.persistent_name) {
      runningByPersistentName[proc.persistent_name] = proc;
    }
  }

  // Category config
  const categoryConfig: Record<string, { icon: React.ReactNode; label: string; types: string[] }> = {
    mcp_server: { icon: <ApiOutlined />, label: 'MCP Server', types: ['mcp_stdio', 'mcp_http'] },
    chrome: { icon: <ChromeOutlined />, label: 'Chrome', types: ['chrome'] },
    daemon: { icon: <CloudServerOutlined />, label: 'Daemon', types: ['daemon', 'script'] },
    background: { icon: <CodeOutlined />, label: 'Background', types: [] }, // for ad-hoc processes
  };

  // Build category trees
  const categories: TreeNode[] = [];

  // MCP Server category
  const mcpServices = services.filter(s => s.type === 'mcp_stdio' || s.type === 'mcp_http');
  if (mcpServices.length > 0) {
    categories.push({
      key: 'category_mcp_server',
      label: categoryConfig.mcp_server.label,
      icon: categoryConfig.mcp_server.icon,
      status: 'configured',
      isConfigured: false,
      isRunning: false,
      children: mcpServices.map(s => {
        const running = runningByPersistentName[s.name];
        return {
          key: `service_${s.name}`,
          label: s.name,
          pid: running?.pid,
          status: running ? 'running' : (s.autoStart ? 'configured' : 'stopped'),
          icon: running ? <LoadingOutlined /> : <ApiOutlined />,
          isConfigured: true,
          isRunning: !!running,
          toolContextId: running?.tool_context_id,
          serviceConfig: s,
          children: [],
        };
      }),
    });
  }

  // Chrome category
  const chromeServices = services.filter(s => s.type === 'chrome');
  if (chromeServices.length > 0) {
    categories.push({
      key: 'category_chrome',
      label: categoryConfig.chrome.label,
      icon: categoryConfig.chrome.icon,
      status: 'configured',
      isConfigured: false,
      isRunning: false,
      children: chromeServices.map(s => {
        const running = runningByPersistentName[s.name];
        return {
          key: `service_${s.name}`,
          label: s.name,
          pid: running?.pid,
          status: running ? 'running' : (s.autoStart ? 'configured' : 'stopped'),
          icon: running ? <LoadingOutlined /> : <ChromeOutlined />,
          isConfigured: true,
          isRunning: !!running,
          toolContextId: running?.tool_context_id,
          serviceConfig: s,
          children: [],
        };
      }),
    });
  }

  // Daemon category
  const daemonServices = services.filter(s => s.type === 'daemon' || s.type === 'script');
  if (daemonServices.length > 0) {
    categories.push({
      key: 'category_daemon',
      label: categoryConfig.daemon.label,
      icon: categoryConfig.daemon.icon,
      status: 'configured',
      isConfigured: false,
      isRunning: false,
      children: daemonServices.map(s => {
        const running = runningByPersistentName[s.name];
        return {
          key: `service_${s.name}`,
          label: s.name,
          pid: running?.pid,
          status: running ? 'running' : (s.autoStart ? 'configured' : 'stopped'),
          icon: running ? <LoadingOutlined /> : <CloudServerOutlined />,
          isConfigured: true,
          isRunning: !!running,
          toolContextId: running?.tool_context_id,
          serviceConfig: s,
          children: [],
        };
      }),
    });
  }

  // Background category - processes not in persistent_services
  const backgroundProcesses = processes.filter(p => !p.persistent_name);
  if (backgroundProcesses.length > 0) {
    categories.push({
      key: 'category_background',
      label: categoryConfig.background.label,
      icon: categoryConfig.background.icon,
      status: 'configured',
      isConfigured: false,
      isRunning: false,
      children: backgroundProcesses.map(p => ({
        key: p.tool_context_id,
        label: p.tool_name,
        pid: p.pid,
        status: p.status,
        icon: p.status === 'running' ? <LoadingOutlined /> : <CodeOutlined />,
        isConfigured: false,
        isRunning: p.status === 'running',
        toolContextId: p.tool_context_id,
        processInfo: p,
        children: [],
      })),
    });
  }

  return categories;
}

/// Process Tree Node Component
function ProcessTreeItem({
  node,
  level,
  selectedKey,
  onSelect,
  expandedKeys,
  onToggleExpand,
  onStart,
  onStop,
  operating,
}: {
  node: TreeNode;
  level: number;
  selectedKey: string | null;
  onSelect: (key: string) => void;
  expandedKeys: Set<string>;
  onToggleExpand: (key: string) => void;
  onStart?: (name: string) => void;
  onStop?: (name: string) => void;
  operating: string | null;
}) {
  const isExpanded = expandedKeys.has(node.key);
  const isSelected = selectedKey === node.key;
  const hasChildren = node.children.length > 0;
  const isCategory = node.key.startsWith('category_');
  const serviceName = node.key.startsWith('service_') ? node.key.replace('service_', '') : null;
  const isOperating = operating === serviceName;

  const statusColor = node.status === 'running' ? 'green' : node.status === 'stopped' ? 'default' : 'blue';

  return (
    <div>
      <div
        className={`tree-node ${isSelected ? 'selected' : ''}`}
        style={{
          display: 'flex',
          alignItems: 'center',
          padding: '4px 8px',
          paddingLeft: level * 16 + 8,
          cursor: 'pointer',
          background: isSelected ? 'var(--accent-muted)' : 'transparent',
          borderRadius: 4,
          marginBottom: 2,
        }}
        onClick={() => {
          if (hasChildren) {
            onToggleExpand(node.key);
          } else {
            onSelect(node.key);
          }
        }}
      >
        {hasChildren && (
          <span style={{ marginRight: 4, fontSize: 10, color: 'var(--text-tertiary)' }}>
            {isExpanded ? '▼' : '▶'}
          </span>
        )}
        <span style={{ marginRight: 6, fontSize: 14 }}>{node.icon}</span>
        <span style={{ flex: 1, fontSize: 13, overflow: 'hidden', textOverflow: 'ellipsis', whiteSpace: 'nowrap' }}>
          {node.label}
        </span>
        {node.pid && (
          <Tag style={{ fontSize: 11, marginLeft: 4 }} color="default">{node.pid}</Tag>
        )}
        {hasChildren && node.children.length > 0 && (
          <Tag style={{ fontSize: 11, marginLeft: 4 }} color="blue">{node.children.length}</Tag>
        )}
        {!hasChildren && node.status && !isCategory && (
          <Tag style={{ fontSize: 11, marginLeft: 4 }} color={statusColor}>{node.status}</Tag>
        )}
        {/* Start/Stop buttons for configured services */}
        {!hasChildren && node.isConfigured && node.serviceConfig && (
          <>
            {!node.isRunning && (
              <Button
                size="small"
                type="primary"
                icon={<PlayCircleOutlined />}
                onClick={(e) => {
                  e.stopPropagation();
                  if (serviceName && onStart) onStart(serviceName);
                }}
                loading={isOperating}
                style={{ marginLeft: 4, fontSize: 11 }}
              />
            )}
            {node.isRunning && (
              <Button
                size="small"
                danger
                icon={<StopOutlined />}
                onClick={(e) => {
                  e.stopPropagation();
                  if (serviceName && onStop) onStop(serviceName);
                }}
                loading={isOperating}
                style={{ marginLeft: 4, fontSize: 11 }}
              />
            )}
          </>
        )}
      </div>
      {isExpanded && hasChildren && (
        <div>
          {node.children.map(child => (
            <ProcessTreeItem
              key={child.key}
              node={child}
              level={level + 1}
              selectedKey={selectedKey}
              onSelect={onSelect}
              expandedKeys={expandedKeys}
              onToggleExpand={onToggleExpand}
              onStart={onStart}
              onStop={onStop}
              operating={operating}
            />
          ))}
        </div>
      )}
    </div>
  );
}

/// Subprocess Tab Bar Component
function SubprocessTabBar({
  tabs,
  activeTabId,
  onTabClick,
  onTabClose,
}: {
  tabs: SubprocessTab[];
  activeTabId: string | null;
  onTabClick: (id: string) => void;
  onTabClose: (id: string) => void;
}) {
  if (tabs.length === 0) return null;

  return (
    <div className="tab-bar" style={{ background: '#f5f5f5', borderBottom: '1px solid #e0e0e0', marginBottom: 8 }}>
      {tabs.map(tab => (
        <div
          key={tab.id}
          className={`tab-item ${tab.id === activeTabId ? 'active' : ''}`}
          style={{
            background: tab.id === activeTabId ? '#ffffff' : 'transparent',
            color: '#333',
            border: tab.id === activeTabId ? '1px solid #e0e0e0' : '1px solid transparent',
            borderBottom: tab.id === activeTabId ? '1px solid #ffffff' : 'none',
            borderRadius: '4px 4px 0 0',
            marginBottom: '-1px',
          }}
          onClick={() => onTabClick(tab.id)}
        >
          {tab.status === 'running' && <LoadingOutlined style={{ marginRight: 6, fontSize: 12, color: '#1890ff' }} />}
          {tab.status !== 'running' && <CodeOutlined style={{ marginRight: 6 }} />}
          <span className="tab-title">{tab.name}</span>
          {tab.pid && <span style={{ marginLeft: 6, fontSize: 11, color: '#888' }}>(PID: {tab.pid})</span>}
          <CloseOutlined
            className="tab-close"
            style={{ color: '#666', marginLeft: 6 }}
            onClick={(e) => {
              e.stopPropagation();
              onTabClose(tab.id);
            }}
          />
        </div>
      ))}
    </div>
  );
}

/// Terminal Panel Component (xterm.js + WebSocket)
function TerminalPanel({
  toolContextId,
  pid,
  status,
  processName,
  sourceType,
  onRefresh,
}: {
  toolContextId: string;
  pid?: number;
  status: 'running' | 'completed' | 'failed' | 'cancelled';
  processName: string;
  sourceType?: 'shell' | 'mcp_stdio' | 'chrome' | 'daemon' | 'script';
  onRefresh: () => void;
}) {
  const terminalRef = useRef<HTMLDivElement>(null);
  const xtermRef = useRef<Terminal | null>(null);
  const fitAddonRef = useRef<FitAddon | null>(null);
  const wsRef = useRef<WebSocket | null>(null);
  const [initialized, setInitialized] = useState(false);

  const isReadOnly = sourceType === 'mcp_stdio' || sourceType === 'mcp_http' || sourceType === 'chrome';
  // shell, script, daemon all use PTY - daemon runs via execute_with_pty
  const hasPty = sourceType === 'shell' || sourceType === 'script' || sourceType === 'daemon';

  // Create xterm.js
  useEffect(() => {
    if (!terminalRef.current) return;

    const terminal = new Terminal({
      fontSize: 14,
      fontFamily: 'Menlo, Monaco, "Courier New", monospace',
      theme: {
        background: '#ffffff',
        foreground: '#333333',
        cursor: isReadOnly ? '#999999' : '#333333',
        selectionBackground: '#b3d7ff',
      },
      cursorBlink: !isReadOnly,
      scrollback: 10000,
      disableStdin: isReadOnly,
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

    const handleResize = () => {
      if (fitAddonRef.current && xtermRef.current) {
        fitAddonRef.current.fit();
        if (wsRef.current?.readyState === WebSocket.OPEN && xtermRef.current.cols && xtermRef.current.rows) {
          wsRef.current.send(JSON.stringify({
            type: 'pty_resize',
            cols: xtermRef.current.cols,
            rows: xtermRef.current.rows,
          }));
        }
      }
    };

    window.addEventListener('resize', handleResize);
    const resizeObserver = new ResizeObserver(handleResize);
    resizeObserver.observe(terminalRef.current);

    let isComposing = false;
    terminalRef.current.addEventListener('compositionstart', () => isComposing = true);
    terminalRef.current.addEventListener('compositionend', () => isComposing = false);

    terminal.onData((data) => {
      if (isComposing) return;
      if (wsRef.current?.readyState === WebSocket.OPEN) {
        const bytes = new TextEncoder().encode(data);
        const binaryString = Array.from(bytes, b => String.fromCharCode(b)).join('');
        wsRef.current.send(JSON.stringify({
          type: 'pty_input',
          data: btoa(binaryString),
        }));
      }
    });

    return () => {
      window.removeEventListener('resize', handleResize);
      resizeObserver.disconnect();
      wsRef.current?.close();
      xtermRef.current?.dispose();
      xtermRef.current = null;
      fitAddonRef.current = null;
      wsRef.current = null;
    };
  }, []);

  // WebSocket connection (only for processes with PTY)
  useEffect(() => {
    if (!xtermRef.current || !hasPty) return;

    const terminal = xtermRef.current;
    terminal.clear();
    terminal.writeln(`\x1b[32m[Connecting to ${processName}...]\x1b[0m`);

    const wsUrl = `${location.protocol === 'https:' ? 'wss:' : 'ws:'}//${location.host}/ws/terminal/${toolContextId}`;
    const ws = new WebSocket(wsUrl);
    wsRef.current = ws;

    ws.onopen = () => {
      if (isReadOnly) {
        terminal.writeln('\x1b[33m[Connected - Read Only]\x1b[0m');
      } else {
        terminal.writeln('\x1b[32m[Connected]\x1b[0m');
      }
      if (terminal.cols && terminal.rows) {
        ws.send(JSON.stringify({ type: 'pty_resize', cols: terminal.cols, rows: terminal.rows }));
      }
    };

    ws.onmessage = (event) => {
      try {
        const msg = JSON.parse(event.data);
        if (msg.type === 'pty_clear') {
          terminal.clear();
        } else if (msg.type === 'pty_history' || msg.type === 'pty_output') {
          if (msg.encoding === 'base64' && msg.data) {
            const decoded = new TextDecoder().decode(Uint8Array.from(atob(msg.data), c => c.charCodeAt(0)));
            terminal.write(decoded);
            terminal.scrollToBottom();
          } else if (msg.data) {
            terminal.write(msg.data);
            terminal.scrollToBottom();
          }
        } else if (msg.type === 'pty_closed') {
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
          ws.close();
          onRefresh();
        }
      } catch (e) {
        terminal.writeln('\x1b[31m[Malformed message]\x1b[0m');
      }
    };

    ws.onerror = () => terminal.writeln('\x1b[31m[WebSocket error]\x1b[0m');
    ws.onclose = () => {
      if (status === 'running') {
        terminal.writeln('\x1b[33m[Disconnected - process may still be running]\x1b[0m');
      } else {
        terminal.writeln('\x1b[33m[Disconnected]\x1b[0m');
      }
    };

    return () => {
      ws.close();
      wsRef.current = null;
    };
  }, [toolContextId, processName, status, onRefresh]);

  // Display static info for processes without PTY
  useEffect(() => {
    if (!xtermRef.current || hasPty) return;

    const terminal = xtermRef.current;
    terminal.clear();
    terminal.writeln(`\x1b[1;34m[${processName}]\x1b[0m`);
    terminal.writeln('');
    terminal.writeln(`\x1b[2mProcess Type:\x1b[0m ${sourceType || 'unknown'}`);
    terminal.writeln(`\x1b[2mStatus:\x1b[0m ${status}`);
    if (sourceType === 'chrome') {
      terminal.writeln('\x1b[2mMode:\x1b[0m CDP (Chrome DevTools Protocol)');
    } else if (sourceType === 'mcp_stdio') {
      terminal.writeln('\x1b[2mMode:\x1b[0m JSON-RPC over stdio');
    } else if (sourceType === 'mcp_http') {
      terminal.writeln('\x1b[2mMode:\x1b[0m JSON-RPC over HTTP');
    }
    terminal.writeln('');
    terminal.writeln(`\x1b[3;33m[No PTY - Terminal streaming not available]\x1b[0m`);
    terminal.writeln('');
    terminal.writeln('\x1b[2mTo view logs, check the log file in .at/logs directory\x1b[0m');
  }, [toolContextId, processName, status, sourceType, hasPty]);

  const handleCancel = async () => {
    try {
      await toolsCancel(toolContextId, true);
      onRefresh();
    } catch (e) {
      console.error('Failed to cancel:', e);
    }
  };

  return (
    <div style={{ display: 'flex', flexDirection: 'column', height: '100%', background: '#ffffff', border: '1px solid #e0e0e0', borderRadius: 4 }}>
      <div ref={terminalRef} style={{ flex: 1, padding: 8, minHeight: 0 }} />
      <div style={{
        padding: '6px 12px',
        background: '#f5f5f5',
        color: '#666666',
        fontSize: 12,
        borderTop: '1px solid #e0e0e0',
        display: 'flex',
        alignItems: 'center',
        justifyContent: 'space-between',
        gap: '8px',
      }}>
        <span style={{ flex: 1, overflow: 'hidden', textOverflow: 'ellipsis', whiteSpace: 'nowrap' }}>
          {pid && <span style={{ color: '#1890ff' }}>PID: {pid}</span>}
          {' | '}
          {toolContextId.slice(0, 12)}...
          {' | '}
          {status}
          {isReadOnly && ' | [Read Only]'}
          {!initialized && ' | Initializing...'}
        </span>
        {status === 'running' && (
          <Button
            size="small"
            danger
            icon={<StopOutlined />}
            onClick={handleCancel}
          >
            Cancel
          </Button>
        )}
      </div>
    </div>
  );
}

/// Empty Panel when no process selected
function EmptyPanel() {
  const { t } = useTranslation();
  return (
    <div style={{
      display: 'flex',
      justifyContent: 'center',
      alignItems: 'center',
      height: '100%',
      background: '#ffffff',
      border: '1px solid #e0e0e0',
      borderRadius: 4,
      color: '#888',
    }}>
      <Empty description={t('subprocess.selectProcess')} style={{ color: '#888' }} />
    </div>
  );
}

export default function SubprocessSettings() {
  const { t } = useTranslation();
  const [services, setServices] = useState<PersistentServiceConfig[]>([]);
  const [processes, setProcesses] = useState<BackgroundToolStatusInfo[]>([]);
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState<string | null>(null);
  const [operating, setOperating] = useState<string | null>(null);

  const [tabs, setTabs] = useState<SubprocessTab[]>([]);
  const [activeTabId, setActiveTabId] = useState<string | null>(null);
  const [expandedKeys, setExpandedKeys] = useState<Set<string>>(new Set());

  /// Load both persistent services and running processes
  const loadData = async () => {
    setLoading(true);
    setError(null);
    try {
      const [servicesResult, processesResult] = await Promise.all([
        listPersistentServices(),
        toolsListRunning(),
      ]);
      setServices(servicesResult);
      setProcesses(processesResult.tools);

      // Auto-expand all category nodes
      const tree = buildCombinedTree(servicesResult, processesResult.tools);
      const newExpandedKeys = new Set<string>();
      for (const cat of tree) {
        newExpandedKeys.add(cat.key);
      }
      setExpandedKeys(newExpandedKeys);

      // Update existing tabs' status
      setTabs(prevTabs => prevTabs.map(tab => {
        const proc = processesResult.tools.find(p => p.tool_context_id === tab.id);
        return proc ? { ...tab, status: proc.status } : tab;
      }));
    } catch (err) {
      setError(err instanceof Error ? err.message : 'Failed to load');
    } finally {
      setLoading(false);
    }
  };

  useEffect(() => {
    loadData();
    const interval = setInterval(loadData, 10000);
    return () => clearInterval(interval);
  }, []);

  /// Start service
  const handleStart = async (name: string) => {
    setOperating(name);
    try {
      await startPersistentService(name);
      message.success(`服务 ${name} 已启动`);
      await loadData();
    } catch (e) {
      message.error(`启动失败: ${e}`);
    } finally {
      setOperating(null);
    }
  };

  /// Stop service
  const handleStop = async (name: string) => {
    setOperating(name);
    try {
      await stopPersistentService(name);
      message.success(`服务 ${name} 已停止`);
      await loadData();
    } catch (e) {
      message.error(`停止失败: ${e}`);
    } finally {
      setOperating(null);
    }
  };

  const combinedTree = buildCombinedTree(services, processes);

  /// Get node info by key
  const getNodeByKey = (key: string): TreeNode | undefined => {
    for (const cat of combinedTree) {
      if (cat.key === key) return cat;
      for (const child of cat.children) {
        if (child.key === key) return child;
      }
    }
    return undefined;
  };

  const handleToggleExpand = (key: string) => {
    setExpandedKeys(prev => {
      const next = new Set(prev);
      if (next.has(key)) next.delete(key);
      else next.add(key);
      return next;
    });
  };

  const handleTreeSelect = (key: string) => {
    const node = getNodeByKey(key);
    if (!node || !node.toolContextId) return;

    const existingTab = tabs.find(t => t.id === node.toolContextId);
    if (!existingTab) {
      setTabs(prev => [...prev, { id: node.toolContextId!, name: node.label, pid: node.pid, status: node.status }]);
    }
    setActiveTabId(node.toolContextId);
  };

  const handleTabClick = (id: string) => setActiveTabId(id);
  const handleTabClose = (id: string) => {
    setTabs(prev => prev.filter(t => t.id !== id));
    if (activeTabId === id) {
      const remainingTabs = tabs.filter(t => t.id !== id);
      setActiveTabId(remainingTabs.length > 0 ? remainingTabs[0].id : null);
    }
  };

  const activeProcess = processes.find(p => p.tool_context_id === activeTabId);
  const activeService = services.find(s => runningByPersistentName(s.name)?.tool_context_id === activeTabId);

  // Helper function (defined inside component for closure)
  function runningByPersistentName(name: string): BackgroundToolStatusInfo | undefined {
    return processes.find(p => p.persistent_name === name);
  }

  if (loading && processes.length === 0 && services.length === 0) {
    return (
      <div style={{ display: 'flex', justifyContent: 'center', padding: '48px' }}>
        <Spin size="large" />
      </div>
    );
  }

  if (error) {
    return (
      <div style={{ padding: '24px' }}>
        <Text type="danger">{error}</Text>
        <Button onClick={loadData} style={{ marginTop: 16 }}>Retry</Button>
      </div>
    );
  }

  return (
    <div style={{
      display: 'flex',
      height: '100%',
      overflow: 'hidden',
      background: 'var(--bg)',
    }}>
      {/* Left: Process Tree */}
      <div style={{
        width: 280,
        height: '100%',
        borderRight: '1px solid var(--separator)',
        display: 'flex',
        flexDirection: 'column',
        flexShrink: 0,
        overflow: 'hidden',
      }}>
        {/* Header */}
        <div style={{
          padding: 'var(--space-2) var(--space-4)',
          fontSize: 'var(--text-caption1)',
          color: 'var(--text-tertiary)',
          borderBottom: '1px solid var(--separator)',
          display: 'flex',
          alignItems: 'center',
          justifyContent: 'space-between',
          gap: 'var(--space-2)',
          flexShrink: 0,
        }}>
          <Text type="secondary" style={{ fontSize: 12 }}>
            {services.length} 配置 / {processes.length} 运行
          </Text>
          <Button
            size="small"
            icon={<ReloadOutlined />}
            onClick={loadData}
            loading={loading}
          >
            {t('common.refresh')}
          </Button>
        </div>

        {/* Tree */}
        <div style={{ flex: 1, overflow: 'auto', padding: '8px' }}>
          {combinedTree.map(node => (
            <ProcessTreeItem
              key={node.key}
              node={node}
              level={0}
              selectedKey={activeTabId}
              onSelect={handleTreeSelect}
              expandedKeys={expandedKeys}
              onToggleExpand={handleToggleExpand}
              onStart={handleStart}
              onStop={handleStop}
              operating={operating}
            />
          ))}
        </div>
      </div>

      {/* Right: Terminal Panel */}
      <div style={{
        flex: 1,
        height: '100%',
        overflow: 'hidden',
        display: 'flex',
        flexDirection: 'column',
      }}>
        <SubprocessTabBar
          tabs={tabs}
          activeTabId={activeTabId}
          onTabClick={handleTabClick}
          onTabClose={handleTabClose}
        />

        <div style={{ flex: 1, overflow: 'hidden', padding: '8px', background: 'var(--bg-secondary)' }}>
          {activeProcess ? (
            <TerminalPanel
              toolContextId={activeProcess.tool_context_id}
              pid={activeProcess.pid}
              status={activeProcess.status}
              processName={activeProcess.tool_name}
              sourceType={activeProcess.source_type}
              onRefresh={loadData}
            />
          ) : (
            <EmptyPanel />
          )}
        </div>
      </div>
    </div>
  );
}