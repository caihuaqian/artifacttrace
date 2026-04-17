//! Artifact Trace 抽屉组件
//!
//! 以侧边抽屉形式展示 Artifact 的形成历程
//! 复用 /trace 页面的 LayeredTraceGraph

import { useState, useEffect, useCallback } from 'react';
import { useTranslation } from 'react-i18next';
import { Layout, Typography, Tag, Empty, Spin, Divider, Segmented } from 'antd';
import { ArrowLeftOutlined, FileOutlined, UserOutlined, RobotOutlined, ToolOutlined, ClockCircleOutlined, LeftOutlined, RightOutlined, ApartmentOutlined, ShareAltOutlined } from '@ant-design/icons';
import { traceGetRelations, traceGetRunRelations, type TraceRelationsResponse, type RunRelationsResponse, type RunRecord } from '../services/api';
import LayeredTraceGraph from '../components/LayeredTraceGraph';
import BipartiteTraceGraph from '../components/BipartiteTraceGraph';
import { RunProcessViewer } from '../components/RunProcessViewer';
import { X, GitBranch, Loader2 } from './Icons';

const { Sider, Content } = Layout;
const { Title, Text } = Typography;

type ViewMode = 'bipartite' | 'layered';

interface ArtifactTraceDrawerProps {
  /// 是否显示
  visible: boolean;
  /// 关闭回调
  onClose: () => void;
  /// Task ID
  taskId: string;
  /// Artifact 文件路径
  artifactPath: string;
}

export function ArtifactTraceDrawer({ visible, onClose, taskId, artifactPath }: ArtifactTraceDrawerProps) {
  const { t } = useTranslation();
  const [loading, setLoading] = useState(false);
  const [data, setData] = useState<TraceRelationsResponse | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [selectedRun, setSelectedRun] = useState<RunRecord | null>(null);
  const [selectedDataId, setSelectedDataId] = useState<string | null>(null);
  const [runRelations, setRunRelations] = useState<RunRelationsResponse | null>(null);
  const [loadingRunRelations, setLoadingRunRelations] = useState(false);
  const [viewMode, setViewMode] = useState<ViewMode>('layered');

  // Load trace data
  useEffect(() => {
    if (!visible || !artifactPath) return;

    setLoading(true);
    setError(null);
    setData(null);
    setSelectedRun(null);
    setSelectedDataId(null);

    // Use file path as data_id
    traceGetRelations(artifactPath, taskId)
      .then(setData)
      .catch((e) => {
        console.error('Failed to load trace:', e);
        setError(t('trace.loadTraceFailed'));
      })
      .finally(() => {
        setLoading(false);
      });
  }, [visible, artifactPath, taskId, t]);

  // Load run relations when a run is selected
  useEffect(() => {
    if (!selectedRun) {
      setRunRelations(null);
      return;
    }

    setLoadingRunRelations(true);
    traceGetRunRelations(selectedRun.run_id)
      .then(setRunRelations)
      .catch((err) => console.error('Failed to load run relations:', err))
      .finally(() => setLoadingRunRelations(false));
  }, [selectedRun]);

  // Handle node click in graph
  const handleNodeClick = useCallback((type: 'run' | 'data', record: RunRecord | null, clickedDataId?: string) => {
    if (type === 'run' && record) {
      setSelectedRun(record);
      setSelectedDataId(null);
    } else if (type === 'data' && clickedDataId) {
      setSelectedDataId(clickedDataId);
      setSelectedRun(null);
    }
  }, []);

  // Get data type icon
  const getDataTypeIcon = (dataType: string) => {
    switch (dataType) {
      case 'user_input': return <UserOutlined style={{ color: '#faad14' }} />;
      case 'model_output': return <RobotOutlined style={{ color: '#722ed1' }} />;
      case 'tool_output': return <ToolOutlined style={{ color: '#13c2c2' }} />;
      default: return <FileOutlined style={{ color: '#52c41a' }} />;
    }
  };

  // Render Run detail panel
  const renderRunDetail = () => {
    if (!selectedRun) return null;

    return (
      <div style={{ display: 'flex', flexDirection: 'column', height: '100%' }}>
        {/* Run basic info */}
        <div style={{ padding: '12px 16px', borderBottom: '1px solid #f0f0f0', flexShrink: 0 }}>
          <div style={{ display: 'flex', alignItems: 'center', gap: 8, marginBottom: 8 }}>
            <Tag color={selectedRun.status === 'completed' ? 'green' : selectedRun.status === 'failed' ? 'red' : 'orange'}>
              {selectedRun.status}
            </Tag>
            <Text type="secondary" style={{ fontSize: 11 }}>
              {selectedRun.agent_id || 'Unknown Agent'}
            </Text>
          </div>
          <Text code style={{ fontSize: 10 }}>{selectedRun.run_id}</Text>
          <div style={{ marginTop: 4 }}>
            <Text type="secondary" style={{ fontSize: 11 }}>
              {selectedRun.started_at ? new Date(selectedRun.started_at).toLocaleString() : '-'}
            </Text>
          </div>
        </div>

        {/* Run Relations */}
        {loadingRunRelations ? (
          <div style={{ padding: '12px 16px', textAlign: 'center' }}>
            <Spin size="small" />
          </div>
        ) : runRelations ? (
          <div style={{ padding: '12px 16px', borderBottom: '1px solid #f0f0f0', flexShrink: 0 }}>
            {/* Produced data */}
            {runRelations.produced && runRelations.produced.length > 0 && (
              <div style={{ marginBottom: 8 }}>
                <Text type="secondary" style={{ fontSize: 11 }}>{t('trace.produced')} ({runRelations.produced.length}):</Text>
                <div style={{ marginTop: 4, display: 'flex', flexWrap: 'wrap', gap: 4 }}>
                  {runRelations.produced.map((r, i) => (
                    <Tag
                      key={i}
                      color="green"
                      style={{ fontSize: 9, marginBottom: 2, cursor: 'pointer' }}
                      onClick={() => handleNodeClick('data', null, r.data_id)}
                    >
                      {getDataTypeIcon(r.data_type)} {r.data_id?.slice(0, 20)}...
                    </Tag>
                  ))}
                </div>
              </div>
            )}
            {/* Used data */}
            {runRelations.used && runRelations.used.length > 0 && (
              <div>
                <Text type="secondary" style={{ fontSize: 11 }}>{t('trace.used')} ({runRelations.used.length}):</Text>
                <div style={{ marginTop: 4, display: 'flex', flexWrap: 'wrap', gap: 4 }}>
                  {runRelations.used.map((r, i) => (
                    <Tag
                      key={i}
                      color="blue"
                      style={{ fontSize: 9, marginBottom: 2, cursor: 'pointer' }}
                      onClick={() => handleNodeClick('data', null, r.data_id)}
                    >
                      {getDataTypeIcon(r.data_type)} {r.data_id?.slice(0, 20)}...
                    </Tag>
                  ))}
                </div>
              </div>
            )}
          </div>
        ) : null}

        {/* History Context */}
        {runRelations?.history_context && (() => {
          const ctx = runRelations.history_context;
          return (
          <div style={{ padding: '12px 16px', borderBottom: '1px solid #f0f0f0', flexShrink: 0, background: '#fafafa' }}>
            <div style={{ display: 'flex', alignItems: 'center', gap: 4, marginBottom: 8 }}>
              <ClockCircleOutlined style={{ color: '#999', fontSize: 12 }} />
              <Text type="secondary" style={{ fontSize: 11 }}>
                History Context ({ctx.position}/{ctx.total_runs})
              </Text>
            </div>

            {/* Predecessor Run */}
            {ctx.predecessor && (
              <div style={{ marginBottom: 8 }}>
                <Text type="secondary" style={{ fontSize: 10 }}>
                  <LeftOutlined style={{ fontSize: 10 }} /> Predecessor:
                </Text>
                <Tag
                  color="default"
                  style={{ fontSize: 9, marginLeft: 4, cursor: 'pointer' }}
                  onClick={() => handleNodeClick('run', ctx.predecessor!)}
                >
                  {ctx.predecessor.run_id.slice(0, 15)}...
                </Tag>
              </div>
            )}

            {/* Successor Runs */}
            {ctx.successors.length > 0 && (
              <div>
                <Text type="secondary" style={{ fontSize: 10 }}>
                  <RightOutlined style={{ fontSize: 10 }} /> Successors ({ctx.successors.length}):
                </Text>
                <div style={{ marginTop: 4, display: 'flex', flexWrap: 'wrap', gap: 4 }}>
                  {ctx.successors.slice(0, 5).map((s, i) => (
                    <Tag
                      key={i}
                      color="default"
                      style={{ fontSize: 9, cursor: 'pointer' }}
                      onClick={() => handleNodeClick('run', s)}
                    >
                      {s.run_id.slice(0, 15)}...
                    </Tag>
                  ))}
                  {ctx.successors.length > 5 && (
                    <Text type="secondary" style={{ fontSize: 9 }}>
                      +{ctx.successors.length - 5} more
                    </Text>
                  )}
                </div>
              </div>
            )}
          </div>
          );
        })()}

        {/* Run Process Viewer */}
        <div style={{ flex: 1, minHeight: 0 }}>
          <RunProcessViewer
            run={{
              runId: selectedRun.run_id,
              agentId: selectedRun.agent_id,
              agentName: selectedRun.agent_id,
              status: selectedRun.status as 'running' | 'completed' | 'failed',
              startedAt: selectedRun.started_at,
              completedAt: selectedRun.finished_at,
              messages: [],
            }}
            taskId={selectedRun.task_id}
          />
        </div>
      </div>
    );
  };

  // Render Data detail panel
  const renderDataDetail = () => {
    if (!selectedDataId || !data) return null;

    const producedRelations = data.produced_by.filter(r => r.data_id === selectedDataId);
    const usedRelations = data.used_by.filter(r => r.data_id === selectedDataId);
    const firstRelation = producedRelations[0] || usedRelations[0];
    const dataType = firstRelation?.data_type || 'file';
    const isCenterData = selectedDataId === artifactPath;

    return (
      <div style={{ padding: '16px' }}>
        <Title level={5}>
          {getDataTypeIcon(dataType)}
          <span style={{ marginLeft: 8 }}>Data Details</span>
        </Title>

        <div style={{ marginBottom: 8 }}>
          <Text type="secondary">Data ID:</Text>
          <br />
          <Text code style={{ wordBreak: 'break-all', fontSize: 10 }}>{selectedDataId}</Text>
        </div>
        <div style={{ marginBottom: 8 }}>
          <Text type="secondary">Type:</Text>
          <br />
          <Tag>{dataType}</Tag>
        </div>
        {isCenterData && (
          <Tag color="blue">Center (Traced Data)</Tag>
        )}

        <Divider />

        <Title level={5}>Produced By</Title>
        {producedRelations.length > 0 ? (
          producedRelations.map((r, i) => {
            const run = data.runs.find(run => run.run_id === r.run_id);
            return (
              <Tag
                key={i}
                color="orange"
                style={{ fontSize: 10, marginBottom: 4, cursor: 'pointer' }}
                onClick={() => run && handleNodeClick('run', run)}
              >
                {run?.run_id?.slice(0, 15) || r.run_id.slice(0, 15)}...
              </Tag>
            );
          })
        ) : (
          <Text type="secondary">-</Text>
        )}

        <Title level={5} style={{ marginTop: 12 }}>Used By</Title>
        {usedRelations.length > 0 ? (
          usedRelations.map((r, i) => {
            const run = data.runs.find(run => run.run_id === r.run_id);
            return (
              <Tag
                key={i}
                color="blue"
                style={{ fontSize: 10, marginBottom: 4, cursor: 'pointer' }}
                onClick={() => run && handleNodeClick('run', run)}
              >
                {run?.run_id?.slice(0, 15) || r.run_id.slice(0, 15)}...
              </Tag>
            );
          })
        ) : (
          <Text type="secondary">-</Text>
        )}
      </div>
    );
  };

  // Render empty state
  const renderEmptyDetail = () => (
    <div style={{ padding: '16px', textAlign: 'center', color: '#999' }}>
      <Text type="secondary">{t('trace.clickNode')}</Text>
    </div>
  );

  if (!visible) return null;

  const fileName = artifactPath.split('/').pop() || artifactPath;

  return (
    <>
      {/* Backdrop */}
      <div
        onClick={onClose}
        style={{
          position: 'fixed',
          top: 0,
          left: 0,
          right: 0,
          bottom: 0,
          background: 'rgba(0, 0, 0, 0.3)',
          zIndex: 1000,
        }}
      />

      {/* Drawer - full screen overlay with trace content */}
      <div
        style={{
          position: 'fixed',
          top: 0,
          right: 0,
          bottom: 0,
          width: '100%',
          maxWidth: '100vw',
          background: 'var(--bg)',
          boxShadow: '-2px 0 8px rgba(0, 0, 0, 0.15)',
          zIndex: 1001,
          display: 'flex',
          flexDirection: 'column',
          overflow: 'hidden',
        }}
      >
        {/* Header */}
        <div
          style={{
            padding: '12px 16px',
            borderBottom: '1px solid var(--separator)',
            display: 'flex',
            alignItems: 'center',
            justifyContent: 'space-between',
            flexShrink: 0,
          }}
        >
          <div style={{ display: 'flex', alignItems: 'center', gap: '12px' }}>
            <button
              onClick={onClose}
              style={{
                padding: 'var(--space-1)',
                border: 'none',
                background: 'transparent',
                cursor: 'pointer',
                color: 'var(--text-secondary)',
                display: 'flex',
                alignItems: 'center',
                gap: 'var(--space-2)',
              }}
            >
              <ArrowLeftOutlined />
              <span>{t('trace.back')}</span>
            </button>
            <div style={{ width: 1, height: 24, background: '#f0f0f0' }} />
            <GitBranch size={18} style={{ color: 'var(--system-purple)' }} />
            <Text type="secondary">{t('trace.title')}:</Text>
            <Text strong style={{ fontSize: 12 }}>
              {fileName.length > 30 ? fileName.slice(0, 30) + '...' : fileName}
            </Text>
            {taskId && <Tag color="blue" style={{ fontSize: 10 }}>{taskId}</Tag>}
          </div>

          {/* View mode switcher */}
          <Segmented
            value={viewMode}
            onChange={(value) => setViewMode(value as ViewMode)}
            size="small"
            options={[
              { label: t('trace.viewBipartite'), value: 'bipartite', icon: <ApartmentOutlined /> },
              { label: t('trace.viewLayered'), value: 'layered', icon: <ShareAltOutlined /> },
            ]}
          />

          <button
            onClick={onClose}
            style={{
              padding: 'var(--space-1)',
              border: 'none',
              background: 'transparent',
              cursor: 'pointer',
              color: 'var(--text-secondary)',
            }}
          >
            <X size={18} />
          </button>
        </div>

        {/* Content */}
        <Layout style={{ height: 'calc(100% - 48px)', background: '#f5f5f5' }}>
          {/* Left: Trace Graph */}
          <Content style={{ overflow: 'hidden' }}>
            {loading ? (
              <div style={{ display: 'flex', alignItems: 'center', justifyContent: 'center', height: '100%', gap: 'var(--space-2)', color: 'var(--text-tertiary)' }}>
                <Loader2 size={16} className="animate-spin" />
                <span>{t('common.loading')}</span>
              </div>
            ) : error ? (
              <div style={{ display: 'flex', alignItems: 'center', justifyContent: 'center', height: '100%', color: 'var(--system-red)' }}>
                {error}
              </div>
            ) : data ? (
              viewMode === 'bipartite' ? (
                <BipartiteTraceGraph data={data} onNodeClick={handleNodeClick} />
              ) : (
                <LayeredTraceGraph data={data} onNodeClick={handleNodeClick} />
              )
            ) : (
              <Empty description={t('trace.noData')} style={{ marginTop: '100px' }} />
            )}
          </Content>

          {/* Right: Detail Panel */}
          <Sider width={400} theme="light" style={{ borderLeft: '1px solid #f0f0f0', overflow: 'auto' }}>
            {loading ? (
              <div style={{ padding: '24px', textAlign: 'center' }}>
                <Spin />
              </div>
            ) : selectedRun ? (
              renderRunDetail()
            ) : selectedDataId ? (
              renderDataDetail()
            ) : (
              renderEmptyDetail()
            )}
          </Sider>
        </Layout>
      </div>
    </>
  );
}