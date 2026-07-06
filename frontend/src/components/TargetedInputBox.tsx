//! Targeted input box - input box with target hint
//!
//! Shows a hint bar indicating which agents will receive the message:
//! - Has @mentions → send to mentioned agents
//! - No @mentions → send to default agent (from settings) or first agent
//!
//! Supports:
//! - @agent mentions with keyboard navigation (up/down/enter/esc)
//! - External agent mentions (CLI-based agents)
//! - Context passing (focused file, selected text)
//! - Queue when target agent is busy
//! - Token estimation display
//! - Injection plan display (with remove/add file)

import { useState, useRef, useEffect } from 'react';
import { useTranslation } from 'react-i18next';
import type { ActivityItem } from '../utils/activity';
import { useTaskChannelStore } from '../store/taskChannelStore';
import { useDefaultAgentStore } from '../store/defaultAgentStore';
import { useFolderStatusStore } from '../store/folderStatusStore';
import { useTabAttentionStore } from '../store/tabAttentionStore';
import { useInputTextStore } from '../store/inputTextStore';
import type { Agent } from '../services/api';
import type { AgentInfo } from '../services/agentApi';
import { runsStart, tasksExportPrompt } from '../services/api';
import { runsEstimate, type InjectionPlan } from '../services/historyApi';
import { externalAgentsList, subscribeExternalAgentCreated, subscribeExternalAgentInitialized, subscribeExternalAgentDeleted, type InitializedExternalAgent } from '../services/agentApi';
import { InjectionPlanList } from './InjectionPlanList';
import { useInjectionPlanStore } from '../store/injectionPlanStore';
import { Send, User, Loader2, Copy, Terminal, Globe } from './Icons';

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
  selectedAgent: AgentInfo | null;
  /// Currently selected file path (for context)
  selectedFilePath?: string | null;
  /// Current text selection in editor (for context)
  currentSelection?: { text: string; startLine: number; endLine: number; byteOffset: number; byteCount: number } | null;
  /// History mode for run context (default: 'workgroup')
  historyMode?: 'one_on_one' | 'workgroup';
}

/// Unified mention item for dropdown (internal or external agent)
interface MentionItem {
  id: string;
  name: string;
  type: 'internal' | 'external';
  agent_type?: string;  // 'cli' or 'web' (for external agents)
  status?: string;  // For external agents: initialized, running, etc.
}

/// Parse @agent mentions from input text (handles both internal and external agents)
function parseAgentMentions(text: string, internalAgents: Agent[], externalAgents: InitializedExternalAgent[]): string[] {
  const mentionRegex = /@(\S+)/g;
  const matches = text.match(mentionRegex) || [];
  const mentionedIds: string[] = [];

  for (const match of matches) {
    const name = match.slice(1);
    // Check internal agents first
    const internalAgent = internalAgents.find((a) => a.name === name || a.id === name);
    if (internalAgent) {
      mentionedIds.push(internalAgent.id);
      continue;
    }
    // Check external agents
    const externalAgent = externalAgents.find((a) => a.agent_id === name);
    if (externalAgent) {
      mentionedIds.push(externalAgent.agent_id);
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

  // 使用 store 保存输入内容（切换组件时保持）
  const inputText = useInputTextStore((state) => state.getInputText(taskId));
  const setInputTextInStore = useInputTextStore((state) => state.setInputText);

  // 本地状态
  const [showMentionList, setShowMentionList] = useState(false);
  const [mentionFilter, setMentionFilter] = useState('');
  const [mentionHighlightIndex, setMentionHighlightIndex] = useState(0);
  const [isSending, setIsSending] = useState(false);
  const [isComposing, setIsComposing] = useState(false);  // IME composition state
  const [tokenEstimate, setTokenEstimate] = useState<TokenEstimate | null>(null);
  const [isEstimating, setIsEstimating] = useState(false);
  const [isExporting, setIsExporting] = useState(false);
  const [externalAgents, setExternalAgents] = useState<InitializedExternalAgent[]>([]);
  const [injectionPlanExpanded, setInjectionPlanExpanded] = useState(false);
  const inputRef = useRef<HTMLTextAreaElement>(null);
  const highlightItemRef = useRef<HTMLButtonElement>(null);

  // 包装函数：更新 store 中的输入内容
  const setInputText = (text: string) => {
    setInputTextInStore(taskId, text);
  };

  // Use shared injection plan store
  const injectionPlan = useInjectionPlanStore((state) => state.plan);
  const setInjectionPlan = useInjectionPlanStore((state) => state.setPlan);
  const setBaseTokenEstimate = useInjectionPlanStore((state) => state.setBaseTokenEstimate);
  const removeFile = useInjectionPlanStore((state) => state.removeFile);
  const undoRemoveFile = useInjectionPlanStore((state) => state.undoRemoveFile);
  const getCleanPlan = useInjectionPlanStore((state) => state.getCleanPlan);

  // Fetch external agents for this task
  useEffect(() => {
    externalAgentsList(taskId)
      .then(setExternalAgents)
      .catch((e) => {
        // Don't log "WebSocket disconnected" errors - this is expected when connection closes
        if (!(e instanceof Error && e.message === 'WebSocket disconnected')) {
          console.error(e);
        }
      });
  }, [taskId]);

  // Subscribe to external agent events to sync with AgentStatusBar
  useEffect(() => {
    const unsubCreated = subscribeExternalAgentCreated((event) => {
      if (event.task_id === taskId && event.agents) {
        setExternalAgents(event.agents);
      }
    });
    const unsubInitialized = subscribeExternalAgentInitialized((event) => {
      if (event.task_id === taskId && event.agents) {
        setExternalAgents(event.agents);
      }
    });
    const unsubDeleted = subscribeExternalAgentDeleted((event) => {
      if (event.task_id === taskId && event.agents) {
        setExternalAgents(event.agents);
      }
    });
    return () => {
      unsubCreated();
      unsubInitialized();
      unsubDeleted();
    };
  }, [taskId]);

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

  // Build combined mention items list (internal + external agents)
  const mentionItems: MentionItem[] = [
    ...agents.map(a => ({ id: a.id, name: a.name, type: 'internal' as const })),
    ...externalAgents.map(a => ({
      id: a.agent_id,
      name: a.agent_id,
      type: 'external' as const,
      agent_type: a.agent_type,
      status: a.status,
    })),
  ];

  // Filter agents for mention list (both internal and external)
  const filteredMentionItems = mentionItems.filter((item) =>
    item.name.toLowerCase().includes(mentionFilter.toLowerCase()) ||
    item.id.toLowerCase().includes(mentionFilter.toLowerCase())
  );

  // Track previous filtered length for highlight reset
  const prevFilteredLengthRef = useRef(filteredMentionItems.length);

  // Update mention highlight index via useEffect (not during render)
  useEffect(() => {
    if (filteredMentionItems.length !== prevFilteredLengthRef.current) {
      prevFilteredLengthRef.current = filteredMentionItems.length;
      setMentionHighlightIndex(0);
    }
  }, [filteredMentionItems.length]);

  // Get stored default agent ID (global) + per-task default
  const storedDefaultAgentId = useDefaultAgentStore((state) => state.defaultAgentId);
  const taskDefaultAgentId = useDefaultAgentStore((state) => state.taskDefaults[taskId]) || null;
  const setTaskDefault = useDefaultAgentStore((state) => state.setTaskDefault);

  // Determine default target agent
  // Priority: 1) selected agent (from props), 2) 该 task 的 @默认, 3) 全局默认, 4) first agent
  const defaultAgent = selectedAgent
    || agents.find(a => a.id === taskDefaultAgentId)
    || agents.find(a => a.id === storedDefaultAgentId)
    || agents[0];
  const defaultAgentId = defaultAgent?.id || null;
  const defaultAgentName = defaultAgent?.name || '';

  // Token estimation with debounce (also gets injection_plan)
  useEffect(() => {
    // 获取目标 agent 列表
    const mentionIds = parseAgentMentions(inputText, agents, externalAgents);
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

        // 对每个 agent 分别预估 - 使用 runsEstimate 获取 injection_plan
        const estimateResponses = await Promise.all(
          targetIds.map(agentId =>
            runsEstimate(taskId, agentId, inputText || undefined, context, historyMode)
          )
        );

        // 合并 injection_plan - 只使用第一个 agent 的 plan 作为基础
        // 后续 agent 的 plan 需要合并（复杂场景）
        if (estimateResponses.length > 0 && estimateResponses[0].injection_plan) {
          setInjectionPlan(estimateResponses[0].injection_plan);
        }

        // 合并 token 统计
        const tokenStats = estimateResponses.map(e => e.token_stats);
        const totalTokens = tokenStats.reduce((sum, e) => sum + e.total_tokens, 0);

        // 计算基础 token（不包含 Layer 4 和 Layer 6，这些会随 injection_plan 变化）
        const baseTokens = {
          identity_tokens: tokenStats.reduce((s, e) => s + e.identity_tokens, 0),
          history_summary_tokens: tokenStats.reduce((s, e) => s + e.history_summary_tokens, 0),
          recent_history_tokens: tokenStats.reduce((s, e) => s + e.recent_history_tokens, 0),
          environment_tokens: tokenStats.reduce((s, e) => s + e.environment_tokens, 0),
          user_question_tokens: tokenStats.reduce((s, e) => s + e.user_question_tokens, 0),
        };
        const baseTotal = baseTokens.identity_tokens + baseTokens.history_summary_tokens + baseTokens.recent_history_tokens + baseTokens.environment_tokens + baseTokens.user_question_tokens;

        // 保存基础 token（用于动态计算）- 保存到 store
        const baseEstimate = {
          identity_tokens: baseTokens.identity_tokens,
          history_summary_tokens: baseTokens.history_summary_tokens,
          recent_history_tokens: baseTokens.recent_history_tokens,
          environment_tokens: baseTokens.environment_tokens,
          user_question_tokens: baseTokens.user_question_tokens,
          total_tokens: baseTotal,
        };
        setBaseTokenEstimate(baseEstimate);

        // 合并结果 - 更新为新字段名
        setTokenEstimate({
          identity_tokens: baseTokens.identity_tokens,
          history_summary_tokens: baseTokens.history_summary_tokens,
          recent_history_tokens: baseTokens.recent_history_tokens,
          task_context_tokens: tokenStats.reduce((s, e) => s + e.task_context_tokens, 0),
          environment_tokens: baseTokens.environment_tokens,
          working_set_tokens: tokenStats.reduce((s, e) => s + e.working_set_tokens, 0),
          user_question_tokens: baseTokens.user_question_tokens,
          total_tokens: totalTokens,
          layer_breakdown: {
            layer1_identity: baseTokens.identity_tokens,
            layer2_history_summary: baseTokens.history_summary_tokens,
            layer3_recent_history: baseTokens.recent_history_tokens,
            layer4_task_context: tokenStats.reduce((s, e) => s + e.layer_breakdown.layer4_task_context, 0),
            layer5_environment: baseTokens.environment_tokens,
            layer6_working_set: tokenStats.reduce((s, e) => s + e.layer_breakdown.layer6_working_set, 0),
            layer7_user_question: baseTokens.user_question_tokens,
          },
          has_history_summary: tokenStats.some(e => e.has_history_summary),
          recent_messages_count: tokenStats.reduce((s, e) => s + e.recent_messages_count, 0),
        });
      } catch (err) {
        console.error('Token estimation failed:', err);
      }
      setIsEstimating(false);
    }, 500);

    return () => clearTimeout(timer);
  }, [inputText, taskId, selectedAgent?.id, defaultAgentId, selectedFilePath, currentSelection, historyMode, agents, externalAgents]);

  // Handle remove file from injection plan - use store method
  function handleRemoveFromPlan(path: string) {
    removeFile(path);
    // Update tokenEstimate based on current plan state after store update
    // Note: store handles its own token recalculation
  }

  // Handle undo remove - use store method
  function handleUndoRemove(path: string) {
    undoRemoveFile(path);
    // Store handles token recalculation internally
  }

  // Clean injection_plan for API calls - use store method
  function cleanInjectionPlan(): InjectionPlan | undefined {
    return getCleanPlan();
  }

  // Handle mention selection
  function handleSelectMention(item: MentionItem) {
    const lastAtIndex = inputText.lastIndexOf('@');
    const beforeAt = inputText.slice(0, lastAtIndex);
    setInputText(`${beforeAt}@${item.name} `);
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
          injection_plan: cleanInjectionPlan(),  // Clean before sending
        });

        // Check run status from backend response
        // - 'queued': 排队中（内置智能体或外部智能体忙）
        // - 'started': 已启动（外部智能体立即执行）
        if (result.status === 'queued') {
          queuedAgentNames.push(agent?.name || agentId);
          // run_queued event will be received via WebSocket to update store
          console.log(`[TargetedInputBox] Agent ${agentId} queued, queue_id:`, result.queue_id);
        } else if (result.status === 'started' && result.run_id) {
          // External agent started immediately - create placeholder run
          // run_started event will be received via WebSocket to finalize
          startedRunIds.push(result.run_id);
          console.log(`[TargetedInputBox] External agent ${agentId} started, run_id:`, result.run_id);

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
        } else {
          // Unknown status or missing run_id - log warning
          console.warn('[TargetedInputBox] Unexpected runs.start result:', result);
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
        injection_plan: cleanInjectionPlan(),  // Clean before sending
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

    // Parse @mentions (both internal and external)
    const explicitMentions = parseAgentMentions(inputText, agents, externalAgents);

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

    // 群聊场景（无 selectedAgent）：把第一个 @ 的智能体记为该 task 的默认，
    // 下一条不带 @ 的消息默认就发给它（per-task，存 localStorage）
    if (!selectedAgent && explicitMentions.length > 0) {
      setTaskDefault(taskId, explicitMentions[0]);
    }

    setIsSending(true);

    try {
      // Backend handles queue logic - just send to all target agents
      await sendMessageInternal(text, targetAgents);
      setInputText('');
      // Reset textarea height to default
      if (inputRef.current) {
        inputRef.current.style.height = '44px';
      }
      // Clear injection plan for next message
      setInjectionPlan(null);
    } finally {
      setIsSending(false);
    }
  }

  // Placeholder text showing default target
  const placeholderText = defaultAgentName
    ? t('taskDetail.inputPlaceholder', { name: defaultAgentName })
    : t('taskDetail.inputPlaceholderSimple');

  // Real-time parse of @mentions in current input
  const currentMentions = parseAgentMentions(inputText, agents, externalAgents);
  const currentMentionNames = currentMentions.map(id => {
    const internalAgent = agents.find(a => a.id === id);
    if (internalAgent) return internalAgent.name;
    const externalAgent = externalAgents.find(a => a.agent_id === id);
    if (externalAgent) return externalAgent.agent_id;
    return id;
  });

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
      {/* Injection Plan List - shows files to be injected */}
      {injectionPlan && (
        <InjectionPlanList
          plan={injectionPlan}
          onRemove={handleRemoveFromPlan}
          onUndoRemove={handleUndoRemove}
          expanded={injectionPlanExpanded}
          onToggleExpand={() => setInjectionPlanExpanded(!injectionPlanExpanded)}
        />
      )}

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

            // 自动调整高度
            const textarea = e.target;
            textarea.style.height = 'auto';
            const newHeight = Math.min(440, Math.max(44, textarea.scrollHeight));
            textarea.style.height = newHeight + 'px';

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
            if (showMentionList && filteredMentionItems.length > 0) {
              if (e.key === 'ArrowDown') {
                e.preventDefault();
                setMentionHighlightIndex(i => (i + 1) % filteredMentionItems.length);
              } else if (e.key === 'ArrowUp') {
                e.preventDefault();
                setMentionHighlightIndex(i => (i - 1 + filteredMentionItems.length) % filteredMentionItems.length);
              } else if (e.key === 'Enter') {
                e.preventDefault();
                handleSelectMention(filteredMentionItems[mentionHighlightIndex]);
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
            height: 44,
            minHeight: 44,
            maxHeight: 440,
            overflow: 'hidden',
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
      {showMentionList && filteredMentionItems.length > 0 && (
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
          {filteredMentionItems.map((item, index) => (
            <button
              key={`${item.type}-${item.id}`}
              ref={index === mentionHighlightIndex ? highlightItemRef : null}
              onClick={() => handleSelectMention(item)}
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
              {item.type === 'internal' ? (
                <User size={14} style={{ color: 'var(--text-tertiary)' }} />
              ) : item.agent_type === 'web' ? (
                <Globe size={14} style={{ color: 'var(--system-blue)' }} />
              ) : (
                <Terminal size={14} style={{ color: 'var(--system-purple)' }} />
              )}
              <span style={{
                fontSize: 'var(--text-footnote)',
                fontWeight: 'var(--weight-medium)',
                color: 'var(--text-primary)',
              }}>
                {item.name}
              </span>
              {item.type === 'external' && (
                <span style={{
                  fontSize: 'var(--text-caption2)',
                  color: item.agent_type === 'web' ? 'var(--system-blue)' : 'var(--system-purple)',
                  background: 'var(--bg-secondary)',
                  padding: '1px 4px',
                  borderRadius: 'var(--radius-sm)',
                }}>
                  {item.agent_type === 'web' ? 'Web' : 'CLI'}
                </span>
              )}
              <span style={{
                fontSize: 'var(--text-caption2)',
                color: 'var(--text-tertiary)',
              }}>
                {item.id}
              </span>
            </button>
          ))}
        </div>
      )}
    </div>
  );
}