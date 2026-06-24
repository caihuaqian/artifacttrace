//! Persistent Services Settings
//!
//! Manages configured persistent services (scripts, daemons, MCP servers, Chrome)
//! Provides start/stop/restart buttons

import { useState, useEffect } from 'react';
import { useTranslation } from 'react-i18next';
import {
  Button,
  Card,
  Table,
  Tag,
  Space,
  Modal,
  Input,
  message,
  Spin,
  Empty,
  Switch,
  Typography,
} from 'antd';
import {
  PlayCircleOutlined,
  StopOutlined,
  DeleteOutlined,
  ReloadOutlined,
  CodeOutlined,
  GlobalOutlined,
  ChromeOutlined,
  CloudServerOutlined,
} from '@ant-design/icons';
import {
  listPersistentServices,
  startPersistentService,
  stopPersistentService,
  deletePersistentService,
  updatePersistentService,
  type PersistentServiceConfig,
} from '../../services/api';

const { Text } = Typography;

/// Service type icon
function getServiceTypeIcon(type: string) {
  switch (type) {
    case 'mcp_stdio':
      return <CloudServerOutlined />;
    case 'mcp_http':
      return <GlobalOutlined />;
    case 'script':
      return <CodeOutlined />;
    case 'chrome':
      return <ChromeOutlined />;
    case 'daemon':
      return <CloudServerOutlined />;
    default:
      return <CodeOutlined />;
  }
}

/// Service type color
function getServiceTypeColor(type: string) {
  switch (type) {
    case 'mcp_stdio':
      return 'blue';
    case 'mcp_http':
      return 'cyan';
    case 'script':
      return 'green';
    case 'chrome':
      return 'orange';
    case 'daemon':
      return 'purple';
    default:
      return 'default';
  }
}

/// Status color
function getStatusColor(status: string) {
  switch (status) {
    case 'running':
      return 'green';
    case 'stopped':
      return 'default';
    case 'configured':
      return 'blue';
    default:
      return 'default';
  }
}

export default function PersistentServicesSettings() {
  const { t } = useTranslation();
  const [services, setServices] = useState<PersistentServiceConfig[]>([]);
  const [loading, setLoading] = useState(true);
  const [operating, setOperating] = useState<string | null>(null); // service name being operated

  /// Load services
  const loadServices = async () => {
    setLoading(true);
    try {
      const result = await listPersistentServices();
      setServices(result);
    } catch (e) {
      message.error('加载常驻服务失败');
      console.error(e);
    } finally {
      setLoading(false);
    }
  };

  useEffect(() => {
    loadServices();
    // Refresh every 10 seconds
    const interval = setInterval(loadServices, 10000);
    return () => clearInterval(interval);
  }, []);

  /// Start service
  const handleStart = async (name: string) => {
    setOperating(name);
    try {
      await startPersistentService(name);
      message.success(`服务 ${name} 已启动`);
      await loadServices();
    } catch (e) {
      message.error(`启动失败: ${e}`);
    } finally {
      setOperating(null);
    }
  };

  /// Stop service
  const handleStop = async (name: string) => {
    setOperating(name);
    try {
      await stopPersistentService(name);
      message.success(`服务 ${name} 已停止`);
      await loadServices();
    } catch (e) {
      message.error(`停止失败: ${e}`);
    } finally {
      setOperating(null);
    }
  };

  /// Delete service
  const handleDelete = async (name: string) => {
    Modal.confirm({
      title: '删除常驻服务',
      content: `确定要删除服务 "${name}" 吗？`,
      okText: '删除',
      cancelText: '取消',
      onOk: async () => {
        try {
          await deletePersistentService(name);
          message.success(`服务 ${name} 已删除`);
          await loadServices();
        } catch (e) {
          message.error(`删除失败: ${e}`);
        }
      },
    });
  };

  /// Toggle autoStart
  const handleAutoStartChange = async (name: string, autoStart: boolean) => {
    try {
      const service = services.find(s => s.name === name);
      if (!service) return;

      await updatePersistentService(name, { ...service, autoStart });
      message.success(`${name} autoStart 已更新`);
      await loadServices();
    } catch (e) {
      message.error(`更新失败: ${e}`);
    }
  };

  /// Table columns
  const columns = [
    {
      title: '服务名称',
      dataIndex: 'name',
      key: 'name',
      render: (name: string) => <Text strong>{name}</Text>,
    },
    {
      title: '类型',
      dataIndex: 'type',
      key: 'type',
      render: (type: string) => (
        <Tag icon={getServiceTypeIcon(type)} color={getServiceTypeColor(type)}>
          {type}
        </Tag>
      ),
    },
    {
      title: '状态',
      dataIndex: 'status',
      key: 'status',
      render: (status: string) => (
        <Tag color={getStatusColor(status)}>
          {status === 'running' ? '运行中' : status === 'stopped' ? '已停止' : '已配置'}
        </Tag>
      ),
    },
    {
      title: 'PID',
      dataIndex: 'pid',
      key: 'pid',
      render: (pid: number | null) => pid ? <Text>{pid}</Text> : <Text type="secondary">-</Text>,
    },
    {
      title: '随系统启动',
      dataIndex: 'autoStart',
      key: 'autoStart',
      render: (autoStart: boolean, record: PersistentServiceConfig) => (
        <Switch
          checked={autoStart}
          onChange={(checked) => handleAutoStartChange(record.name, checked)}
          size="small"
        />
      ),
    },
    {
      title: '路径/命令',
      dataIndex: 'path',
      key: 'path',
      render: (path: string | null, record: PersistentServiceConfig) => {
        if (record.type === 'script') return <Text type="secondary">{path}</Text>;
        if (record.command) return <Text type="secondary">{record.command}</Text>;
        if (record.url) return <Text type="secondary">{record.url}</Text>;
        if (record.port) return <Text type="secondary">port: {record.port}</Text>;
        return <Text type="secondary">-</Text>;
      },
    },
    {
      title: '操作',
      key: 'actions',
      render: (_: unknown, record: PersistentServiceConfig) => {
        const isOperating = operating === record.name;
        const isRunning = record.status === 'running';

        return (
          <Space>
            {!isRunning && (
              <Button
                type="primary"
                icon={<PlayCircleOutlined />}
                onClick={() => handleStart(record.name)}
                loading={isOperating}
                size="small"
              >
                启动
              </Button>
            )}
            {isRunning && (
              <Button
                icon={<StopOutlined />}
                onClick={() => handleStop(record.name)}
                loading={isOperating}
                size="small"
              >
                停止
              </Button>
            )}
            <Button
              icon={<DeleteOutlined />}
              onClick={() => handleDelete(record.name)}
              danger
              size="small"
            />
          </Space>
        );
      },
    },
  ];

  if (loading) {
    return (
      <div style={{ padding: 24, textAlign: 'center' }}>
        <Spin />
      </div>
    );
  }

  return (
    <div style={{ padding: 24 }}>
      <Card
        title="常驻服务管理"
        extra={
          <Button icon={<ReloadOutlined />} onClick={loadServices}>
            刷新
          </Button>
        }
      >
        {services.length === 0 ? (
          <Empty description="暂无常驻服务配置" />
        ) : (
          <Table
            dataSource={services}
            columns={columns}
            rowKey="name"
            pagination={false}
            size="small"
          />
        )}
      </Card>
      <div style={{ marginTop: 16, color: 'var(--text-secondary)', fontSize: 'var(--text-footnote)' }}>
        提示: 在任务文件树中右键 .sh 文件可添加为常驻服务
      </div>
    </div>
  );
}