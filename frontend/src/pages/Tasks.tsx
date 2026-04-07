//! Tasks List page - 任务卡片列表页
//!
//! 功能:
//! - 顶部显示全局任务统计
//! - 搜索框过滤任务
//! - 卡片网格展示任务
//! - 前端分页
//! - 点击卡片进入详情页

import { useEffect, useState, useMemo } from 'react';
import { useNavigate } from 'react-router-dom';
import { tasksList, tasksCreate, agentsList } from '../services/api';
import { connectWs } from '../services/ws';
import type { Task, Agent } from '../services/api';
import { useTaskChannelStore } from '../store/taskChannelStore';
import { FolderIcon, Plus, RefreshCw, Loader2, Search, ChevronLeft, ChevronRight } from '../components/Icons';

/// Status color mapping
const STATUS_COLORS: Record<string, string> = {
  'idle': 'var(--text-tertiary)',
  'in-progress': 'var(--system-orange)',
  'completed': 'var(--system-green)',
  'pending': 'var(--text-tertiary)',
  'running': 'var(--system-blue)',
};

/// Status label mapping
const STATUS_LABELS: Record<string, string> = {
  'idle': '空闲',
  'in-progress': '进行中',
  'completed': '已完成',
  'pending': '待处理',
  'running': '运行中',
};

/// Format token number (e.g., 1200 -> "1.2k")
function formatToken(n: number): string {
  if (n >= 1000000) return (n / 1000000).toFixed(1) + 'm';
  if (n >= 1000) return (n / 1000).toFixed(1) + 'k';
  return n.toString();
}

/// Format token usage display (e.g., "↑1.2k ↓800")
function formatTokenUsage(input: number | undefined, output: number | undefined): string | null {
  if (input === undefined && output === undefined) return null;
  const inputStr = formatToken(input || 0);
  const outputStr = formatToken(output || 0);
  return `↑${inputStr} ↓${outputStr}`;
}

/// Task card component
function TaskCard({ task, runningAgents, onClick }: {
  task: Task;
  runningAgents: number;
  onClick: () => void;
}) {
  const displayStatus = task.status || 'pending';
  const statusColor = STATUS_COLORS[displayStatus] || 'var(--text-tertiary)';
  const statusLabel = STATUS_LABELS[displayStatus] || displayStatus;

  return (
    <button
      onClick={onClick}
      className="focus-ring"
      style={{
        width: '100%',
        padding: 'var(--space-4)',
        background: 'var(--bg-card)',
        border: '1px solid var(--separator)',
        borderRadius: 'var(--radius-md)',
        cursor: 'pointer',
        textAlign: 'left',
        transition: 'box-shadow 0.15s ease, border-color 0.15s ease',
      }}
      onMouseEnter={(e) => {
        e.currentTarget.style.boxShadow = 'var(--shadow-card)';
        e.currentTarget.style.borderColor = 'var(--accent)';
      }}
      onMouseLeave={(e) => {
        e.currentTarget.style.boxShadow = 'none';
        e.currentTarget.style.borderColor = 'var(--separator)';
      }}
    >
      {/* Header: icon + title */}
      <div style={{ display: 'flex', alignItems: 'flex-start', gap: 'var(--space-3)', marginBottom: 'var(--space-3)' }}>
        <FolderIcon size={24} style={{ color: 'var(--text-tertiary)', flexShrink: 0, marginTop: 2 }} />
        <div style={{ flex: 1, minWidth: 0 }}>
          <div style={{
            fontSize: 'var(--text-subheadline)',
            fontWeight: 'var(--weight-semibold)',
            color: 'var(--text-primary)',
            whiteSpace: 'nowrap',
            overflow: 'hidden',
            textOverflow: 'ellipsis',
            marginBottom: 'var(--space-1)',
          }}>
            {task.title || task.id}
          </div>
          <div style={{
            fontSize: 'var(--text-caption2)',
            color: 'var(--text-tertiary)',
          }}>
            {task.id}
          </div>
        </div>
      </div>

      {/* Status bar */}
      <div style={{
        display: 'flex',
        alignItems: 'center',
        justifyContent: 'space-between',
        paddingTop: 'var(--space-3)',
        borderTop: '1px solid var(--separator)',
      }}>
        <div style={{ display: 'flex', alignItems: 'center', gap: 'var(--space-2)' }}>
          <span style={{
            width: 8,
            height: 8,
            borderRadius: '50%',
            background: statusColor,
          }} />
          <span style={{
            fontSize: 'var(--text-caption1)',
            color: statusColor,
            fontWeight: 'var(--weight-medium)',
          }}>
            {statusLabel}
          </span>
          {/* Token usage display */}
          {formatTokenUsage(task.total_input_tokens, task.total_output_tokens) && (
            <span style={{
              fontSize: 'var(--text-caption1)',
              color: 'var(--text-tertiary)',
              marginLeft: 'var(--space-2)',
            }}>
              {formatTokenUsage(task.total_input_tokens, task.total_output_tokens)}
            </span>
          )}
        </div>
        {runningAgents > 0 && (
          <span style={{
            fontSize: 'var(--text-caption1)',
            color: 'var(--system-blue)',
            display: 'flex',
            alignItems: 'center',
            gap: 'var(--space-1)',
          }}>
            <Loader2 size={12} className="animate-spin" />
            {runningAgents} Agent
          </span>
        )}
      </div>
    </button>
  );
}

/// Pagination component
function Pagination({ currentPage, totalPages, onPageChange }: {
  currentPage: number;
  totalPages: number;
  onPageChange: (page: number) => void;
}) {
  if (totalPages <= 1) return null;

  return (
    <div style={{
      display: 'flex',
      alignItems: 'center',
      justifyContent: 'center',
      gap: 'var(--space-2)',
      padding: 'var(--space-4)',
    }}>
      <button
        onClick={() => onPageChange(currentPage - 1)}
        disabled={currentPage <= 1}
        className="focus-ring"
        style={{
          padding: 'var(--space-1) var(--space-2)',
          background: 'var(--fill-tertiary)',
          border: 'none',
          borderRadius: 'var(--radius-sm)',
          cursor: currentPage > 1 ? 'pointer' : 'not-allowed',
          opacity: currentPage > 1 ? 1 : 0.5,
          display: 'flex',
          alignItems: 'center',
        }}
      >
        <ChevronLeft size={16} />
      </button>
      <span style={{
        fontSize: 'var(--text-caption1)',
        color: 'var(--text-secondary)',
        padding: '0 var(--space-2)',
      }}>
        {currentPage} / {totalPages}
      </span>
      <button
        onClick={() => onPageChange(currentPage + 1)}
        disabled={currentPage >= totalPages}
        className="focus-ring"
        style={{
          padding: 'var(--space-1) var(--space-2)',
          background: 'var(--fill-tertiary)',
          border: 'none',
          borderRadius: 'var(--radius-sm)',
          cursor: currentPage < totalPages ? 'pointer' : 'not-allowed',
          opacity: currentPage < totalPages ? 1 : 0.5,
          display: 'flex',
          alignItems: 'center',
        }}
      >
        <ChevronRight size={16} />
      </button>
    </div>
  );
}

export default function TasksListPage() {
  const navigate = useNavigate();

  // Task list state
  const [tasks, setTasks] = useState<Task[]>([]);
  const [loading, setLoading] = useState(true);
  const [connecting, setConnecting] = useState(true);
  const [error, setError] = useState<string | null>(null);

  // Agents state (for running status) - loaded but used via store
  const [, setAgents] = useState<Agent[]>([]);

  // Search and pagination state
  const [searchQuery, setSearchQuery] = useState('');
  const [currentPage, setCurrentPage] = useState(1);
  const pageSize = 8; // 8 cards per page (2 rows of 4)

  // Task channel store for running status
  const { isRunning, getActiveAgentCount } = useTaskChannelStore();

  // Initialize WebSocket connection
  useEffect(() => {
    initWs();
  }, []);

  async function initWs() {
    try {
      await connectWs();
      setConnecting(false);
      loadTasks();
      loadAgents();
    } catch (e) {
      setConnecting(false);
      setError('连接后端失败，请确保后端服务已启动');
      setLoading(false);
    }
  }

  async function loadTasks() {
    setLoading(true);
    setError(null);
    try {
      const list = await tasksList();
      setTasks(list);
    } catch (e) {
      setError('加载任务列表失败');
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

  // Create new task
  async function handleCreateTask() {
    const title = prompt('请输入任务名称:');
    if (!title?.trim()) return;

    try {
      const newTask = await tasksCreate(title.trim());
      setTasks(prev => [newTask, ...prev]);
      // Navigate to the new task detail page
      navigate(`/tasks/${newTask.id}`);
    } catch (e) {
      console.error('Failed to create task:', e);
      alert('创建任务失败');
    }
  }

  // Filter tasks by search query
  const filteredTasks = useMemo(() => {
    if (!searchQuery.trim()) return tasks;
    const query = searchQuery.toLowerCase();
    return tasks.filter(task =>
      task.id.toLowerCase().includes(query) ||
      (task.title && task.title.toLowerCase().includes(query))
    );
  }, [tasks, searchQuery]);

  // Paginate filtered tasks
  const totalPages = Math.ceil(filteredTasks.length / pageSize);
  const paginatedTasks = useMemo(() => {
    const start = (currentPage - 1) * pageSize;
    return filteredTasks.slice(start, start + pageSize);
  }, [filteredTasks, currentPage, pageSize]);

  // Reset to page 1 when search changes
  useEffect(() => {
    setCurrentPage(1);
  }, [searchQuery]);

  // Handle task card click
  function handleTaskClick(task: Task) {
    navigate(`/tasks/${task.id}`);
  }

  // Calculate statistics
  const totalTasks = tasks.length;
  const runningTasks = tasks.filter(t => isRunning(t.id)).length;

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
        <span style={{ fontSize: 'var(--text-footnote)' }}>连接后端服务...</span>
      </div>
    );
  }

  // Error state
  if (error && tasks.length === 0) {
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
          onClick={loadTasks}
          className="btn-secondary focus-ring"
          style={{
            padding: '8px 16px',
            borderRadius: 'var(--radius-sm)',
            fontSize: 'var(--text-caption1)',
            fontWeight: 'var(--weight-medium)',
          }}
        >
          重试
        </button>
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
    }}>
      {/* Top bar */}
      <div style={{
        padding: 'var(--space-3) var(--space-4)',
        borderBottom: '1px solid var(--separator)',
        flexShrink: 0,
      }}>
        <div style={{
          display: 'flex',
          alignItems: 'center',
          justifyContent: 'space-between',
          marginBottom: 'var(--space-3)',
        }}>
          <div style={{
            fontSize: 'var(--text-title3)',
            fontWeight: 'var(--weight-semibold)',
            color: 'var(--text-primary)',
          }}>
            全局任务
            <span style={{
              fontSize: 'var(--text-caption1)',
              color: 'var(--text-tertiary)',
              marginLeft: 'var(--space-2)',
            }}>
              (总共 {totalTasks} 项, {runningTasks} 项运行)
            </span>
          </div>
          <div style={{ display: 'flex', alignItems: 'center', gap: 'var(--space-2)' }}>
            <button
              onClick={loadTasks}
              className="btn-secondary focus-ring"
              disabled={loading}
              style={{
                borderRadius: 'var(--radius-sm)',
                padding: '6px 12px',
                fontSize: 'var(--text-caption1)',
                fontWeight: 'var(--weight-medium)',
                border: 'none',
                display: 'flex',
                alignItems: 'center',
                gap: 4,
              }}
            >
              <RefreshCw size={14} className={loading ? 'animate-spin' : ''} />
              刷新
            </button>
            <button
              onClick={handleCreateTask}
              className="btn-primary focus-ring"
              style={{
                borderRadius: 'var(--radius-sm)',
                padding: '6px 12px',
                fontSize: 'var(--text-caption1)',
                fontWeight: 'var(--weight-semibold)',
                border: 'none',
                display: 'flex',
                alignItems: 'center',
                gap: 4,
              }}
            >
              <Plus size={14} />
              新建
            </button>
          </div>
        </div>

        {/* Search box */}
        <div style={{
          display: 'flex',
          alignItems: 'center',
          gap: 'var(--space-2)',
          padding: 'var(--space-2) var(--space-3)',
          background: 'var(--fill-secondary)',
          borderRadius: 'var(--radius-sm)',
        }}>
          <Search size={16} style={{ color: 'var(--text-tertiary)' }} />
          <input
            type="text"
            value={searchQuery}
            onChange={(e) => setSearchQuery(e.target.value)}
            placeholder="搜索任务..."
            className="focus-ring"
            style={{
              flex: 1,
              border: 'none',
              background: 'transparent',
              fontSize: 'var(--text-footnote)',
              color: 'var(--text-primary)',
              outline: 'none',
            }}
          />
          {searchQuery && (
            <button
              onClick={() => setSearchQuery('')}
              style={{
                padding: 2,
                border: 'none',
                background: 'transparent',
                cursor: 'pointer',
                color: 'var(--text-tertiary)',
              }}
            >
              ×
            </button>
          )}
        </div>
      </div>

      {/* Task cards grid */}
      <div style={{ flex: 1, overflow: 'auto', padding: 'var(--space-4)' }}>
        {loading ? (
          <div style={{
            display: 'flex',
            alignItems: 'center',
            justifyContent: 'center',
            height: 200,
            color: 'var(--text-tertiary)',
            gap: 'var(--space-2)',
          }}>
            <Loader2 size={20} className="animate-spin" />
            加载中...
          </div>
        ) : paginatedTasks.length === 0 ? (
          <div style={{
            display: 'flex',
            flexDirection: 'column',
            alignItems: 'center',
            justifyContent: 'center',
            height: 200,
            color: 'var(--text-tertiary)',
            fontSize: 'var(--text-caption1)',
          }}>
            <FolderIcon size={32} style={{ opacity: 0.3, marginBottom: 'var(--space-3)' }} />
            {searchQuery ? '没有找到匹配的任务' : '暂无任务'}
          </div>
        ) : (
          <div style={{
            display: 'grid',
            gridTemplateColumns: 'repeat(auto-fill, minmax(280px, 1fr))',
            gap: 'var(--space-4)',
          }}>
            {paginatedTasks.map((task) => (
              <TaskCard
                key={task.id}
                task={task}
                runningAgents={getActiveAgentCount(task.id)}
                onClick={() => handleTaskClick(task)}
              />
            ))}
          </div>
        )}
      </div>

      {/* Pagination */}
      <Pagination
        currentPage={currentPage}
        totalPages={totalPages}
        onPageChange={setCurrentPage}
      />
    </div>
  );
}