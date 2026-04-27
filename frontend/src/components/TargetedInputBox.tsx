//! Targeted input box - input box with target hint
//!
//! Shows a hint bar indicating which agents will receive the message:
//! - Has @mentions → send to mentioned agents
//! - No @mentions → send to default agent (from settings) or first agent
//!
//! Supports:
//! - @agent mentions with keyboard navigation (up/down/enter/esc)
//! - Context passing (focused file, selected text)
//! - Queue when target agent is busy
//! - Token estimation display

import { useState, useRef, useEffect } from 'react';
import { useTranslation } from 'react-i18next';
import type { ActivityItem } from '../utils/activity';
import { useTaskChannelStore } from '../store/taskChannelStore';
import { useDefaultAgentStore } from '../store/defaultAgentStore';
import { useFolderStatusStore } from '../store/folderStatusStore';
import { useTabAttentionStore } from '../store/tabAttentionStore';
import type { Agent } from '../services/api';
import { runsStart, estimateTokens, tasksExportPrompt } from '../services/api';
import { Send, User, Loader2, Copy } from './Icons';

// Token color based on count
function getTokenColor(tokens: number): string {
  if (tokens < 4000) return 'var(--system-green)';
  if (tokens < 8000) return 'var(--system-orange)';
  if (tokens < 16000) return 'var(--system-orange)';
  return 'var(--system-red)';
}

// Format token count for display
function formatTokens(tokens: number): string {
  if (tokens >= 1000) {
    return `${(tokens / 1000).toFixed(1)}k`;
  }
  return tokens.toString();
}

// Token estimate interface - matches backend TokenEstimateResponse
interface TokenEstimate {
  identity_tokens: number;
  history_summary_tokens: number;
  recent_history_tokens: number;
  task_context_tokens: number;
  environment_tokens: number;
  working_set_tokens: number;
  user_question_tokens: number;
  total_tokens: number;
  layer_breakdown: {
    layer1_identity: number;
    layer2_history_summary: number;
    layer3_recent_history: number;
    layer4_task_context: number;
    layer5_environment: number;
    layer6_working_set: number;
    layer7_user_question: number;
  };
  has_history_summary: boolean;
  recent_messages_count: number;
}

interface TargetedInputBoxProps {
  /// Current task ID
  taskId: string;
  /// Available agents
  agents: Agent[];
  /// Currently selected agent in detail view (for default target)
  selectedAgent: Agent | null;
  /// Currently selected file path (for context)
  selectedFilePath?: string | null;
  /// Current text selection in editor (for context)
  currentSelection?: { text: string; startLine: number; endLine: number; byteOffset: number; byteCount: number } | null;
  /// History mode for run context (default: 'workgroup')
  historyMode?: 'one_on_one' | 'workgroup';
}

/// Parse @agent mentions from input text
function parseAgentMentions(text: string, agents: Agent[]): string[] {
  const mentionRegex = /@(\S+)/g;
  const matches = text.match(mentionRegex) || [];
  const mentionedIds: string[] = [];

  for (const match of matches) {
    const name = match.slice(1);
    const agent = agents.find((a) => a.name === name || a.id === name);
    if (agent) {
      mentionedIds.push(agent.id);
    }
  }

  return mentionedIds;
}

export function TargetedInputBox({
  taskId,
  agents,
  selectedAgent,
  selectedFilePath,
  currentSelection,
  historyMode = 'workgroup',
}: TargetedInputBoxProps) {
  const { t } = useTranslation();
  const [inputText, setInputText] = useState('');
  const [showMentionList, setShowMentionList] = useState(false);
  const [mentionFilter, setMentionFilter] = useState('');
  const [mentionHighlightIndex, setMentionHighlightIndex] = useState(0);
  const [isSending, setIsSending] = useState(false);
  const [isComposing, setIsComposing] = useState(false);  // IME composition state
  const [tokenEstimate, setTokenEstimate] = useState<TokenEstimate | null>(null);
  const [isEstimating, setIsEstimating] = useState(false);
  const [isExporting, setIsExporting] = useState(false);
  const [textareaRows, setTextareaRows] = useState(1);  // Fixed rows, updated via useEffect
  const inputRef = useRef<HTMLTextAreaElement>(null);
  const highlightItemRef = useRef<HTMLButtonElement>(null);

  const upsertRun = useTaskChannelStore((state) => state.upsertRun);
  const setSelectedRun = useTaskChannelStore((state) => state.setSelectedRun);
  const addActivity = useTaskChannelStore((state) => state.addActivity);
  const isAgentRunning = useTaskChannelStore((state) => state.isAgentRunning);
  const getAgentQueueLength = useTaskChannelStore((state) => state.getAgentQueueLength);

  // Get expanded folders from store for TASK.md prioritization
  const expandedFolders = useFolderStatusStore((state) => state.expandedFolders);

  // Get tab attention context for Layer 5/6
  const getTabAttentionContext = useTabAttentionStore((state) => state.getTabAttentionContext);

  // Auto-scroll highlighted item into view
  useEffect(() => {
    if (highlightItemRef.current) {
      highlightItemRef.current.scrollIntoView({ block: 'nearest', behavior: 'smooth' });
    }
  }, [mentionHighlightIndex]);

  // Filter agents for mention list
  const filteredAgents = agents.filter((a) =>
    a.name.toLowerCase().includes(mentionFilter.toLowerCase()) ||
    a.id.toLowerCase().includes(mentionFilter.toLowerCase())
  );

  // Track previous filtered length for highlight reset
  const prevFilteredLengthRef = useRef(filteredAgents.length);

  // Update textarea rows via useEffect (not during render)
  useEffect(() => {
    const newRows = Math.min(5, Math.max(1, inputText.split('\n').length));
    if (newRows !== textareaRows) {
      setTextareaRows(newRows);
    }
  }, [inputText, textareaRows]);

  // Update mention highlight index via useEffect (not during render)
  useEffect(() => {
    if (filteredAgents.length !== prevFilteredLengthRef.current) {
      prevFilteredLengthRef.current = filteredAgents.length;
      setMentionHighlightIndex(0);
    }
  }, [filteredAgents.length]);

  // Get stored default agent ID
  const storedDefaultAgentId = useDefaultAgentStore((state) => state.defaultAgentId);

  // Determine default target agent
  // Priority: 1) selected agent (from props), 2) stored default agent, 3) first agent
  const defaultAgent = selectedAgent
    || agents.find(a => a.id === storedDefaultAgentId)
    || agents[0];
  const defaultAgentId = defaultAgent?.id || null;
  const defaultAgentName = defaultAgent?.name || '';

  // Token estimation with debounce
  useEffect(() => {
    // 获取目标 agent 列表
    const mentionIds = parseAgentMentions(inputText, agents);
    let targetIds: string[];

    if (mentionIds.length > 0) {
      // 有 @mentions：当前查看的 agent + 被 @ 的 agents
      targetIds = selectedAgent
        ? [selectedAgent.id, ...mentionIds.filter(id => id !== selectedAgent.id)]
        : mentionIds;
    } else {
      // 无 @mentions：默认目标 agent
      const targetId = selectedAgent?.id || defaultAgentId;
      if (!targetId) return;
      targetIds = [targetId];
    }

    const timer = setTimeout(async () => {
      setIsEstimating(true);
      try {
        // Build unified RunStartContext
        // focused_file is inferred from tab_attention.tabs where last_activated_at=0
        const context = {
          selection: currentSelection ? {
            text: currentSelection.text,
            start_line: currentSelection.startLine,
            end_line: currentSelection.endLine,
            byte_offset: currentSelection.byteOffset,
            byte_count: currentSelection.byteCount,
          } : undefined,
          expanded_dirs: [],
          tab_attention: getTabAttentionContext(),
        };

        // 对每个 agent 分别预估并累加
        const estimates = await Promise.all(
          targetIds.map(agentId =>
            estimateTokens(taskId, agentId, inputText || undefined, context, historyMode)
          )
        );

        const totalTokens = estimates.reduce((sum, e) => sum + e.total_tokens, 0);

        // 合并结果 - 更新为新字段名
        setTokenEstimate({
          identity_tokens: estimates.reduce((s, e) => s + e.identity_tokens, 0),
          history_summary_tokens: estimates.reduce((s, e) => s + e.history_summary_tokens, 0),
          recent_history_tokens: estimates.reduce((s, e) => s + e.recent_history_tokens, 0),
          task_context_tokens: estimates.reduce((s, e) => s + e.task_context_tokens, 0),
          environment_tokens: estimates.reduce((s, e) => s + e.environment_tokens, 0),
          working_set_tokens: estimates.reduce((s, e) => s + e.working_set_tokens, 0),
          user_question_tokens: estimates.reduce((s, e) => s + e.user_question_tokens, 0),
          total_tokens: totalTokens,
          layer_breakdown: {
            layer1_identity: estimates.reduce((s, e) => s + e.layer_breakdown.layer1_identity, 0),
            layer2_history_summary: estimates.reduce((s, e) => s + e.layer_breakdown.layer2_history_summary, 0),
            layer3_recent_history: estimates.reduce((s, e) => s + e.layer_breakdown.layer3_recent_history, 0),
            layer4_task_context: estimates.reduce((s, e) => s + e.layer_breakdown.layer4_task_context, 0),
            layer5_environment: estimates.reduce((s, e) => s + e.layer_breakdown.layer5_environment, 0),
            layer6_working_set: estimates.reduce((s, e) => s + e.layer_breakdown.layer6_working_set, 0),
            layer7_user_question: estimates.reduce((s, e) => s + e.layer_breakdown.layer7_user_question, 0),
          },
          has_history_summary: estimates.some(e => e.has_history_summary),
          recent_messages_count: estimates.reduce((s, e) => s + e.recent_messages_count, 0),
        });
      } catch (err) {
        console.error('Token estimation failed:', err);
      }
      setIsEstimating(false);
    }, 500);

    return () => clearTimeout(timer);
  }, [inputText, taskId, selectedAgent?.id, defaultAgentId, selectedFilePath, currentSelection, historyMode, agents]);

  // Handle mention selection
  function handleSelectMention(agent: Agent) {
    const lastAtIndex = inputText.lastIndexOf('@');
    const beforeAt = inputText.slice(0, lastAtIndex);
    setInputText(`${beforeAt}@${agent.name} `);
    setShowMentionList(false);
    setMentionHighlightIndex(0);
    if (inputRef.current) {
      inputRef.current.focus();
    }
  }

  // Internal send function
  async function sendMessageInternal(text: string, targetAgents: string[]) {
    const targetAgentNames = targetAgents.map(id => agents.find(a => a.id === id)?.name || id);

    // Add user message activity
    const userActivity: ActivityItem = {
      id: `user-${Date.now()}`,
      type: 'user_message',
      timestamp: Date.now(),
      actor: t('taskDetail.user'),
      text: text,
    };
    addActivity(taskId, userActivity);

    // Add system dispatch activity
    const dispatchActivity: ActivityItem = {
      id: `dispatch-${Date.now()}`,
      type: 'system_dispatch',
      subType: 'dispatched',
      timestamp: Date.now(),
      actor: t('taskDetail.system'),
      text: targetAgentNames.length > 0
        ? t('taskDetail.dispatchedTo', { count: targetAgentNames.length, names: targetAgentNames.join(', ') })
        : t('taskDetail.dispatched'),
    };
    addActivity(taskId, dispatchActivity);

    // Start run for each target agent
    const startedRunIds: string[] = [];
    const queuedAgentNames: string[] = [];

    // Convert expanded folders to relative paths (remove taskId prefix if present)
    const expandedDirs = Array.from(expandedFolders)
      .map(path => {
        // If path starts with taskId/, remove it
        if (path.startsWith(taskId + '/')) {
          return path.slice(taskId.length + 1);
        }
        // If path equals taskId, it's the root, skip
        if (path === taskId) {
          return '';
        }
        return path;
      })
      .filter(path => path !== '');  // Remove empty paths (root)

    console.log('[TargetedInputBox] Expanded dirs for context:', expandedDirs);

    for (const agentId of targetAgents) {
      const agent = agents.find((a) => a.id === agentId);
      try {
        // Build unified RunStartContext (same structure as estimate/export)
        // focused_file is inferred from tab_attention.tabs where last_activated_at=0
        const context = {
          selection: currentSelection ? {
            text: currentSelection.text,
            start_line: currentSelection.startLine,
            end_line: currentSelection.endLine,
            byte_offset: currentSelection.byteOffset,
            byte_count: currentSelection.byteCount,
          } : undefined,
          expanded_dirs: expandedDirs,
          tab_attention: getTabAttentionContext(),
        };

        const result = await runsStart({
          task_id: taskId,
          agent_id: agentId,
          inputs: { prompt: text },
          context,
          history_mode: historyMode,
        });

        // Check if run was queued by backend
        if (result.status === 'queued') {
          queuedAgentNames.push(agent?.name || agentId);
          // run_queued event will be received via WebSocket to update store
        } else {
          startedRunIds.push(result.run_id);

          const timestamp = Date.now();
          upsertRun(taskId, {
            runId: result.run_id,
            agentId,
            agentName: agent?.name || agentId,
            status: 'running',
            startedAt: timestamp,
            userPrompt: text,
            messages: [
              {
                id: `stream-${result.run_id}`,
                role: 'assistant',
                content: '...',
                timestamp,
                runId: result.run_id,
                agentId,
                agentName: agent?.name || agentId,
                isStreaming: true,
              },
            ],
          });
        }
      } catch (e) {
        console.error('Failed to start run:', e);
        const failedActivity: ActivityItem = {
          id: `failed-${Date.now()}`,
          type: 'agent_status',
          subType: 'failed',
          timestamp: Date.now(),
          actor: agent?.name || agentId,
          text: t('taskDetail.startFailed', { error: String(e) }),
        };
        addActivity(taskId, failedActivity);
      }
    }

    // Show queued status activity if any agents were queued
    if (queuedAgentNames.length > 0) {
      const queueActivity: ActivityItem = {
        id: `queue-${Date.now()}`,
        type: 'system_dispatch',
        subType: 'queued',
        timestamp: Date.now(),
        actor: t('taskDetail.system'),
        text: t('taskDetail.agentsBusyQueued', { names: queuedAgentNames.join(', ') }),
      };
      addActivity(taskId, queueActivity);
    }

    if (startedRunIds.length > 0) {
      setSelectedRun(taskId, startedRunIds[0]);
    }
  }

  // Export prompt to clipboard
  async function handleExport() {
    if (isExporting) return;

    setIsExporting(true);
    try {
      // Build unified RunStartContext (same structure as estimate/start)
      const context = {
        selection: currentSelection ? {
          text: currentSelection.text,
          start_line: currentSelection.startLine,
          end_line: currentSelection.endLine,
          byte_offset: currentSelection.byteOffset,
          byte_count: currentSelection.byteCount,
        } : undefined,
        expanded_dirs: [],
        tab_attention: getTabAttentionContext(),
      };

      const result = await tasksExportPrompt({
        task_id: taskId,
        agent_id: selectedAgent?.id,
        user_input: inputText || undefined,  // 包含用户当前输入
        context,
        history_limit: 20,
      });

      // Copy to clipboard
      await navigator.clipboard.writeText(result.markdown);

      // Show success feedback (could use a toast notification)
      console.log(`Exported ${result.bytes} bytes to clipboard`);
    } catch (e) {
      console.error('Failed to export prompt:', e);
    } finally {
      setIsExporting(false);
    }
  }

  // Send message - backend handles queue logic
  async function handleSend() {
    if (!inputText.trim() || isSending) return;

    const text = inputText.trim();

    // Parse @mentions
    const explicitMentions = parseAgentMentions(inputText, agents);

    let targetAgents: string[] = [];

    if (explicitMentions.length > 0) {
      if (selectedAgent) {
        targetAgents = [selectedAgent.id, ...explicitMentions.filter(id => id !== selectedAgent?.id)];
      } else {
        targetAgents = explicitMentions;
      }
    } else {
      targetAgents = defaultAgentId ? [defaultAgentId] : [];
    }

    if (targetAgents.length === 0) {
      return;
    }

    setIsSending(true);

    try {
      // Backend handles queue logic - just send to all target agents
      await sendMessageInternal(text, targetAgents);
      setInputText('');
    } finally {
      setIsSending(false);
    }
  }

  // Placeholder text showing default target
  const placeholderText = defaultAgentName
    ? t('taskDetail.inputPlaceholder', { name: defaultAgentName })
    : t('taskDetail.inputPlaceholderSimple');

  // Real-time parse of @mentions in current input
  const currentMentions = parseAgentMentions(inputText, agents);
  const currentMentionNames = currentMentions.map(id => agents.find(a => a.id === id)?.name || id);

  // Determine display targets with queue status
  let displayTargets: { name: string; isRunning: boolean; queueLength: number }[] = [];
  let displayHint = '';

  if (currentMentionNames.length > 0) {
    const mentionIds = currentMentions;
    if (selectedAgent) {
      displayTargets = [
        { name: selectedAgent.name, isRunning: isAgentRunning(taskId, selectedAgent.id), queueLength: getAgentQueueLength(taskId, selectedAgent.id) },
        ...mentionIds.filter(id => id !== selectedAgent?.id).map(id => ({
          name: agents.find(a => a.id === id)?.name || id,
          isRunning: isAgentRunning(taskId, id),
          queueLength: getAgentQueueLength(taskId, id),
        })),
      ];
      displayHint = t('taskDetail.currentViewMentionHint');
    } else {
      displayTargets = mentionIds.map(id => ({
        name: agents.find(a => a.id === id)?.name || id,
        isRunning: isAgentRunning(taskId, id),
        queueLength: getAgentQueueLength(taskId, id),
      }));
      displayHint = '';
    }
  } else {
    const targetId = selectedAgent?.id || defaultAgentId;
    if (targetId) {
      displayTargets = [{
        name: selectedAgent?.name || defaultAgentName,
        isRunning: isAgentRunning(taskId, targetId),
        queueLength: getAgentQueueLength(taskId, targetId),
      }];
      displayHint = selectedAgent ? t('taskDetail.currentViewHint') : (selectedFilePath ? t('taskDetail.viewingFileHint') : t('taskDetail.defaultHint'));
    }
  }

  return (
    <div style={{
      padding: 'var(--space-3) var(--space-4)',
      borderTop: '1px solid var(--separator)',
      flexShrink: 0,
      position: 'relative',
      background: 'var(--bg)',
    }}>
      {/* Hint bar - shows target context in real-time */}
      <div style={{
        fontSize: 'var(--text-caption2)',
        color: 'var(--text-tertiary)',
        marginBottom: 'var(--space-2)',
        display: 'flex',
        alignItems: 'center',
        justifyContent: 'space-between',
        gap: 'var(--space-2)',
      }}>
        <div style={{ display: 'flex', alignItems: 'center', gap: 'var(--space-2)' }}>
          {displayTargets.length > 0 ? (
            <span>
              <span style={{ color: 'var(--text-secondary)' }}>{t('taskDetail.targetLabel')}</span>
              {displayTargets.map((target, i) => (
                <span key={target.name}>
                  <span style={{ color: 'var(--system-blue)' }}>
                    @{target.name}
                  </span>
                  {target.isRunning && (
                    <span style={{ color: 'var(--system-orange)', fontSize: 'var(--text-caption2)', marginLeft: 2 }}>
                      {t('taskDetail.runningLabel')}
                    </span>
                  )}
                  {target.queueLength > 0 && (
                    <span style={{ color: 'var(--text-tertiary)', fontSize: 'var(--text-caption2)', marginLeft: 2 }}>
                      {t('taskDetail.queueLabel', { count: target.queueLength })}
                    </span>
                  )}
                  {i < displayTargets.length - 1 && ' '}
                </span>
              ))}
              {displayHint && <span style={{ color: 'var(--text-tertiary)' }}> {displayHint}</span>}
            </span>
          ) : (
            <span style={{ color: 'var(--text-tertiary)' }}>
              {t('taskDetail.noAgentAvailable')}
            </span>
          )}
        </div>

        {/* Token estimate display and Export button */}
        <div style={{ display: 'flex', alignItems: 'center', gap: 'var(--space-2)' }}>
          {isEstimating ? (
            <span style={{ color: 'var(--text-tertiary)' }}>~...</span>
          ) : tokenEstimate && tokenEstimate.total_tokens > 0 && (
            <span style={{ color: getTokenColor(tokenEstimate.total_tokens) }}>
              ~{formatTokens(tokenEstimate.total_tokens)}
            </span>
          )}
          <button
            onClick={handleExport}
            disabled={isExporting}
            className="focus-ring"
            style={{
              padding: '2px 6px',
              fontSize: 'var(--text-caption2)',
              borderRadius: 'var(--radius-sm)',
              border: '1px solid var(--separator)',
              background: 'var(--bg-secondary)',
              color: 'var(--text-secondary)',
              cursor: isExporting ? 'wait' : 'pointer',
              display: 'flex',
              alignItems: 'center',
              gap: 4,
              opacity: isExporting ? 0.6 : 1,
            }}
            title={t('taskDetail.exportPromptTooltip')}
          >
            {isExporting ? (
              <Loader2 size={12} className="animate-spin" />
            ) : (
              <Copy size={12} />
            )}
            <span>{t('taskDetail.exportButton')}</span>
          </button>
        </div>
      </div>

      {/* Input box */}
      <div style={{
        display: 'flex',
        alignItems: 'flex-end',
        gap: 'var(--space-2)',
      }}>
        <textarea
          ref={inputRef as React.RefObject<HTMLTextAreaElement>}
          value={inputText}
          onChange={(e) => {
            const value = e.target.value;
            setInputText(value);

            // Check if we're typing a mention
            const lastAtIndex = value.lastIndexOf('@');
            if (lastAtIndex !== -1 && lastAtIndex === value.length - 1) {
              setShowMentionList(true);
              setMentionFilter('');
              setMentionHighlightIndex(0);
            } else if (lastAtIndex !== -1) {
              const afterAt = value.slice(lastAtIndex + 1);
              if (!afterAt.includes(' ') && !afterAt.includes('\n')) {
                setShowMentionList(true);
                setMentionFilter(afterAt);
              } else {
                setShowMentionList(false);
              }
            } else {
              setShowMentionList(false);
            }
          }}
          onCompositionStart={() => setIsComposing(true)}
          onCompositionEnd={() => setIsComposing(false)}
          onKeyDown={(e) => {
            // Don't handle keys during IME composition
            if (isComposing) return;

            // Handle mention list navigation
            if (showMentionList && filteredAgents.length > 0) {
              if (e.key === 'ArrowDown') {
                e.preventDefault();
                setMentionHighlightIndex(i => (i + 1) % filteredAgents.length);
              } else if (e.key === 'ArrowUp') {
                e.preventDefault();
                setMentionHighlightIndex(i => (i - 1 + filteredAgents.length) % filteredAgents.length);
              } else if (e.key === 'Enter') {
                e.preventDefault();
                handleSelectMention(filteredAgents[mentionHighlightIndex]);
              } else if (e.key === 'Escape') {
                e.preventDefault();
                setShowMentionList(false);
              }
              return;
            }

            // Normal send
            if (e.key === 'Enter' && !e.shiftKey) {
              e.preventDefault();
              handleSend();
            }
          }}
          placeholder={placeholderText}
          className="focus-ring"
          rows={textareaRows}
          style={{
            flex: 1,
            padding: 'var(--space-2) var(--space-3)',
            borderRadius: 'var(--radius-sm)',
            border: '1px solid var(--separator)',
            background: 'var(--bg-secondary)',
            fontSize: 'var(--text-footnote)',
            color: 'var(--text-primary)',
            outline: 'none',
            resize: 'none',
            fontFamily: 'inherit',
            lineHeight: 1.5,
          }}
        />
        <button
          onClick={handleSend}
          disabled={!inputText.trim() || isSending}
          className="btn-primary focus-ring"
          style={{
            padding: 'var(--space-2) var(--space-3)',
            borderRadius: 'var(--radius-sm)',
            display: 'flex',
            alignItems: 'center',
            gap: 'var(--space-1)',
            opacity: inputText.trim() ? 1 : 0.5,
            height: 'fit-content',
          }}
        >
          {isSending ? (
            <Loader2 size={14} className="animate-spin" />
          ) : (
            <Send size={14} />
          )}
        </button>
      </div>

      {/* Mention dropdown */}
      {showMentionList && filteredAgents.length > 0 && (
        <div style={{
          position: 'absolute',
          bottom: '100%',
          left: 'var(--space-4)',
          right: 'var(--space-4)',
          marginBottom: 'var(--space-1)',
          background: 'var(--bg)',
          border: '1px solid var(--separator)',
          borderRadius: 'var(--radius-sm)',
          boxShadow: '0 2px 8px rgba(0,0,0,0.1)',
          maxHeight: 150,
          overflow: 'auto',
          zIndex: 10,
        }}>
          {filteredAgents.map((agent, index) => (
            <button
              key={agent.id}
              ref={index === mentionHighlightIndex ? highlightItemRef : null}
              onClick={() => handleSelectMention(agent)}
              onMouseEnter={() => setMentionHighlightIndex(index)}
              className="focus-ring"
              style={{
                width: '100%',
                padding: 'var(--space-2) var(--space-3)',
                display: 'flex',
                alignItems: 'center',
                gap: 'var(--space-2)',
                background: index === mentionHighlightIndex ? 'var(--accent-fill)' : 'transparent',
                border: 'none',
                textAlign: 'left',
                cursor: 'pointer',
              }}
            >
              <User size={14} style={{ color: 'var(--text-tertiary)' }} />
              <span style={{
                fontSize: 'var(--text-footnote)',
                fontWeight: 'var(--weight-medium)',
                color: 'var(--text-primary)',
              }}>
                {agent.name}
              </span>
              <span style={{
                fontSize: 'var(--text-caption2)',
                color: 'var(--text-tertiary)',
              }}>
                {agent.id}
              </span>
            </button>
          ))}
        </div>
      )}
    </div>
  );
}