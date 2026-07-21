//! Task Detail page - 任务详情页
//!
//! 布局结构：
//! - 顶部 TopBar：返回按钮 + 任务信息 + Agent状态条（可用智能体）
//! - 左列：文件树（文件区）固定宽度
//! - 中列+右列：使用 react-resizable-panels 实现可调整大小
//!   - 中列：详情面板（Run详情或文件预览）
//!   - 右列：Task Channel（Activity Feed + 输入框）

import { useState, useEffect } from 'react';
import { message } from 'antd';
import { useParams } from 'react-router-dom';
import { useTranslation } from 'react-i18next';
import { Panel, Group, Separator } from 'react-resizable-panels';
import { artifactsList } from '../../services/api';
import { useTaskChannelStore } from '../../store/taskChannelStore';
import { useFolderStatusStore } from '../../store/folderStatusStore';
import { useSettingsStore } from '../../store/settingsStore';
import { TaskBrowseTree } from '../../components/TaskBrowseTree';
import { TaskChannel, type TaskChannelMode } from '../../components/TaskChannel';
import { TaskDetailView } from '../../components/TaskDetailView';
import { ArtifactTraceDrawer } from '../../components/ArtifactTraceDrawer';
import { AgentStatusBar } from '../../components/AgentStatusBar';
import { ToolOutputStatusBar } from '../../components/ToolOutputStatusBar';
import { Loader2, ChevronRight } from '../../components/Icons';
import { TaskHeader } from './components/TaskHeader';
import { ExpandedFileModal } from './components/ExpandedFileModal';
import { useTaskState } from './hooks/useTaskState';
import { useTaskEvents } from './hooks/useTaskEvents';
import type { AgentInfo, InitializedExternalAgent } from '../../services/agentApi';
import { toAgentInfo, toAgentInfoFromExternal, externalAgentsList, externalAgentsScanLocal, subscribeExternalAgentCreated, subscribeExternalAgentInitialized, subscribeExternalAgentDeleted } from '../../services/agentApi';

export default function TaskDetailPage() {
  const { taskId } = useParams<{ taskId: string }>();
  const { t } = useTranslation();

  // Get task state from hook
  const {
    task,
    agents,
    loading,
    connecting,
    error,
    taskRef,
    tabsRef,
    reloadTabRef,
    focusedFilePath,
    loadAgents,
    updateAgent,
    handleBack,
  } = useTaskState(taskId);

  // Folder status store
  const {
    selectedFilePath,
    setSelectedFilePath,
    setArtifactPaths,
    isArtifact,
  } = useFolderStatusStore();

  // Settings store - for model providers
  const { settings } = useSettingsStore();

  // Detail view state
  const [selectedRunId, setSelectedRunId] = useState<string | undefined>(undefined);
  const [selectedAgent, setSelectedAgent] = useState<AgentInfo | null>(null);
  const [externalAgents, setExternalAgents] = useState<InitializedExternalAgent[]>([]);
  const [expandedFile, setExpandedFile] = useState<string | null>(null);
  const [fileTreeKey, setFileTreeKey] = useState(0);
  const [channelMode, setChannelMode] = useState<TaskChannelMode>('overview');
  const [previousChannelMode, setPreviousChannelMode] = useState<TaskChannelMode>('overview');

  // Editor panel visibility toggle
  const [hideEditor, setHideEditor] = useState(false);

  // File tree visibility toggle
  const [hideFileTree, setHideFileTree] = useState(false);

  // Channel visibility toggle
  const [hideChannel, setHideChannel] = useState(false);

  // Artifact trace drawer state
  const [traceDrawerPath, setTraceDrawerPath] = useState<string | null>(null);

  // Task channel store
  const { isRunning, getActiveAgentCount } = useTaskChannelStore();

  // File selection state
  const [currentSelection, setCurrentSelection] = useState<{
    text: string;
    startLine: number;
    endLine: number;
    byteOffset: number;
    byteCount: number;
  } | null>(null);

  // Use task events hook
  useTaskEvents({
    task,
    agents,
    taskRef,
    tabsRef,
    reloadTabRef,
    onFileTreeRefresh: () => setFileTreeKey(k => k + 1),
  });

  // Load agents after task is loaded
  useEffect(() => {
    if (task && agents.length === 0) {
      loadAgents();
    }
  }, [task, agents.length, loadAgents]);

  // Load external agents for this task
  useEffect(() => {
    if (task) {
      externalAgentsList(task.id)
        .then(setExternalAgents)
        .catch((e) => {
          // Don't log "WebSocket disconnected" errors - this is expected when connection closes
          if (!(e instanceof Error && e.message === 'WebSocket disconnected')) {
            console.error(e);
          }
        });
    }
  }, [task]);

  // Subscribe to external agent events to sync with AgentStatusBar
  useEffect(() => {
    if (!task) return;

    const unsubCreated = subscribeExternalAgentCreated((event) => {
      if (event.task_id === task.id && event.agents) {
        setExternalAgents(event.agents);
      }
    });
    const unsubInitialized = subscribeExternalAgentInitialized((event) => {
      if (event.task_id === task.id && event.agents) {
        setExternalAgents(event.agents);
      }
    });
    const unsubDeleted = subscribeExternalAgentDeleted((event) => {
      if (event.task_id === task.id && event.agents) {
        setExternalAgents(event.agents);
      }
    });
    return () => {
      unsubCreated();
      unsubInitialized();
      unsubDeleted();
    };
  }, [task]);

  // 扫描本地 claude/codex session（按 cwd 归属本任务）并造成 external_agent 实例
  const handleScanLocalAgents = async () => {
    if (!task) return;
    try {
      const result = await externalAgentsScanLocal(task.id);
      // 刷新 agent 列表，新实例立即出现在 AgentStatusBar
      externalAgentsList(task.id).then(setExternalAgents).catch(() => {});
      if (result.created_count > 0) {
        message.success(t('taskDetail.scanLocalSuccess', { count: result.created_count }));
      } else {
        message.info(t('taskDetail.scanLocalNone', { total: result.scanned_total }));
      }
    } catch (e) {
      console.error('scanLocal failed:', e);
      message.error(t('taskDetail.scanLocalFailed'));
    }
  };

  // Handler functions
  function handleRunSelect(runId: string) {
    setSelectedRunId(runId);
    setSelectedAgent(null);
    setChannelMode('run_detail');
  }

  function handleCloseRunDetail() {
    setChannelMode('overview');
    setSelectedRunId(undefined);
  }

  function handleAgentSelect(agent: AgentInfo | null) {
    if (agent && channelMode !== 'agent') {
      setPreviousChannelMode(channelMode);
    }
    setSelectedAgent(agent);
    setSelectedRunId(undefined);
    setSelectedFilePath(null);
    if (agent) {
      setChannelMode('agent');
    }
  }

  function handleSelectAgentFromStatusBar(agentId: string) {
    // First check if it's an internal agent
    const agentObj = agents.find(a => a.id === agentId || a.name === agentId);
    if (agentObj) {
      handleAgentSelect(toAgentInfo(agentObj));
      return;
    }
    // Check if it's an external agent
    const extAgent = externalAgents.find(a => a.agent_id === agentId);
    if (extAgent) {
      handleAgentSelect(toAgentInfoFromExternal(extAgent));
    }
  }

  function handleToggleChannelMode() {
    setChannelMode(prev => prev === 'overview' ? 'workspace' : 'overview');
    setSelectedAgent(null);
  }

  function handleCloseAgentChat() {
    setSelectedAgent(null);
    setChannelMode(previousChannelMode);
  }

  function handleFileSelectFromActivity(path: string) {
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
    if (ext && binaryExts.has(ext)) return;
    setSelectedFilePath(path);
    setSelectedRunId(undefined);
    setSelectedAgent(null);
    setChannelMode('overview');
  }

  function handleSelectionChange(selection: typeof currentSelection) {
    setCurrentSelection(selection);
  }

  function handleExpandFile() {
    setExpandedFile(selectedFilePath);
  }

  function handleCloseExpandedFile() {
    setExpandedFile(null);
  }

  function handleTabClose(_closedFilePath: string, newActiveFilePath: string | null) {
    setSelectedFilePath(newActiveFilePath);
  }

  function handleExpandedTabClose(_closedFilePath: string, newActiveFilePath: string | null) {
    if (!newActiveFilePath) {
      setExpandedFile(null);
    } else {
      setExpandedFile(newActiveFilePath);
    }
  }

  // Get task state
  const hasRunning = task ? isRunning(task.id) : false;
  const activeAgentCount = task ? getActiveAgentCount(task.id) : 0;

  // Loading and error states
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
        <button onClick={handleBack} className="btn-secondary focus-ring">
          {t('taskDetail.returnToTaskList')}
        </button>
      </div>
    );
  }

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
            modelProviders={settings?.modelProviders}
            globalDefaultModel={settings?.defaultModel}
            onAgentModelUpdated={updateAgent}
            onScanLocalAgents={handleScanLocalAgents}
          />
        }
      />

      <div style={{ flex: 1, display: 'flex', minHeight: 0, overflow: 'hidden', position: 'relative' }}>
        {/* Full layout: Left (File Tree) + Middle (Detail) + Right (Channel) - all resizable */}
        <Group orientation="horizontal" style={{ flex: 1, width: '100%', height: '100%' }}>
          {/* Left: File tree - conditionally hidden */}
          {!hideFileTree ? (
            <>
              <Panel defaultSize="15%" minSize="10%" maxSize="35%" style={{ height: '100%' }}>
                <div style={{
                  height: '100%',
                  display: 'flex',
                  flexDirection: 'column',
                  borderRight: '1px solid var(--separator)',
                  overflow: 'hidden',
                }}>
                  <div style={{ flex: 1, overflow: 'auto' }}>
                    <TaskBrowseTree
                      taskId={task.id}
                      selectedFilePath={selectedFilePath}
                      onFileSelect={setSelectedFilePath}
                      onCollapse={() => setHideFileTree(true)}
                      onArtifactChange={() => {
                        artifactsList(task.id)
                          .then((paths) => setArtifactPaths(paths))
                          .catch((e) => {
                            // Don't log "WebSocket disconnected" errors - this is expected when connection closes
                            if (!(e instanceof Error && e.message === 'WebSocket disconnected')) {
                              console.error('Failed to reload artifacts:', e);
                            }
                          });
                      }}
                      refreshKey={fileTreeKey}
                    />
                  </div>
                </div>
              </Panel>

              <Separator style={{
                width: '4px',
                background: 'var(--separator)',
                cursor: 'col-resize',
                transition: 'background 0.2s',
              }} />
            </>
          ) : (
            // Collapsed file tree - expand button
            <div style={{
              width: '32px',
              height: '100%',
              display: 'flex',
              flexDirection: 'column',
              alignItems: 'center',
              justifyContent: 'center',
              borderRight: '1px solid var(--separator)',
              background: 'var(--bg-secondary)',
              transition: 'background 0.2s',
            }}>
              <button
                onClick={() => setHideFileTree(false)}
                className="focus-ring"
                title={t('taskDetail.expandFileTree') || '展开文件树'}
                style={{
                  padding: '8px',
                  border: 'none',
                  background: 'transparent',
                  cursor: 'pointer',
                  color: 'var(--text-tertiary)',
                  borderRadius: '6px',
                  display: 'flex',
                  alignItems: 'center',
                  justifyContent: 'center',
                  transition: 'background 0.15s, color 0.15s',
                }}
                onMouseEnter={(e) => {
                  e.currentTarget.style.background = 'var(--fill-tertiary)';
                  e.currentTarget.style.color = 'var(--text-primary)';
                }}
                onMouseLeave={(e) => {
                  e.currentTarget.style.background = 'transparent';
                  e.currentTarget.style.color = 'var(--text-tertiary)';
                }}
              >
                <ChevronRight size={16} />
              </button>
            </div>
          )}

          {/* Middle: Task detail view - conditionally hidden */}
          {!hideEditor ? (
            <>
              <Panel defaultSize="55%" minSize="30%" style={{ height: '100%' }}>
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
                    onCollapse={() => setHideEditor(true)}
                  />
                </div>
              </Panel>

              <Separator style={{
                width: '4px',
                background: 'var(--separator)',
                cursor: 'col-resize',
                transition: 'background 0.2s',
              }} />
            </>
          ) : (
            // Collapsed editor - expand button
            <div style={{
              width: '32px',
              height: '100%',
              display: 'flex',
              flexDirection: 'column',
              alignItems: 'center',
              justifyContent: 'center',
              borderRight: '1px solid var(--separator)',
              background: 'var(--bg-secondary)',
              transition: 'background 0.2s',
            }}>
              <button
                onClick={() => setHideEditor(false)}
                className="focus-ring"
                title={t('taskDetail.expandEditor') || '展开编辑器'}
                style={{
                  padding: '8px',
                  border: 'none',
                  background: 'transparent',
                  cursor: 'pointer',
                  color: 'var(--text-tertiary)',
                  borderRadius: '6px',
                  display: 'flex',
                  alignItems: 'center',
                  justifyContent: 'center',
                  transition: 'background 0.15s, color 0.15s',
                }}
                onMouseEnter={(e) => {
                  e.currentTarget.style.background = 'var(--fill-tertiary)';
                  e.currentTarget.style.color = 'var(--text-primary)';
                }}
                onMouseLeave={(e) => {
                  e.currentTarget.style.background = 'transparent';
                  e.currentTarget.style.color = 'var(--text-tertiary)';
                }}
              >
                <ChevronRight size={16} />
              </button>
            </div>
          )}

          {/* Right: Task channel */}
          {!hideChannel ? (
            <Panel defaultSize={hideEditor ? "85%" : "30%"} minSize="15%" maxSize="85%" style={{ height: '100%' }}>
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
                  hideHeader={false}
                  onCollapse={() => setHideChannel(true)}
                />
              </div>
            </Panel>
          ) : (
            // Collapsed channel - expand button
            <div style={{
              width: '32px',
              height: '100%',
              display: 'flex',
              flexDirection: 'column',
              alignItems: 'center',
              justifyContent: 'center',
              borderLeft: '1px solid var(--separator)',
              background: 'var(--bg-secondary)',
              transition: 'background 0.2s',
            }}>
              <button
                onClick={() => setHideChannel(false)}
                className="focus-ring"
                title={t('taskDetail.expandChannel') || '展开对话区'}
                style={{
                  padding: '8px',
                  border: 'none',
                  background: 'transparent',
                  cursor: 'pointer',
                  color: 'var(--text-tertiary)',
                  borderRadius: '6px',
                  display: 'flex',
                  alignItems: 'center',
                  justifyContent: 'center',
                  transition: 'background 0.15s, color 0.15s',
                }}
                onMouseEnter={(e) => {
                  e.currentTarget.style.background = 'var(--fill-tertiary)';
                  e.currentTarget.style.color = 'var(--text-primary)';
                }}
                onMouseLeave={(e) => {
                  e.currentTarget.style.background = 'transparent';
                  e.currentTarget.style.color = 'var(--text-tertiary)';
                }}
              >
                <ChevronRight size={16} />
              </button>
            </div>
          )}
        </Group>
      </div>

      {/* Expanded file modal */}
      <ExpandedFileModal
        expandedFile={expandedFile}
        task={task}
        onClose={handleCloseExpandedFile}
        onSelectionChange={handleSelectionChange}
        isArtifact={isArtifact}
        onOpenTrace={setTraceDrawerPath}
        onTabClose={handleExpandedTabClose}
      />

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