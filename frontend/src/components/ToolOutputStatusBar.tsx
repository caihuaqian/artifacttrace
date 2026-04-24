//! Tool Output Status Bar component - shows running tools list
//!
//! Features:
//! - Shows running tools count badge
//! - Click to open in editor tab for full output
//! - Calls tools.list_running on mount to get full command and runId
//! - Dropdown uses absolute positioning (doesn't affect parent height)

import { useState, useMemo, useEffect, useRef } from 'react';
import { useTranslation } from 'react-i18next';
import { useTaskChannelStore } from '../store/taskChannel';
import type { ToolOutputBuffer } from '../store/taskChannel/types';
import { useEditorStore } from '../store/editorStore';
import { toolsListRunning } from '../services/api';
import { ChevronDown, ChevronUp } from './Icons';

// Simple Terminal icon
function Terminal({ size = 16 }: { size?: number }) {
  return (
    <svg width={size} height={size} viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2">
      <rect x="2" y="3" width="20" height="18" rx="2" />
      <path d="M7 8l4 4-4 4" />
      <line x1="13" y1="16" x2="17" y2="16" />
    </svg>
  );
}

// Expand icon
function ExpandIcon({ size = 12 }: { size?: number }) {
  return (
    <svg width={size} height={size} viewBox="0 0 16 16" fill="none" stroke="currentColor" strokeWidth="1.5">
      <path d="M6 4l4 4-4 4" />
    </svg>
  );
}

// Stable empty object for default
const EMPTY_TOOL_OUTPUT_BUFFERS: Record<string, never> = {};

interface ToolOutputStatusBarProps {
  /// Current task ID
  taskId: string;
}

export function ToolOutputStatusBar({ taskId }: ToolOutputStatusBarProps) {
  const { t } = useTranslation();
  const toolOutputBuffers = useTaskChannelStore(
    (state) => state.taskStates[taskId]?.toolOutputBuffers ?? EMPTY_TOOL_OUTPUT_BUFFERS
  );
  const openBackgroundToolTab = useEditorStore((state) => state.openBackgroundToolTab);
  const [expanded, setExpanded] = useState(false);
  const containerRef = useRef<HTMLDivElement>(null);

  //! Fetch tools.list_running on mount to get full commands, runIds, startTimes, and output_buffers
  //! Only runs once on mount, and when expanded (for periodic refresh)
  useEffect(() => {
    async function fetchRunningTools() {
      try {
        const result = await toolsListRunning();
        console.log('[ToolOutputStatusBar] tools.list_running result:', result);
        //! Update command, runId, startTime, output_buffer for each running tool
        for (const tool of result.tools) {
          console.log('[ToolOutputStatusBar] processing tool:', tool.tool_context_id, 'task_id:', tool.task_id, 'arguments:', tool.arguments);
          //! Only update for tools in current task
          if (tool.task_id === taskId) {
            console.log('[ToolOutputStatusBar] tool belongs to current task, updating buffers');
            //! Read current buffers from store directly (not from selector which may be stale)
            const currentBuffers = useTaskChannelStore.getState().taskStates[taskId]?.toolOutputBuffers ?? {};
            const existingBuffer = currentBuffers[tool.tool_context_id];
            //! Get actual command from arguments.command (for shell tool)
            const actualCommand = (tool.arguments as Record<string, unknown>)?.command as string || tool.command || '';
            if (!existingBuffer) {
              //! Buffer doesn't exist - probably missed tool_context_started event
              //! Create buffer first
              console.log('[ToolOutputStatusBar] buffer not found, creating new buffer for:', tool.tool_context_id);
              const newBuffer: ToolOutputBuffer = {
                toolName: tool.tool_name || 'shell',
                startTime: tool.start_time_ms || Date.now(),
                status: tool.status || 'running',
                output: tool.output_buffer || '',
                stream: 'stdout',
                command: actualCommand,
                runId: tool.run_id || '',
              };
              useTaskChannelStore.getState().addToolOutputBuffer(taskId, tool.tool_context_id, newBuffer);
              //! Also create alias with tool_call_id if available
              if (tool.tool_call_id) {
                useTaskChannelStore.getState().addToolOutputBuffer(taskId, tool.tool_call_id, newBuffer);
              }
            } else {
              //! Buffer exists - update individual fields if they are empty
              console.log('[ToolOutputStatusBar] buffer exists for:', tool.tool_context_id, 'updating fields, actualCommand:', actualCommand);
              const state = useTaskChannelStore.getState();
              if (actualCommand) {
                state.updateToolOutputCommand(taskId, tool.tool_context_id, actualCommand);
              }
              if (tool.run_id) {
                state.updateToolOutputRunId(taskId, tool.tool_context_id, tool.run_id);
              }
              if (tool.start_time_ms) {
                state.updateToolOutputStartTime(taskId, tool.tool_context_id, tool.start_time_ms);
              }
              if (tool.output_buffer) {
                state.setToolOutputContent(taskId, tool.tool_context_id, tool.output_buffer);
              }
            }
          }
        }
      } catch (e) {
        console.error('[ToolOutputStatusBar] Failed to list running background tools:', e);
      }
    }
    fetchRunningTools();
    //! Refresh every 5 seconds when expanded
    if (expanded) {
      const interval = setInterval(fetchRunningTools, 5000);
      return () => clearInterval(interval);
    }
  }, [taskId, expanded]); // Only depend on taskId and expanded, NOT toolOutputBuffers

  //! Close dropdown when clicking outside
  useEffect(() => {
    if (!expanded) return;

    function handleClickOutside(e: MouseEvent) {
      if (containerRef.current && !containerRef.current.contains(e.target as Node)) {
        setExpanded(false);
      }
    }

    document.addEventListener('mousedown', handleClickOutside);
    return () => document.removeEventListener('mousedown', handleClickOutside);
  }, [expanded]);

  // Get all running background tools (tc_ or bg_ prefix, tool_call_id is just alias)
  const toolContexts = useMemo(() => {
    return Object.entries(toolOutputBuffers)
      .filter(([id, buffer]) => (id.startsWith('tc_') || id.startsWith('bg_')) && buffer.status === 'running')
      .map(([toolCallId, buffer]) => ({ toolCallId, ...buffer }));
  }, [toolOutputBuffers]);

  const runningCount = toolContexts.filter(t => t.status === 'running').length;

  if (runningCount === 0 && toolContexts.length === 0) {
    return null;
  }

  // Handle click to open in editor tab
  function handleOpenTab(toolCallId: string, toolName: string, command: string, startTime: number, status: 'running' | 'completed' | 'failed' | 'cancelled', runId?: string) {
    openBackgroundToolTab(toolCallId, toolName, command || '', startTime, status, runId || '');
  }

  return (
    //! Container with relative positioning for absolute dropdown
    <div ref={containerRef} style={{ position: 'relative' }}>
      {/* Badge button */}
      <button
        onClick={() => setExpanded(!expanded)}
        className="focus-ring"
        style={{
          display: 'flex',
          alignItems: 'center',
          gap: 'var(--space-1)',
          padding: '2px 8px',
          border: '1px solid var(--separator)',
          background: expanded ? 'var(--bg-secondary)' : 'transparent',
          cursor: 'pointer',
          color: 'var(--text-secondary)',
          fontSize: 'var(--text-caption2)',
          borderRadius: 'var(--radius-sm)',
        }}
      >
        <Terminal size={12} />
        <span>{runningCount > 0 ? t('toolOutput.running', { count: runningCount }) : t('toolOutput.tools')}</span>
        {expanded ? <ChevronUp size={10} /> : <ChevronDown size={10} />}
      </button>

      {/* Dropdown - absolute positioned, doesn't affect parent height */}
      {expanded && (
        <div style={{
          position: 'absolute',
          top: 'calc(100% + 4px)',
          left: 0,
          zIndex: 100,
          minWidth: '200px',
          maxWidth: '300px',
          display: 'flex',
          flexDirection: 'column',
          gap: 'var(--space-1)',
          padding: 'var(--space-2)',
          background: 'var(--bg-secondary)',
          borderRadius: 'var(--radius-sm)',
          border: '1px solid var(--separator)',
          boxShadow: '0 2px 8px rgba(0, 0, 0, 0.15)',
        }}>
          {toolContexts.map(({ toolCallId, toolName, startTime, command, status, runId }) => {
            // Short command display (first 30 chars)
            const shortCommand = command ? (command.length > 30 ? command.slice(0, 30) + '...' : command) : '';

            return (
              <div
                key={toolCallId}
                onClick={() => {
                  handleOpenTab(toolCallId, toolName, command || '', startTime, status, runId);
                  setExpanded(false);
                }}
                title={t('toolOutput.clickToOpen')}
                style={{
                  display: 'flex',
                  alignItems: 'center',
                  gap: 'var(--space-1)',
                  padding: '4px 8px',
                  background: 'var(--bg-tertiary)',
                  borderRadius: 'var(--radius-sm)',
                  cursor: 'pointer',
                  fontSize: 'var(--text-caption2)',
                }}
              >
                <span style={{
                  color: 'var(--text-primary)',
                  fontWeight: 'var(--weight-medium)',
                }}>
                  [{toolName}]
                </span>
                <span style={{
                  color: 'var(--text-secondary)',
                  overflow: 'hidden',
                  textOverflow: 'ellipsis',
                  whiteSpace: 'nowrap',
                  flex: 1,
                }}>
                  {shortCommand || '(no command)'}
                </span>
                <span style={{
                  color: status === 'running' ? 'var(--system-blue)' : status === 'completed' ? 'var(--system-green)' : status === 'failed' ? 'var(--system-red)' : 'var(--text-tertiary)',
                  fontSize: '10px',
                }}>
                  {status === 'running' ? '●' : status === 'completed' ? '✓' : status === 'failed' ? '✗' : '−'}
                </span>
                <span style={{ color: 'var(--text-tertiary)' }}>
                  <ExpandIcon size={10} />
                </span>
              </div>
            );
          })}
        </div>
      )}
    </div>
  );
}