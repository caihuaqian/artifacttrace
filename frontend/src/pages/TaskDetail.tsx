//! Task Detail page - 任务详情页
//!
//! 布局结构：
//! - 顶部 TopBar：返回按钮 + 任务信息 + Agent状态条（可用智能体）
//! - 左列：文件树（文件区）固定宽度
//! - 中列+右列：使用 react-resizable-panels 实现可调整大小
//!   - 中列：详情面板（Run详情或文件预览）
//!   - 右列：Task Channel（Activity Feed + 输入框）
//! - 抽屉：点击智能体/群聊时，从顶部下拉覆盖中列和右列

import { useEffect, useState, useRef } from 'react';
import { useParams, useNavigate } from 'react-router-dom';
import { useTranslation } from 'react-i18next';
import { message } from 'antd';
import { Panel, Group, Separator } from 'react-resizable-panels';
import { tasksList, agentsList, subscribeRunEvents, tasksSubscribe, artifactsList, fileRead } from '../services/api';
import { connectWs } from '../services/ws';
import type { Task, Agent } from '../services/api';
import type { WsMessage } from '../services/ws';
import type { TraceEvent } from '../services/api';
import { useTaskChannelStore } from '../store/taskChannelStore';
import { useFolderStatusStore } from '../store/folderStatusStore';
import { useLayoutStore } from '../store/layoutStore';
import { useEditorStore } from '../store/editorStore';
import { TaskBrowseTree } from '../components/TaskBrowseTree';
import { TaskChannel, type TaskChannelMode } from '../components/TaskChannel';
import { TaskDetailView } from '../components/TaskDetailView';
import { ArtifactTraceDrawer } from '../components/ArtifactTraceDrawer';
import { AgentStatusBar } from '../components/AgentStatusBar';
import { FolderIcon, ArrowLeft, Loader2 } from '../components/Icons';
import { saveEditorScrollPosition } from '../components/editor/EditorArea';

/// Status color mapping
const STATUS_COLORS: Record<string, string> = {
  'idle': 'var(--text-tertiary)',
  'in-progress': 'var(--system-orange)',
  'completed': 'var(--system-green)',
  'pending': 'var(--text-tertiary)',
  'running': 'var(--system-blue)',
};

/// Task header - shows task info at top with back button and agent status bar
function TaskHeader({ task, isRunning, activeAgentCount, onBack, agentStatusBar, t }: {
  task: Task | null;
  isRunning: boolean;
  activeAgentCount: number;
  onBack: () => void;
  agentStatusBar?: React.ReactNode;
  t: (key: string, options?: any) => string;
}) {
  if (!task) return null;

  return (
    <div style={{
      padding: 'var(--space-3) var(--space-4)',
      borderBottom: '1px solid var(--separator)',
      display: 'flex',
      alignItems: 'center',
      justifyContent: 'space-between',
      flexShrink: 0,
      background: 'var(--bg)',
    }}>
      {/* Left: Back button + Task info */}
      <div style={{ display: 'flex', alignItems: 'center', gap: 'var(--space-3)' }}>
        <button
          onClick={onBack}
          className="focus-ring"
          style={{
            padding: 'var(--space-1)',
            border: 'none',
            background: 'transparent',
            cursor: 'pointer',
            color: 'var(--text-secondary)',
            display: 'flex',
            alignItems: 'center',
          }}
        >
          <ArrowLeft size={18} />
        </button>
        <FolderIcon size={18} style={{ color: 'var(--text-tertiary)' }} />
        <div>
          <div style={{
            fontSize: 'var(--text-footnote)',
            fontWeight: 'var(--weight-semibold)',
            color: 'var(--text-primary)',
          }}>
            {task.title || task.id}
          </div>
          <div style={{
            fontSize: 'var(--text-caption2)',
            color: 'var(--text-tertiary)',
            display: 'flex',
            alignItems: 'center',
            gap: 'var(--space-2)',
          }}>
            <span style={{ display: 'flex', alignItems: 'center', gap: 3 }}>
              <span style={{
                width: 5,
                height: 5,
                borderRadius: '50%',
                background: isRunning ? 'var(--system-blue)' : STATUS_COLORS[task.status] || 'var(--text-tertiary)',
              }} />
              {isRunning ? 'running' : task.status || 'idle'}
            </span>
            {activeAgentCount > 0 && (
              <span style={{ color: 'var(--system-blue)' }}>
                {t('taskDetail.agentActive', { count: activeAgentCount })}
              </span>
            )}
          </div>
        </div>
      </div>

      {/* Right: Agent status bar */}
      {agentStatusBar}
    </div>
  );
}

export default function TaskDetailPage() {
  const { taskId } = useParams<{ taskId: string }>();
  const navigate = useNavigate();
  const { t } = useTranslation();

  // Task state
  const [task, setTask] = useState<Task | null>(null);
  const [loading, setLoading] = useState(true);
  const [connecting, setConnecting] = useState(true);
  const [error, setError] = useState<string | null>(null);

  // Agents state
  const [agents, setAgents] = useState<Agent[]>([]);

  // Detail view state
  const [selectedRunId, setSelectedRunId] = useState<string | undefined>(undefined);
  const [selectedAgent, setSelectedAgent] = useState<Agent | null>(null);
  const [expandedFile, setExpandedFile] = useState<string | null>(null);
  const [fileTreeKey, setFileTreeKey] = useState(0);
  const [channelMode, setChannelMode] = useState<TaskChannelMode>('overview');  // 'overview' | 'workspace' | 'agent' | 'run_detail'
  const [previousChannelMode, setPreviousChannelMode] = useState<TaskChannelMode>('overview');  // Save mode before entering agent chat

  // Artifact trace drawer state
  const [traceDrawerPath, setTraceDrawerPath] = useState<string | null>(null);

  // Task channel store
  const { handleTraceEvent, isRunning, getActiveAgentCount, updateAgentQueue, updateHistoryStats, setCompactProgress } = useTaskChannelStore();

  // Folder status store (for tree highlighting and artifact status)
  const {
    selectedFilePath,
    setSelectedTaskId,
    setSelectedFilePath,
    setArtifactPaths,
    isArtifact,
  } = useFolderStatusStore();

  // Layout store
  const setSidebarCollapsed = useLayoutStore((state) => state.setSidebarCollapsed);

  // Editor store
  const initTask = useEditorStore((state) => state.initTask);
  const clearTask = useEditorStore((state) => state.clearTask);
  const tabs = useEditorStore((state) => state.tabs);
  const activeTabId = useEditorStore((state) => state.activeTabId);
  const reloadTab = useEditorStore((state) => state.reloadTab);

  // Keep refs for latest state to use in handleRunEvent
  const tabsRef = useRef(tabs);
  const reloadTabRef = useRef(reloadTab);
  const taskRef = useRef(task);
  tabsRef.current = tabs;
  reloadTabRef.current = reloadTab;
  taskRef.current = task;

  // Focused file path for runs.start - uses editor's active tab, NOT tree selection
  const focusedFilePath = activeTabId
    ? tabs.find(t => t.fileId === activeTabId)?.filePath || null
    : null;

  // Refs
  const unsubscribeRef = useRef<(() => void) | null>(null);

  // Auto-collapse sidebar when entering task detail page
  useEffect(() => {
    setSidebarCollapsed(true);
  }, [setSidebarCollapsed]);

  // Initialize editor store for this task
  useEffect(() => {
    if (taskId) {
      initTask(taskId);
    }
    return () => {
      // Clear editor state when leaving task page
      clearTask();
    };
  }, [taskId, initTask, clearTask]);

  // Initialize WebSocket connection
  useEffect(() => {
    initWs();
  }, []);

  async function initWs() {
    try {
      await connectWs();
      setConnecting(false);
      if (taskId) {
        loadTask(taskId);
      }
      loadAgents();
    } catch (e) {
      setConnecting(false);
      setError(t('taskDetail.connectionFailed'));
      setLoading(false);
    }
  }

  // Load task when taskId changes
  useEffect(() => {
    if (taskId && !connecting) {
      loadTask(taskId);
    }
  }, [taskId, connecting]);

  async function loadTask(id: string) {
    setLoading(true);
    setError(null);
    // Clear previous task state
    setSelectedFilePath(null);
    setSelectedRunId(undefined);
    setSelectedAgent(null);
    setChannelMode('overview');

    try {
      const list = await tasksList();
      const found = list.find(t => t.id === id);
      if (found) {
        setTask(found);
        setSelectedTaskId(id);
        // Load artifacts list
        artifactsList(id)
          .then((paths) => setArtifactPaths(paths))
          .catch((e) => console.error('Failed to load artifacts:', e));
      } else {
        setError(t('taskDetail.taskNotFound'));
      }
    } catch (e) {
      setError(t('taskDetail.loadTaskFailed'));
    } finally {
      setLoading(false);
    }
  }

  async function loadAgents() {
    try {
      const list = await agentsList();
      setAgents(list);
    } catch (e) {
      console.error('Failed to load agents:', e);
    }
  }

  // Subscribe to run events for the selected task
  useEffect(() => {
    if (task) {
      // Subscribe to the task's events on backend
      tasksSubscribe(task.id)
        .then((result) => {
          console.log('[TaskDetail] Subscribed to task:', task.id, result);

          // 同步队列状态
          if (result.agent_queues) {
            for (const [agentId, items] of Object.entries(result.agent_queues)) {
              updateAgentQueue(task.id, agentId, items as any[]);
            }
            console.log('[TaskDetail] Synced queue state:', result.queue_count, 'items');
          }
        })
        .catch((e) => {
          console.error('[TaskDetail] Failed to subscribe to task:', e);
        });

      // Subscribe to run events (global listener)
      unsubscribeRef.current = subscribeRunEvents((msg: WsMessage) => {
        handleRunEvent(msg);
      });
    }

    return () => {
      if (unsubscribeRef.current) {
        unsubscribeRef.current();
      }
    };
  }, [task]);

  // Handle run events from WebSocket
  function handleRunEvent(msg: WsMessage) {
    // Handle history stats update
    if (msg.type === 'task.history_stats_updated') {
      const stats = msg.payload as {
        task_id: string;
        history_summary_tokens: number;
        history_messages_tokens: number;
        has_summary: boolean;
        recent_messages_count: number;
      };
      console.log('[TaskDetail] task.history_stats_updated:', stats?.task_id, 'vs task:', task?.id);
      if (stats && task && stats.task_id === task.id) {
        updateHistoryStats(task.id, {
          historySummaryTokens: stats.history_summary_tokens,
          historyMessagesTokens: stats.history_messages_tokens,
          hasSummary: stats.has_summary,
          recentMessagesCount: stats.recent_messages_count,
        });
      }
      return;
    }

    // Handle run.deleted event
    if (msg.type === 'run.deleted') {
      const payload = msg.payload as { task_id: string; run_id: string };
      console.log('[TaskDetail] run.deleted:', payload?.task_id, payload?.run_id);
      // Refresh run list if needed
      return;
    }

    if (msg.type !== 'run.event') return;

    const event = msg.payload as TraceEvent;
    if (!event) return;

    // Handle compact_started TraceEvent
    if (event.event_type === 'compact_started') {
      const taskId = event.task_id;
      console.log('[TaskDetail] compact_started TraceEvent:', taskId, 'vs task:', task?.id, 'run_id:', event.run_id);
      if (taskId && task && taskId === task.id) {
        setCompactProgress(task.id, {
          compactId: event.run_id,
          progress: 0,
          status: 'pending',
          message: '准备压缩...',
        });
      }
      return;
    }

    // Handle compact_progress TraceEvent
    if (event.event_type === 'compact_progress') {
      const taskId = event.task_id;
      console.log('[TaskDetail] compact_progress TraceEvent:', taskId);
      if (taskId && task && taskId === task.id) {
        // Parse content for progress info
        let progress = 0;
        let progressMessage: string | undefined;
        if (event.content) {
          try {
            const contentObj = typeof event.content === 'string' ? JSON.parse(event.content) : event.content;
            progress = contentObj.progress || 0;
            progressMessage = contentObj.message;
          } catch (e) {
            console.error('[TaskDetail] Failed to parse compact_progress content:', e);
          }
        }
        setCompactProgress(task.id, {
          compactId: event.run_id,
          progress,
          status: 'running',
          message: progressMessage,
        });
      }
      return;
    }

    // Handle compact_completed TraceEvent
    if (event.event_type === 'compact_completed') {
      const taskId = event.task_id;
      console.log('[TaskDetail] compact_completed TraceEvent:', taskId, 'vs task:', task?.id);
      if (taskId && task && taskId === task.id) {
        setCompactProgress(task.id, undefined); // Clear progress
        // Parse content for stats if available
        if (event.content) {
          try {
            const contentObj = typeof event.content === 'string' ? JSON.parse(event.content) : event.content;
            console.log('[TaskDetail] compact completed:', contentObj.compacted_runs, 'runs, saved:', contentObj.saved_tokens, 'tokens');
          } catch (e) {
            console.error('[TaskDetail] Failed to parse compact_completed content:', e);
          }
        }
      }
      return;
    }

    // Handle compact_failed TraceEvent
    if (event.event_type === 'compact_failed') {
      const taskId = event.task_id;
      console.log('[TaskDetail] compact_failed TraceEvent:', taskId, 'vs task:', task?.id);
      if (taskId && task && taskId === task.id) {
        setCompactProgress(task.id, undefined); // Clear progress
        // Show message for compact result
        if (event.head?.error) {
          // Backend sends localized message "历史消息太少，无需压缩"
          if (event.head.error.includes('太少') || event.head.error === 'No new runs to compact') {
            message.info(t('taskDetail.noRunsToCompact'));
          } else {
            message.warning(t('taskDetail.compactFailed', { error: event.head.error }));
          }
        }
      }
      return;
    }

    // Handle file_changed event
    if (event.event_type === 'file_changed') {
      const currentTask = taskRef.current;
      console.log('[TaskDetail] File changed event:', event);
      console.log('[TaskDetail] currentTask:', currentTask?.id, 'event.task_id:', event.task_id);

      if (currentTask && event.task_id && event.task_id !== currentTask.id) {
        console.log('[TaskDetail] Skipping: different task');
        return;
      }

      // Refresh file tree
      setFileTreeKey(k => k + 1);

      // Check if the changed file is open in editor
      // content is a JSON string with path info
      const content = (event as any).content;
      console.log('[TaskDetail] Raw content:', content, 'type:', typeof content);

      let changedPath: string | null = null;

      if (content) {
        try {
          // Handle double-encoded JSON (content is a JSON string containing another JSON string)
          let contentObj = typeof content === 'string' ? JSON.parse(content) : content;
          console.log('[TaskDetail] Parsed contentObj:', contentObj);

          // If path is still a string inside, try parsing again
          if (typeof contentObj === 'string') {
            contentObj = JSON.parse(contentObj);
            console.log('[TaskDetail] Double-parsed contentObj:', contentObj);
          }

          changedPath = contentObj.path;
        } catch (e) {
          console.error('[TaskDetail] Failed to parse file_changed content:', e);
        }
      }

      console.log('[TaskDetail] Changed path:', changedPath);

      const currentTabs = tabsRef.current;
      const currentReloadTab = reloadTabRef.current;

      console.log('[TaskDetail] currentTabs count:', currentTabs.length, 'currentTask:', currentTask?.id);

      if (changedPath && currentTabs.length > 0 && currentTask) {
        // Extract relative path from "tasks/{taskId}/{relativePath}"
        let relativePath = changedPath;
        const taskPrefix = `tasks/${currentTask.id}/`;
        if (relativePath.startsWith(taskPrefix)) {
          relativePath = relativePath.substring(taskPrefix.length);
        } else if (relativePath.startsWith('tasks/')) {
          // Remove "tasks/" and try to find taskId in path
          const withoutTasks = relativePath.substring(7);
          const slashIndex = withoutTasks.indexOf('/');
          if (slashIndex > 0) {
            relativePath = withoutTasks.substring(slashIndex + 1);
          }
        }

        console.log('[TaskDetail] Relative path:', relativePath, 'tabs:', currentTabs.map(t => t.filePath));

        // Find matching tab by relative path
        const matchingTab = currentTabs.find(tab => tab.filePath === relativePath);

        if (matchingTab) {
          console.log('[TaskDetail] Reloading open file:', matchingTab.filePath);
          //! Save scroll position before reloading
          if (currentTask) {
            saveEditorScrollPosition(currentTask.id, matchingTab.fileId, matchingTab.filePath);
          }
          // Reload the file content using fileRead
          fileRead(currentTask.id, matchingTab.filePath)
            .then((content) => {
              currentReloadTab(matchingTab.fileId, content);
              console.log('[TaskDetail] File reloaded successfully');
            })
            .catch((e) => {
              console.error('[TaskDetail] Failed to reload file:', e);
            });
        }
      }
      return;
    }

    if (!event.run_id) return;

    if (task && event.task_id && event.task_id !== task.id) {
      return;
    }

    handleTraceEvent(task?.id || '', event, agents);
  }

  // Handle run selection - switch to run_detail mode
  function handleRunSelect(runId: string) {
    setSelectedRunId(runId);
    setSelectedAgent(null);
    setChannelMode('run_detail');
  }

  // Handle closing run detail - return to overview
  function handleCloseRunDetail() {
    setChannelMode('overview');
    setSelectedRunId(undefined);
  }

  // Handle agent selection - show in right panel instead of drawer
  function handleAgentSelect(agent: Agent | null) {
    if (agent && channelMode !== 'agent') {
      // Save current mode before entering agent chat
      setPreviousChannelMode(channelMode);
    }
    setSelectedAgent(agent);
    setSelectedRunId(undefined);
    setSelectedFilePath(null);
    if (agent) {
      setChannelMode('agent');
    }
  }

  // Handle agent selection from AgentStatusBar
  function handleSelectAgentFromStatusBar(agentName: string) {
    const agentObj = agents.find(a => a.name === agentName);
    if (agentObj) {
      handleAgentSelect(agentObj);
    }
  }

  // Handle toggling channel mode (overview <-> workspace)
  function handleToggleChannelMode() {
    setChannelMode(prev => {
      if (prev === 'overview') {
        return 'workspace';
      } else {
        return 'overview';
      }
    });
    // Clear selected agent when switching modes
    setSelectedAgent(null);
  }

  // Close agent chat (return to previous mode)
  function handleCloseAgentChat() {
    setSelectedAgent(null);
    // Restore to previous mode (overview or workspace)
    setChannelMode(previousChannelMode);
  }

  // Handle file selection
  function handleFileSelectFromActivity(path: string) {
    // Check if file is editable
    const ext = path.split('.').pop()?.toLowerCase();
    const binaryExts = new Set([
      'png', 'jpg', 'jpeg', 'gif', 'svg', 'webp', 'ico', 'bmp',
      'pdf', 'doc', 'docx', 'xls', 'xlsx', 'ppt', 'pptx',
      'zip', 'tar', 'gz', 'rar', '7z', 'bz2',
      'mp3', 'mp4', 'wav', 'avi', 'mov', 'mkv', 'flv',
      'exe', 'dll', 'so', 'dylib', 'app', 'dmg',
      'db', 'sqlite', 'sqlite3',
      'pyc', 'pyo', 'class', 'jar', 'war',
    ]);
    if (ext && binaryExts.has(ext)) {
      // Don't open binary files in editor
      return;
    }
    setSelectedFilePath(path);
    setSelectedRunId(undefined);
    setSelectedAgent(null);
    setChannelMode('overview');
  }

  // File selection state
  const [currentSelection, setCurrentSelection] = useState<{ text: string; startLine: number; endLine: number; byteOffset: number; byteCount: number } | null>(null);

  function handleSelectionChange(selection: { text: string; startLine: number; endLine: number; byteOffset: number; byteCount: number } | null) {
    setCurrentSelection(selection);
  }

  function handleExpandFile() {
    setExpandedFile(selectedFilePath);
  }

  function handleCloseExpandedFile() {
    setExpandedFile(null);
  }

  //! Handle tab close - sync selectedFilePath with editor state
  function handleTabClose(_closedFilePath: string, newActiveFilePath: string | null) {
    // Update selectedFilePath to match new active tab (or null if all tabs closed)
    setSelectedFilePath(newActiveFilePath);
  }

  //! Handle tab close in expanded view - close expanded view if all tabs closed
  function handleExpandedTabClose(_closedFilePath: string, newActiveFilePath: string | null) {
    if (!newActiveFilePath) {
      // All tabs closed, close expanded view
      setExpandedFile(null);
    } else {
      // Update expanded file to new active tab
      setExpandedFile(newActiveFilePath);
    }
  }

  function handleBack() {
    navigate('/tasks');
  }

  // Get task state
  const hasRunning = task ? isRunning(task.id) : false;
  const activeAgentCount = task ? getActiveAgentCount(task.id) : 0;

  // Connection state
  if (connecting) {
    return (
      <div style={{
        height: '100%',
        display: 'flex',
        flexDirection: 'column',
        alignItems: 'center',
        justifyContent: 'center',
        gap: 'var(--space-3)',
        color: 'var(--text-secondary)',
      }}>
        <Loader2 size={24} className="animate-spin" />
        <span style={{ fontSize: 'var(--text-footnote)' }}>{t('taskDetail.connectingBackend')}</span>
      </div>
    );
  }

  // Error state
  if (error) {
    return (
      <div style={{
        height: '100%',
        display: 'flex',
        flexDirection: 'column',
        alignItems: 'center',
        justifyContent: 'center',
        gap: 'var(--space-3)',
        padding: 'var(--space-8)',
        textAlign: 'center',
      }}>
        <div style={{ color: 'var(--system-red)', fontSize: 'var(--text-footnote)' }}>{error}</div>
        <button
          onClick={handleBack}
          className="btn-secondary focus-ring"
          style={{
            padding: '8px 16px',
            borderRadius: 'var(--radius-sm)',
            fontSize: 'var(--text-caption1)',
            fontWeight: 'var(--weight-medium)',
          }}
        >
          {t('taskDetail.returnToTaskList')}
        </button>
      </div>
    );
  }

  // Loading state
  if (loading || !task) {
    return (
      <div style={{
        height: '100%',
        display: 'flex',
        flexDirection: 'column',
        alignItems: 'center',
        justifyContent: 'center',
        gap: 'var(--space-3)',
        color: 'var(--text-secondary)',
      }}>
        <Loader2 size={24} className="animate-spin" />
        <span style={{ fontSize: 'var(--text-footnote)' }}>{t('taskDetail.loadingTask')}</span>
      </div>
    );
  }

  return (
    <div style={{
      height: '100%',
      display: 'flex',
      flexDirection: 'column',
      background: 'var(--bg)',
      overflow: 'hidden',
      position: 'relative',
    }}>
      {/* Task header with AgentStatusBar */}
      <TaskHeader
        task={task}
        isRunning={hasRunning}
        activeAgentCount={activeAgentCount}
        onBack={handleBack}
        t={t}
        agentStatusBar={
          <AgentStatusBar
            taskId={task.id}
            agents={agents}
            onSelectAgent={handleSelectAgentFromStatusBar}
          />
        }
      />

      {/* Main content - three columns */}
      <div style={{ flex: 1, display: 'flex', minHeight: 0, overflow: 'hidden', position: 'relative' }}>
        {/* Left: File tree (fixed width) */}
        <div style={{
          width: 240,
          borderRight: '1px solid var(--separator)',
          display: 'flex',
          flexDirection: 'column',
          flexShrink: 0,
          overflow: 'hidden',
        }}>
          <div style={{
            padding: 'var(--space-2) var(--space-4)',
            fontSize: 'var(--text-caption1)',
            color: 'var(--text-tertiary)',
            borderBottom: '1px solid var(--separator)',
          }}>
            {t('taskDetail.fileArea')}
          </div>
          <div style={{ flex: 1, overflow: 'auto' }}>
            <TaskBrowseTree
              taskId={task.id}
              selectedFilePath={selectedFilePath}
              onFileSelect={setSelectedFilePath}
              onArtifactChange={() => {
                artifactsList(task.id)
                  .then((paths) => setArtifactPaths(paths))
                  .catch((e) => console.error('Failed to reload artifacts:', e));
              }}
              refreshKey={fileTreeKey}
            />
          </div>
        </div>

        {/* Middle + Right: Resizable panels */}
        <Group orientation="horizontal" style={{ flex: 1, width: '100%', height: '100%' }}>
          {/* Middle: Detail View */}
          <Panel defaultSize="70%" minSize="30%" style={{ height: '100%' }}>
            <div style={{
              height: '100%',
              display: 'flex',
              flexDirection: 'column',
              borderRight: '1px solid var(--separator)',
              overflow: 'hidden',
            }}>
              <TaskDetailView
                taskId={task.id}
                selectedFilePath={selectedFilePath}
                onExpand={selectedFilePath ? handleExpandFile : undefined}
                onSelectionChange={handleSelectionChange}
                isArtifact={selectedFilePath ? isArtifact(selectedFilePath) : false}
                onOpenTrace={setTraceDrawerPath}
                onTabClose={handleTabClose}
              />
            </div>
          </Panel>

          {/* Resize Handle */}
          <Separator
            style={{
              width: '4px',
              background: 'var(--separator)',
              cursor: 'col-resize',
              transition: 'background 0.2s',
            }}
          />

          {/* Right: Task Channel (Activity Feed) */}
          <Panel defaultSize="30%" minSize="15%" maxSize="50%" style={{ height: '100%' }}>
            <div style={{
              height: '100%',
              display: 'flex',
              flexDirection: 'column',
              overflow: 'hidden',
            }}>
              <TaskChannel
                taskId={task.id}
                agents={agents}
                onRunSelect={handleRunSelect}
                onFileSelect={handleFileSelectFromActivity}
                currentSelection={currentSelection}
                selectedFilePath={focusedFilePath}
                selectedAgent={selectedAgent}
                selectedRunId={selectedRunId}
                showInput={true}
                mode={channelMode}
                onCloseAgent={handleCloseAgentChat}
                onToggleChannelMode={handleToggleChannelMode}
                onCloseRunDetail={handleCloseRunDetail}
              />
            </div>
          </Panel>
        </Group>
      </div>

      {/* Expanded file modal */}
      {expandedFile && (
        <div
          onClick={handleCloseExpandedFile}
          style={{
            position: 'fixed',
            top: 0,
            left: 0,
            right: 0,
            bottom: 0,
            background: 'rgba(0, 0, 0, 0.5)',
            display: 'flex',
            alignItems: 'center',
            justifyContent: 'center',
            zIndex: 1000,
          }}
        >
          <div
            onClick={(e) => e.stopPropagation()}
            style={{
              width: '90vw',
              height: '90vh',
              background: 'var(--bg)',
              borderRadius: 'var(--radius-md)',
              boxShadow: '0 4px 20px rgba(0,0,0,0.3)',
              display: 'flex',
              flexDirection: 'column',
              overflow: 'hidden',
            }}
          >
            <TaskDetailView
              taskId={task.id}
              selectedFilePath={expandedFile}
              onSelectionChange={handleSelectionChange}
              isArtifact={expandedFile ? isArtifact(expandedFile) : false}
              onOpenTrace={setTraceDrawerPath}
              onTabClose={handleExpandedTabClose}
            />
          </div>
        </div>
      )}

      {/* Artifact Trace Drawer */}
      {traceDrawerPath && (
        <ArtifactTraceDrawer
          visible={!!traceDrawerPath}
          onClose={() => setTraceDrawerPath(null)}
          taskId={task.id}
          artifactPath={traceDrawerPath}
        />
      )}
    </div>
  );
}