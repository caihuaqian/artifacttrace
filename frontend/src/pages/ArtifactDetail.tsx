import { useState, useEffect } from 'react';
import { useParams, useNavigate } from 'react-router-dom';
import { Card, Tabs, Descriptions, Table, Tag, Button, Space, Typography, Spin, Empty, message } from 'antd';
import { ArrowLeftOutlined, FileOutlined, PlayCircleOutlined } from '@ant-design/icons';
import { artifactsGet, artifactsTrace } from '../services/api';
import type { ArtifactRecord, RunRecord } from '../services/api';

const { Title, Text } = Typography;

const ROLE_COLORS: Record<string, string> = {
  input: 'blue',
  intermediate: 'orange',
  output: 'green',
};

export default function ArtifactDetailPage() {
  const { id } = useParams<{ id: string }>();
  const navigate = useNavigate();

  const [loading, setLoading] = useState(true);
  const [artifact, setArtifact] = useState<ArtifactRecord | null>(null);
  const [producedBy, setProducedBy] = useState<RunRecord[]>([]);
  const [usedBy, setUsedBy] = useState<RunRecord[]>([]);

  useEffect(() => {
    if (!id) return;

    setLoading(true);
    Promise.all([
      artifactsGet(id),
      artifactsTrace(id),
    ])
      .then(([artifactData, traceData]) => {
        setArtifact(artifactData);
        setProducedBy(traceData.produced_by);
        setUsedBy(traceData.used_by);
      })
      .catch((err) => {
        console.error('Failed to load artifact:', err);
        message.error('Failed to load artifact');
      })
      .finally(() => setLoading(false));
  }, [id]);

  // Run table columns
  const runColumns = [
    {
      title: 'Run ID',
      dataIndex: 'run_id',
      key: 'run_id',
      ellipsis: true,
      render: (runId: string) => <Text code>{runId}</Text>,
    },
    {
      title: 'Task',
      dataIndex: 'task_id',
      key: 'task_id',
      render: (taskId: string) => <Tag color="geekblue">{taskId}</Tag>,
    },
    {
      title: 'Agent',
      dataIndex: 'agent_id',
      key: 'agent_id',
      render: (agentId: string) => agentId || '-',
    },
    {
      title: 'Status',
      dataIndex: 'status',
      key: 'status',
      render: (status: string) => (
        <Tag color={status === 'completed' ? 'green' : status === 'failed' ? 'red' : 'blue'}>
          {status}
        </Tag>
      ),
    },
    {
      title: 'Started',
      dataIndex: 'started_at',
      key: 'started_at',
      render: (ts: number) => ts ? new Date(ts).toLocaleString() : '-',
    },
  ];

  if (loading) {
    return (
      <div style={{ display: 'flex', justifyContent: 'center', alignItems: 'center', height: '100%' }}>
        <Spin size="large" />
      </div>
    );
  }

  if (!artifact) {
    return (
      <div style={{ padding: '24px' }}>
        <Empty description="Artifact not found" />
        <Button type="link" onClick={() => navigate('/artifacts')}>
          Back to Artifacts
        </Button>
      </div>
    );
  }

  return (
    <div style={{ padding: '16px', height: '100%', overflow: 'auto' }}>
      {/* Header */}
      <Card style={{ marginBottom: '16px' }}>
        <Space orientation="vertical" style={{ width: '100%' }}>
          <Space>
            <Button icon={<ArrowLeftOutlined />} onClick={() => navigate('/artifacts')}>
              Back
            </Button>
          </Space>
          <Space>
            <FileOutlined style={{ fontSize: '24px', color: '#1677ff' }} />
            <Title level={4} style={{ margin: 0 }}>{artifact.name}</Title>
            <Tag color={ROLE_COLORS[artifact.role] || 'default'}>{artifact.role}</Tag>
          </Space>
          <Text type="secondary" code>{artifact.path}</Text>
        </Space>
      </Card>

      {/* Tabs */}
      <Card>
        <Tabs
          defaultActiveKey="metadata"
          items={[
            {
              key: 'metadata',
              label: 'Metadata',
              children: (
                <Descriptions column={2} bordered>
                  <Descriptions.Item label="ID">{artifact.id}</Descriptions.Item>
                  <Descriptions.Item label="Name">{artifact.name}</Descriptions.Item>
                  <Descriptions.Item label="Path">{artifact.path}</Descriptions.Item>
                  <Descriptions.Item label="Extension">{artifact.ext || '-'}</Descriptions.Item>
                  <Descriptions.Item label="Task">
                    {artifact.task_id ? <Tag color="geekblue">{artifact.task_id}</Tag> : '-'}
                  </Descriptions.Item>
                  <Descriptions.Item label="Role">
                    <Tag color={ROLE_COLORS[artifact.role] || 'default'}>{artifact.role}</Tag>
                  </Descriptions.Item>
                  <Descriptions.Item label="Size">
                    {artifact.size ? `${(artifact.size / 1024).toFixed(2)} KB` : '-'}
                  </Descriptions.Item>
                  <Descriptions.Item label="Deleted">
                    {artifact.is_deleted ? 'Yes' : 'No'}
                  </Descriptions.Item>
                  <Descriptions.Item label="Created">
                    {artifact.created_at ? new Date(artifact.created_at).toLocaleString() : '-'}
                  </Descriptions.Item>
                  <Descriptions.Item label="Updated">
                    {artifact.updated_at ? new Date(artifact.updated_at).toLocaleString() : '-'}
                  </Descriptions.Item>
                </Descriptions>
              ),
            },
            {
              key: 'trace',
              label: (
                <span>
                  <PlayCircleOutlined /> Trace
                </span>
              ),
              children: (
                <div>
                  {/* Produced By */}
                  <Title level={5}>Produced By</Title>
                  <Table
                    columns={runColumns}
                    dataSource={producedBy}
                    rowKey="run_id"
                    pagination={false}
                    size="small"
                    style={{ marginBottom: '24px' }}
                    locale={{ emptyText: <Empty description="No runs produced this artifact" image={Empty.PRESENTED_IMAGE_SIMPLE} /> }}
                  />

                  {/* Used By */}
                  <Title level={5}>Used By</Title>
                  <Table
                    columns={runColumns}
                    dataSource={usedBy}
                    rowKey="run_id"
                    pagination={false}
                    size="small"
                    locale={{ emptyText: <Empty description="No runs used this artifact" image={Empty.PRESENTED_IMAGE_SIMPLE} /> }}
                  />
                </div>
              ),
            },
          ]}
        />
      </Card>
    </div>
  );
}