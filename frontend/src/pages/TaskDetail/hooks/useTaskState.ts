//! useTaskState hook - task state management and loading

import { useState, useEffect, useRef } from 'react';
import { useNavigate } from 'react-router-dom';
import { useTranslation } from 'react-i18next';
import { tasksList, agentsList, artifactsList } from '../../../services/api';
import { connectWs, onWsReconnect } from '../../../services/ws';
import { useFolderStatusStore } from '../../../store/folderStatusStore';
import { useEditorStore } from '../../../store/editorStore';
import { useLayoutStore } from '../../../store/layoutStore';
import type { Task, Agent } from '../../../services/api';

export interface TaskStateResult {
  task: Task | null;
  agents: Agent[];
  loading: boolean;
  connecting: boolean;
  error: string | null;
  taskId: string | undefined;
  taskRef: React.MutableRefObject<Task | null>;
  tabsRef: React.MutableRefObject<any[]>;
  reloadTabRef: React.MutableRefObject<((fileId: string, content: string) => void) | null>;
  focusedFilePath: string | null;
  loadAgents: () => Promise<void>;
  updateAgent: (agent: Agent) => void;
  handleBack: () => void;
}

export function useTaskState(taskIdParam: string | undefined): TaskStateResult {
  const navigate = useNavigate();
  const { t } = useTranslation();

  // Task state
  const [task, setTask] = useState<Task | null>(null);
  const [loading, setLoading] = useState(true);
  const [connecting, setConnecting] = useState(true);
  const [error, setError] = useState<string | null>(null);

  // Agents state
  const [agents, setAgents] = useState<Agent[]>([]);

  // Folder status store
  const {
    setSelectedTaskId,
    setSelectedFilePath,
    setArtifactPaths,
  } = useFolderStatusStore();

  // Layout store
  const setSidebarCollapsed = useLayoutStore((state) => state.setSidebarCollapsed);

  // Editor store
  const initTask = useEditorStore((state) => state.initTask);
  const clearTask = useEditorStore((state) => state.clearTask);
  const tabs = useEditorStore((state) => state.tabs);
  const activeTabId = useEditorStore((state) => state.activeTabId);
  const reloadTab = useEditorStore((state) => state.reloadTab);

  // Keep refs for latest state
  const taskRef = useRef(task);
  const tabsRef = useRef(tabs);
  const reloadTabRef = useRef(reloadTab);
  taskRef.current = task;
  tabsRef.current = tabs;
  reloadTabRef.current = reloadTab;

  // Focused file path for runs.start - uses editor's active tab
  const focusedFilePath = activeTabId
    ? tabs.find((t: any) => t.fileId === activeTabId)?.filePath || null
    : null;

  // Auto-collapse sidebar when entering task detail page
  useEffect(() => {
    setSidebarCollapsed(true);
  }, [setSidebarCollapsed]);

  // Initialize editor store for this task
  useEffect(() => {
    if (taskIdParam) {
      initTask(taskIdParam);
    }
    return () => {
      clearTask();
    };
  }, [taskIdParam, initTask, clearTask]);

  // Initialize WebSocket connection
  useEffect(() => {
    let unsubReconnect: (() => void) | null = null;

    async function doInit() {
      try {
        await connectWs();
        setConnecting(false);
        if (taskIdParam) {
          loadTask(taskIdParam);
        }
        loadAgents();

        // 注册重连回调 - 重连后重新初始化状态
        unsubReconnect = onWsReconnect(() => {
          console.log('[TaskDetail] WS reconnected, reinitializing state');
          if (taskIdParam) {
            loadTask(taskIdParam);
          }
          loadAgents();
        });
      } catch (e) {
        setConnecting(false);
        setError(t('taskDetail.connectionFailed'));
        setLoading(false);
      }
    }

    doInit();

    return () => {
      if (unsubReconnect) {
        unsubReconnect();
      }
    };
  }, []);

  // Load task when taskId changes
  useEffect(() => {
    if (taskIdParam && !connecting) {
      loadTask(taskIdParam);
    }
  }, [taskIdParam, connecting]);

  async function loadTask(id: string) {
    setLoading(true);
    setError(null);
    setSelectedFilePath(null);

    try {
      const list = await tasksList();
      const found = list.find(t => t.id === id);
      if (found) {
        setTask(found);
        setSelectedTaskId(id);
        artifactsList(id)
          .then((paths) => setArtifactPaths(paths))
          .catch((e) => {
            // Don't log "WebSocket disconnected" errors - this is expected when connection closes
            if (!(e instanceof Error && e.message === 'WebSocket disconnected')) {
              console.error('Failed to load artifacts:', e);
            }
          });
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
      // Don't log "WebSocket disconnected" errors - this is expected when connection closes
      if (!(e instanceof Error && e.message === 'WebSocket disconnected')) {
        console.error('Failed to load agents:', e);
      }
    }
  }

  // 就地更新单个 agent（例如切换默认模型后），避免整列表刷新导致 UI 延迟
  function updateAgent(updatedAgent: Agent) {
    setAgents(prev => prev.map(a => (a.id === updatedAgent.id ? updatedAgent : a)));
  }

  function handleBack() {
    navigate('/tasks');
  }

  return {
    task,
    agents,
    loading,
    connecting,
    error,
    taskId: taskIdParam,
    taskRef,
    tabsRef,
    reloadTabRef,
    focusedFilePath,
    loadAgents,
    updateAgent,
    handleBack,
  };
}