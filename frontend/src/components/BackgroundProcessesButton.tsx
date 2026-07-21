//! 全局后台进程入口（Sider 底部）+ 列表 popover
//!
//! 跨 task 总览所有 running tool_context（external terminal + shell 工具 + persistent），
//! 防泄露：在任何页面（/tasks、/agents、/settings…）都能看到左下角角标 + 展开列表。
//! 列表分组：当前 task 的进程排前 → 明显分割线 → 其他 task 的进程。

import { useEffect, useState } from 'react';
import { useMatch } from 'react-router-dom';
import { Popover } from 'antd';
import { useBackgroundProcessesStore } from '../store/backgroundProcessesStore';
import type { BackgroundToolStatusInfo } from '../services/runApi';
import { Activity, X } from './Icons';

export function BackgroundProcessesButton() {
  const { processes, fetch, kill } = useBackgroundProcessesStore();
  const match = useMatch('/tasks/:taskId');
  const currentTaskId = match?.params.taskId;
  const [open, setOpen] = useState(false);

  // mount + 每 5s 轮询
  useEffect(() => {
    fetch();
    const id = setInterval(fetch, 5000);
    return () => clearInterval(id);
  }, [fetch]);

  const running = processes.filter((p) => p.status === 'running');
  const count = running.length;

  const current = currentTaskId ? running.filter((p) => p.task_id === currentTaskId) : [];
  const others = running.filter((p) => !currentTaskId || p.task_id !== currentTaskId);

  const renderItem = (p: BackgroundToolStatusInfo) => {
    const isExternal = p.tool_name === 'external_agent_terminal';
    // external terminal：显示 task_id / agent_id（替代 sid）
    const label = isExternal
      ? `${p.task_id} / ${p.agent_id || p.tool_call_id.replace(/^external_terminal_/, '')}`
      : `[${p.tool_name}] ${p.command || ''}`;
    return (
      <div
        key={p.tool_context_id}
        style={{ display: 'flex', alignItems: 'center', gap: 6, padding: '3px 0' }}
      >
        <span style={{ color: 'var(--system-blue)', fontSize: 10, flexShrink: 0 }}>●</span>
        <span
          title={label}
          style={{
            flex: 1,
            minWidth: 0,
            overflow: 'hidden',
            textOverflow: 'ellipsis',
            whiteSpace: 'nowrap',
            fontSize: 12,
            color: 'var(--text-primary)',
          }}
        >
          {label}
        </span>
        <button
          onClick={() => kill(p.tool_context_id)}
          title="终止"
          style={{
            border: 'none',
            background: 'transparent',
            cursor: 'pointer',
            color: 'var(--system-red)',
            padding: 0,
            display: 'flex',
            flexShrink: 0,
          }}
        >
          <X size={11} />
        </button>
      </div>
    );
  };

  const content = (
    <div style={{ minWidth: 280, maxWidth: 360, maxHeight: 400, overflow: 'auto' }}>
      {count === 0 ? (
        <div style={{ color: 'var(--text-tertiary)', fontSize: 12, padding: '8px 4px' }}>
          无后台进程
        </div>
      ) : (
        <>
          {current.length > 0 && (
            <>
              <div style={{ color: 'var(--text-tertiary)', fontSize: 11, marginBottom: 2 }}>
                当前任务
              </div>
              {current.map(renderItem)}
            </>
          )}
          {others.length > 0 && (
            <>
              {current.length > 0 && (
                <div style={{ borderTop: '1px solid var(--separator)', margin: '6px 0' }} />
              )}
              <div style={{ color: 'var(--text-tertiary)', fontSize: 11, marginBottom: 2 }}>
                其他任务
              </div>
              {others.map(renderItem)}
            </>
          )}
        </>
      )}
    </div>
  );

  return (
    <div
      style={{
        padding: '8px',
        display: 'flex',
        justifyContent: 'center',
        borderBottom: '1px solid #f0f0f0',
      }}
    >
      <Popover
        content={content}
        trigger="click"
        open={open}
        onOpenChange={setOpen}
        placement="rightTop"
      >
        <button
          title="后台进程"
          style={{
            background: 'transparent',
            border: 'none',
            cursor: 'pointer',
            position: 'relative',
            display: 'flex',
            alignItems: 'center',
            justifyContent: 'center',
            padding: 4,
            color: '#666',
          }}
        >
          <Activity size={16} />
          {count > 0 && (
            <span
              style={{
                position: 'absolute',
                top: -2,
                right: -6,
                background: 'var(--system-red)',
                color: 'white',
                fontSize: 9,
                borderRadius: 8,
                padding: '0 4px',
                minWidth: 14,
                height: 14,
                lineHeight: '14px',
                textAlign: 'center',
              }}
            >
              {count}
            </span>
          )}
        </button>
      </Popover>
    </div>
  );
}
