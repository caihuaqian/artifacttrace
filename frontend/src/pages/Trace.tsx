import { useState, useEffect, useCallback } from 'react';
import { useNavigate, useSearchParams } from 'react-router-dom';
import { Layout, Typography, Button, Tag, Empty, Spin, Card, Divider } from 'antd';
import { ArrowLeftOutlined, FileOutlined, UserOutlined, RobotOutlined, ToolOutlined } from '@ant-design/icons';
import { traceGetRelations, traceGetRunRelations, type TraceRelationsResponse, type RunRelationsResponse, type RunRecord } from '../services/api';
import TraceGraph from '../components/TraceGraph';
import { RunProcessViewer } from '../components/RunProcessViewer';

const { Sider, Content } = Layout;
const { Title, Text } = Typography;

export default function TracePage() {
  const navigate = useNavigate();
  const [searchParams] = useSearchParams();
  const dataId = searchParams.get('data_id') || '';
  const taskId = searchParams.get('task_id') || undefined;

  const [loading, setLoading] = useState(false);
  const [data, setData] = useState<TraceRelationsResponse | null>(null);
  const [selectedRun, setSelectedRun] = useState<RunRecord | null>(null);
  const [selectedDataId, setSelectedDataId] = useState<string | null>(null);
  const [runRelations, setRunRelations] = useState<RunRelationsResponse | null>(null);
  const [loadingRunRelations, setLoadingRunRelations] = useState(false);

  // Load trace data for the center data_id
  useEffect(() => {
    if (!dataId) return;

    setLoading(true);
    traceGetRelations(dataId, taskId)
      .then(setData)
      .catch((err) => console.error('Failed to load trace:', err))
      .finally(() => setLoading(false));
  }, [dataId, taskId]);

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
        {/* Run basic info - compact header */}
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

        {/* Run Relations - data produced/used by this run */}
        {loadingRunRelations ? (
          <div style={{ padding: '12px 16px', textAlign: 'center' }}>
            <Spin size="small" />
          </div>
        ) : runRelations ? (
          <div style={{ padding: '12px 16px', borderBottom: '1px solid #f0f0f0', flexShrink: 0 }}>
            {/* Produced data (write/modify) */}
            {runRelations.produced && runRelations.produced.length > 0 && (
              <div style={{ marginBottom: 8 }}>
                <Text type="secondary" style={{ fontSize: 11 }}>Produced ({runRelations.produced.length}):</Text>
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
            {/* Used data (read) */}
            {runRelations.used && runRelations.used.length > 0 && (
              <div>
                <Text type="secondary" style={{ fontSize: 11 }}>Used ({runRelations.used.length}):</Text>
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

        {/* Run Process Viewer - takes remaining space */}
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

    // Find relation info for this data
    const producedRelations = data.produced_by.filter(r => r.data_id === selectedDataId);
    const usedRelations = data.used_by.filter(r => r.data_id === selectedDataId);

    // Get first relation to determine data type
    const firstRelation = producedRelations[0] || usedRelations[0];
    const dataType = firstRelation?.data_type || 'file';
    const isCenterData = selectedDataId === dataId;

    return (
      <div style={{ padding: '16px' }}>
        <Title level={5}>
          {getDataTypeIcon(dataType)}
          <span style={{ marginLeft: 8 }}>Data Details</span>
        </Title>

        <Card size="small" style={{ marginBottom: 12 }}>
          <div style={{ marginBottom: 8 }}>
            <Text type="secondary">Data ID:</Text>
            <br />
            <Text code style={{ wordBreak: 'break-all' }}>{selectedDataId}</Text>
          </div>
          <div style={{ marginBottom: 8 }}>
            <Text type="secondary">Type:</Text>
            <br />
            <Tag>{dataType}</Tag>
          </div>
          {isCenterData && (
            <Tag color="blue">Center (Traced Data)</Tag>
          )}
        </Card>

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

        <Divider />

        {dataType === 'file' && (
          <Button onClick={() => navigate(`/artifacts?search=${encodeURIComponent(selectedDataId)}`)}>
            Search in Artifacts
          </Button>
        )}

        <Button style={{ marginTop: 8 }} onClick={() => setSelectedDataId(null)}>
          Close
        </Button>
      </div>
    );
  };

  // Render empty state for detail panel
  const renderEmptyDetail = () => (
    <div style={{ padding: '16px', textAlign: 'center', color: '#999' }}>
      <Text type="secondary">Click a Run or Data node to view details</Text>
    </div>
  );

  return (
    <Layout style={{ height: '100%', background: '#f5f5f5' }}>
      {/* Header */}
      <div style={{ padding: '12px 16px', background: '#fff', borderBottom: '1px solid #f0f0f0', display: 'flex', alignItems: 'center', gap: '16px' }}>
        <Button icon={<ArrowLeftOutlined />} onClick={() => navigate('/artifacts')}>
          Back to Artifacts
        </Button>
        <div style={{ width: 1, height: 24, background: '#f0f0f0', margin: '0 8px' }} />
        <Text type="secondary">Trace:</Text>
        <Text strong code>{dataId.length > 40 ? dataId.slice(0, 40) + '...' : dataId}</Text>
        {taskId && <Tag color="blue">{taskId}</Tag>}
      </div>

      <Layout>
        {/* Left: Trace Graph Canvas */}
        <Content style={{ overflow: 'hidden' }}>
          {loading ? (
            <div style={{ textAlign: 'center', padding: '48px' }}>
              <Spin size="large" />
            </div>
          ) : !data ? (
            <Empty description="No trace data found" style={{ marginTop: '100px' }} />
          ) : (
            <TraceGraph data={data} onNodeClick={handleNodeClick} />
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
    </Layout>
  );
}