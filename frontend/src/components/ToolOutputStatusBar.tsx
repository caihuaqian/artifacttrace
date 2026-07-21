//! Tool Output Status Bar component - shows running tools list
//!
//! Features:
//! - Shows running tools count badge
//! - Click to open in editor tab for full output
//! - Calls tools.list_running on mount to get full command and runId
//! - Dropdown uses absolute positioning (doesn't affect parent height)
//! - Shows command + pid for easy identification
//! - Shows user prompt from run for context

import { useState, useMemo, useEffect, useRef } from 'react';
import { useTranslation } from 'react-i18next';
import { useTaskChannelStore } from '../store/taskChannel';
import type { ToolOutputBuffer } from '../store/taskChannel/types';
import { useEditorStore } from '../store/editor';
import { toolsListRunning, toolsCancel } from '../services/api';
import { ChevronDown, ChevronUp, X } from './Icons';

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
  const openTerminalTab = useEditorStore((state) => state.openTerminalTab);
  const [expanded, setExpanded] = useState(false);
  const containerRef = useRef<HTMLDivElement>(null);

  //! Fetch tools.list_running on mount to get full commands, runIds, startTimes, and output_buffers
  //! Only runs once on mount, and when expanded (for periodic refresh)
  useEffect(() => {
    async function fetchRunningTools() {
      try {
        const result = await toolsListRunning();
        console.log('[ToolOutputStatusBar] tools.list_running result:', result);
        //! Update command, runId, startTime, output_buffer, pid for each running tool
        for (const tool of result.tools) {
          console.log('[ToolOutputStatusBar] processing tool:', tool.tool_context_id);
          console.log('[ToolOutputStatusBar]   - tool.arguments:', tool.arguments);
          console.log('[ToolOutputStatusBar]   - tool.command:', tool.command);
          //! Only update for tools in current task
          if (tool.task_id === taskId) {
            //! Read current buffers from store directly (not from selector which may be stale)
            const currentBuffers = useTaskChannelStore.getState().taskStates[taskId]?.toolOutputBuffers ?? {};
            const existingBuffer = currentBuffers[tool.tool_context_id];
            //! Get actual command from arguments.command (for shell tool)
            const actualCommand = (tool.arguments as Record<string, unknown>)?.command as string || tool.command || '';
            console.log('[ToolOutputStatusBar]   - actualCommand extracted:', actualCommand);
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
                toolCallId: tool.tool_call_id || '',
                pid: tool.pid,
              };
              console.log('[ToolOutputStatusBar]   - newBuffer.command:', newBuffer.command);
              useTaskChannelStore.getState().addToolOutputBuffer(taskId, tool.tool_context_id, newBuffer);
              //! Also create alias with tool_call_id if available
              if (tool.tool_call_id) {
                useTaskChannelStore.getState().addToolOutputBuffer(taskId, tool.tool_call_id, newBuffer);
              }
            } else {
              //! Buffer exists - update individual fields if they are empty
              console.log('[ToolOutputStatusBar] buffer exists for:', tool.tool_context_id);
              console.log('[ToolOutputStatusBar]   - existingBuffer.command:', existingBuffer.command);
              const state = useTaskChannelStore.getState();
              if (actualCommand) {
                console.log('[ToolOutputStatusBar]   - calling updateToolOutputCommand with:', actualCommand);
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
              if (tool.pid) {
                state.updateToolOutputPid(taskId, tool.tool_context_id, tool.pid);
              }
            }
          }
        }
      } catch (e) {
        // Don't log "WebSocket disconnected" errors - this is expected when connection closes
        if (!(e instanceof Error && e.message === 'WebSocket disconnected')) {
          console.error('[ToolOutputStatusBar] Failed to list running background tools:', e);
        }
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
    // Get runStates to fetch userPrompt for each run
    const taskState = useTaskChannelStore.getState().taskStates[taskId];
    const runs = taskState?.runs ?? {};

    console.log('[ToolOutputStatusBar] useMemo - taskId:', taskId);
    console.log('[ToolOutputStatusBar] useMemo - runs count:', Object.keys(runs).length);
    console.log('[ToolOutputStatusBar] useMemo - runs keys:', Object.keys(runs));
    console.log('[ToolOutputStatusBar] useMemo - toolOutputBuffers count:', Object.keys(toolOutputBuffers).length);

    return Object.entries(toolOutputBuffers)
      .filter(([id, buffer]) => (id.startsWith('tc_') || id.startsWith('bg_')) && buffer.status === 'running')
      .map(([toolCallId, buffer]) => {
        // Get userPrompt from run state
        const runId = buffer.runId;
        const runState = runId ? runs[runId] : undefined;
        const userPrompt = runState?.userPrompt;

        console.log('[ToolOutputStatusBar] toolContext:', toolCallId);
        console.log('[ToolOutputStatusBar]   - buffer.runId:', runId);
        console.log('[ToolOutputStatusBar]   - runState found:', !!runState);
        if (runState) {
          console.log('[ToolOutputStatusBar]   - runState.userPrompt:', runState.userPrompt?.slice(0, 50));
          console.log('[ToolOutputStatusBar]   - runState.userPrompt length:', runState.userPrompt?.length);
        }

        return { toolCallId, ...buffer, userPrompt };
      });
  }, [toolOutputBuffers, taskId]);

  const runningCount = toolContexts.filter(t => t.status === 'running').length;

  if (runningCount === 0 && toolContexts.length === 0) {
    return null;
  }

  // Handle click to open in editor tab
  // For shell tools (PTY), open Terminal tab; for other tools, open BackgroundTool tab
  function handleOpenTab(toolContextId: string, toolName: string, command: string, startTime: number, status: 'running' | 'completed' | 'failed' | 'cancelled', runId?: string, toolCallId?: string) {
    if (toolName === 'shell') {
      // Shell tool - open Terminal tab (xterm.js)
      openTerminalTab(
        toolContextId,
        toolCallId || '',
        toolName,
        command || '',
        startTime,
        status,
        runId || '',
        taskId
      );
    } else {
      // Other tool - open BackgroundTool tab
      openBackgroundToolTab(toolContextId, toolName, command || '', startTime, status, runId || '');
    }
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
          {toolContexts.map(({ toolCallId: toolContextId, toolName, startTime, command, status, runId, toolCallId: actualToolCallId, pid, userPrompt }) => {
            // Note: toolCallId in destructuring is actually tool_context_id (tc_xxx)
            // toolCallId field (if exists) is the actual tool_call_id (UUID)
            // command might be tool name "shell" (from tool_context_started), we need actualCommand from arguments
            // But arguments is not stored in buffer - we need to get it from tools.list_running result

            // For now: if command equals toolName, treat it as no actual command
            const hasActualCommand = command && command !== toolName && command !== 'shell';
            // Extract command name from the actual command
            const commandName = hasActualCommand
              ? (() => {
                  // Split by shell operators and take the last command
                  const parts = command.split(/&&|;|\|\|/);
                  const lastPart = parts[parts.length - 1].trim();
                  // Extract first word (the actual command)
                  return lastPart.split(' ')[0].split('/').pop() || lastPart.split(' ')[0];
                })()
              : '';
            const shortCommandName = commandName
              ? (commandName.length > 15 ? commandName.slice(0, 15) + '...' : commandName)
              : '';
            const commandWithPid = shortCommandName
              ? (pid ? `${shortCommandName} (pid:${pid})` : shortCommandName)
              : (pid ? `(pid:${pid})` : '(no command)');
            // Short user prompt (first 30 chars)
            const shortPrompt = userPrompt
              ? (userPrompt.length > 30 ? userPrompt.slice(0, 30) + '...' : userPrompt)
              : '';

            console.log('[ToolOutputStatusBar] render item:', toolContextId);
            console.log('[ToolOutputStatusBar]   - command:', command, 'toolName:', toolName);
            console.log('[ToolOutputStatusBar]   - hasActualCommand:', hasActualCommand);
            console.log('[ToolOutputStatusBar]   - commandName:', commandName);
            console.log('[ToolOutputStatusBar]   - commandWithPid:', commandWithPid);

            return (
              <div
                key={toolContextId}
                onClick={() => {
                  // toolContextId is tc_xxx (for WebSocket), actualToolCallId is UUID
                  handleOpenTab(toolContextId, toolName, command || '', startTime, status, runId, actualToolCallId);
                  setExpanded(false);
                }}
                title={t('toolOutput.clickToOpen')}
                style={{
                  display: 'flex',
                  flexDirection: 'column',
                  gap: '2px',
                  padding: '4px 8px',
                  background: 'var(--bg-tertiary)',
                  borderRadius: 'var(--radius-sm)',
                  cursor: 'pointer',
                  fontSize: 'var(--text-caption2)',
                }}
              >
                {/* First line: [toolName] command (pid) */}
                <div style={{ display: 'flex', alignItems: 'center', gap: 'var(--space-1)' }}>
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
                    {commandWithPid}
                  </span>
                  <span style={{
                    color: status === 'running' ? 'var(--system-blue)' : status === 'completed' ? 'var(--system-green)' : status === 'failed' ? 'var(--system-red)' : 'var(--text-tertiary)',
                    fontSize: '10px',
                  }}>
                    {status === 'running' ? '●' : status === 'completed' ? '✓' : status === 'failed' ? '✗' : '−'}
                  </span>
                  {status === 'running' && (
                    <button
                      onClick={(e) => {
                        e.stopPropagation();
                        toolsCancel(toolContextId, true).catch(() => {});
                      }}
                      title={t('toolOutput.cancel')}
                      style={{
                        border: 'none',
                        background: 'transparent',
                        cursor: 'pointer',
                        color: 'var(--text-tertiary)',
                        padding: 0,
                        display: 'flex',
                        alignItems: 'center',
                      }}
                    >
                      <X size={11} />
                    </button>
                  )}
                  <span style={{ color: 'var(--text-tertiary)' }}>
                    <ExpandIcon size={10} />
                  </span>
                </div>
                {/* Second line: user prompt (if available) */}
                {shortPrompt && (
                  <div style={{
                    color: 'var(--text-tertiary)',
                    fontSize: '10px',
                    overflow: 'hidden',
                    textOverflow: 'ellipsis',
                    whiteSpace: 'nowrap',
                    paddingLeft: 'var(--space-1)',
                  }}>
                    ↪ {shortPrompt}
                  </div>
                )}
              </div>
            );
          })}
        </div>
      )}
    </div>
  );
}