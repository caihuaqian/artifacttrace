//! External agent 内嵌交互式终端（resume claude/codex 会话）
//!
//! mount 时调 external_agents.open_terminal 拿 tool_context_id → 渲染 TerminalTab
//! （连 /ws/terminal/{tool_context_id}，复用 shell 工具的 PTY 通道）；
//! unmount 时调 external_agents.close_terminal kill PTY + 注销。

import { useEffect, useState } from 'react';
import { TerminalTab } from './TerminalTab';
import { externalAgentsOpenTerminal, type AgentInfo } from '../services/agentApi';
import { useBackgroundProcessesStore } from '../store/backgroundProcessesStore';
import type { TerminalTabInfo } from '../store/editor/types';
import { Loader2 } from './Icons';

interface ExternalTerminalPanelProps {
  taskId: string;
  agent: AgentInfo;
}

export function ExternalTerminalPanel({ taskId, agent }: ExternalTerminalPanelProps) {
  const [terminalInfo, setTerminalInfo] = useState<TerminalTabInfo | null>(null);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    let closed = false;
    // open_terminal 后端幂等：切回复用时返回现有 tool_context_id，不重开 PTY。
    // unmount 不 close——PTY 保活，手动 kill 走 ToolOutputStatusBar。
    externalAgentsOpenTerminal(taskId, agent.id)
      .then((r) => {
        if (closed) return;
        // 即时刷新全局后台进程列表（Sider 角标 +1）
        useBackgroundProcessesStore.getState().fetch();
        setTerminalInfo({
          toolContextId: r.tool_context_id,
          toolCallId: `ext_${agent.id}`,
          toolName: 'external_agent',
          command: r.command,
          startTime: Date.now(),
          status: 'running',
          runId: '',
          taskId,
        });
      })
      .catch((e) => {
        if (!closed) setError(e instanceof Error ? e.message : String(e));
      });

    return () => {
      closed = true;
      // 不 close：PTY 保活
    };
  }, [taskId, agent.id]);

  if (error) {
    return (
      <div style={{
        height: '100%',
        display: 'flex',
        alignItems: 'center',
        justifyContent: 'center',
        padding: 16,
        color: 'var(--system-red)',
      }}>
        终端启动失败：{error}
      </div>
    );
  }

  if (!terminalInfo) {
    return (
      <div style={{
        height: '100%',
        display: 'flex',
        alignItems: 'center',
        justifyContent: 'center',
        gap: 8,
        color: 'var(--text-tertiary)',
      }}>
        <Loader2 size={16} className="animate-spin" />
        启动终端...
      </div>
    );
  }

  return (
    <div style={{ height: '100%', background: '#1e1e1e' }}>
      <TerminalTab tab={{ fileId: `ext-terminal-${terminalInfo.toolContextId}`, terminalInfo }} />
    </div>
  );
}
