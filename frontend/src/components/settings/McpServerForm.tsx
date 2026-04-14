//! MCP Server Form Component
//!
//! Display and edit MCP servers

import { useState } from 'react';
import { useTranslation } from 'react-i18next';
import {
  Collapse,
  Button,
  Space,
  Tag,
  Modal,
  Form,
  Input,
  Select,
  Switch,
  message,
  Tooltip,
} from 'antd';
import { EditOutlined, DeleteOutlined, PlusOutlined, ReloadOutlined } from '@ant-design/icons';
import type { McpServerConfig, McpTransportConfig } from '../../types/settings';

interface Props {
  servers: McpServerConfig[];
  onSave: (servers: McpServerConfig[]) => Promise<boolean>;
}

// Restart MCP server (stdio only)
async function restartMcpServer(serverName: string): Promise<{ success: boolean; toolsCount?: number; error?: string }> {
  const response = await fetch(`/api/mcp/${serverName}/restart`, {
    method: 'POST',
  });
  return response.json();
}

export default function McpServerForm({ servers, onSave }: Props) {
  const { t } = useTranslation();
  const [isModalOpen, setIsModalOpen] = useState(false);
  const [editingIndex, setEditingIndex] = useState<number | null>(null);
  const [form] = Form.useForm();
  const [transportType, setTransportType] = useState<'http' | 'stdio'>('stdio');
  const [restartingServers, setRestartingServers] = useState<Set<string>>(new Set());

  // Handle restart server (stdio only)
  const handleRestartServer = async (server: McpServerConfig) => {
    if (server.transport.type !== 'stdio') return;

    setRestartingServers(prev => new Set(prev).add(server.name));

    try {
      const result = await restartMcpServer(server.name);
      if (result.success) {
        message.success(t('editor.mcpRestartSuccess', { count: result.toolsCount }));
      } else {
        message.error(result.error || t('editor.mcpRestartFailed'));
      }
    } catch (e) {
      message.error(`${t('editor.mcpRestartFailed')}: ${e}`);
    } finally {
      setRestartingServers(prev => {
        const next = new Set(prev);
        next.delete(server.name);
        return next;
      });
    }
  };

  // Handle add server
  const handleAddServer = () => {
    setEditingIndex(null);
    form.resetFields();
    form.setFieldsValue({ enabled: true, transportType: 'stdio' });
    setTransportType('stdio');
    setIsModalOpen(true);
  };

  // Handle edit server
  const handleEditServer = (index: number) => {
    const server = servers[index];
    if (server) {
      form.setFieldsValue({
        name: server.name,
        enabled: server.enabled,
        transportType: server.transport.type,
        url: server.transport.type === 'http' ? server.transport.url : '',
        command: server.transport.type === 'stdio' ? server.transport.command : '',
        args: server.transport.type === 'stdio' ? server.transport.args?.join(', ') : '',
        env: server.transport.type === 'stdio'
          ? Object.entries(server.transport.env || {})
              .map(([k, v]) => `${k}=${v}`)
              .join('\n')
          : '',
      });
      setTransportType(server.transport.type);
      setEditingIndex(index);
      setIsModalOpen(true);
    }
  };

  // Handle delete server
  const handleDeleteServer = (index: number) => {
    Modal.confirm({
      title: 'Delete MCP Server',
      content: `Are you sure you want to delete "${servers[index]?.name}"?`,
      onOk: async () => {
        const newServers = servers.filter((_, i) => i !== index);
        const success = await onSave(newServers);
        if (success) {
          message.success('Server deleted');
        }
      },
    });
  };

  // Handle save server
  const handleSaveServer = async () => {
    const values = await form.validateFields();

    let transport: McpTransportConfig;
    if (values.transportType === 'http') {
      transport = { type: 'http', url: values.url };
    } else {
      const env: Record<string, string> = {};
      if (values.env) {
        values.env.split('\n').forEach((line: string) => {
          const [key, ...rest] = line.split('=');
          if (key && rest.length > 0) {
            env[key.trim()] = rest.join('=').trim();
          }
        });
      }
      transport = {
        type: 'stdio',
        command: values.command,
        args: values.args ? values.args.split(',').map((s: string) => s.trim()).filter(Boolean) : [],
        env,
      };
    }

    const server: McpServerConfig = {
      name: values.name,
      transport,
      enabled: values.enabled ?? true,
    };

    let newServers: McpServerConfig[];
    if (editingIndex !== null) {
      newServers = servers.map((s, i) => (i === editingIndex ? server : s));
    } else {
      newServers = [...servers, server];
    }

    const success = await onSave(newServers);
    if (success) {
      message.success(editingIndex !== null ? 'Server updated' : 'Server added');
      setIsModalOpen(false);
    }
  };

  // Get server status indicator
  const getStatusIndicator = (server: McpServerConfig) => {
    if (!server.enabled) {
      return <Tag color="default">Disabled</Tag>;
    }
    // TODO: Check actual connection status
    return <Tag color="green">Enabled</Tag>;
  };

  // Get transport summary
  const getTransportSummary = (transport: McpTransportConfig) => {
    if (transport.type === 'http') {
      return transport.url;
    }
    return `${transport.command} ${transport.args?.slice(0, 2).join(' ')}${transport.args && transport.args.length > 2 ? '...' : ''}`;
  };

  if (servers.length === 0) {
    return (
      <div style={{ textAlign: 'center', padding: '24px' }}>
        <p style={{ color: '#999', marginBottom: '16px' }}>
          No MCP servers configured.
        </p>
        <Button type="primary" icon={<PlusOutlined />} onClick={handleAddServer}>
          Add Server
        </Button>

        <Modal
          title="Add MCP Server"
          open={isModalOpen}
          onOk={handleSaveServer}
          onCancel={() => setIsModalOpen(false)}
          width={600}
        >
          <ServerFormFields form={form} transportType={transportType} setTransportType={setTransportType} />
        </Modal>
      </div>
    );
  }

  return (
    <>
      <div style={{ marginBottom: '12px' }}>
        <Button type="primary" icon={<PlusOutlined />} onClick={handleAddServer}>
          Add Server
        </Button>
      </div>

      <Collapse
        accordion
        items={servers.map((server, index) => ({
          key: index.toString(),
          label: (
            <div style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'center' }}>
              <span>
                <strong>{server.name}</strong>
                {getStatusIndicator(server)}
                <Tag>{server.transport.type.toUpperCase()}</Tag>
              </span>
              <Space onClick={(e) => e.stopPropagation()}>
                {server.transport.type === 'stdio' && (
                  <Tooltip title={t('editor.restartChildProcess')}>
                    <Button
                      type="text"
                      size="small"
                      icon={<ReloadOutlined />}
                      loading={restartingServers.has(server.name)}
                      onClick={() => handleRestartServer(server)}
                    />
                  </Tooltip>
                )}
                <Button
                  type="text"
                  size="small"
                  icon={<EditOutlined />}
                  onClick={() => handleEditServer(index)}
                />
                <Button
                  type="text"
                  size="small"
                  danger
                  icon={<DeleteOutlined />}
                  onClick={() => handleDeleteServer(index)}
                />
              </Space>
            </div>
          ),
          children: (
            <div>
              <div style={{ marginBottom: '8px' }}>
                <strong>Transport:</strong> {server.transport.type}
              </div>
              <div style={{ marginBottom: '8px', wordBreak: 'break-all' }}>
                <strong>Command/URL:</strong> {getTransportSummary(server.transport)}
              </div>
            </div>
          ),
        }))}
      />

      {/* Server Edit Modal */}
      <Modal
        title={editingIndex !== null ? 'Edit MCP Server' : 'Add MCP Server'}
        open={isModalOpen}
        onOk={handleSaveServer}
        onCancel={() => {
          setIsModalOpen(false);
          setEditingIndex(null);
        }}
        width={600}
      >
        <ServerFormFields form={form} transportType={transportType} setTransportType={setTransportType} />
      </Modal>
    </>
  );
}

// Separate component for form fields to avoid duplication
function ServerFormFields({
  form,
  transportType,
  setTransportType,
}: {
  form: any;
  transportType: 'http' | 'stdio';
  setTransportType: (t: 'http' | 'stdio') => void;
}) {
  return (
    <Form form={form} layout="vertical">
      <Form.Item label="Server Name" name="name" rules={[{ required: true }]}>
        <Input placeholder="e.g., filesystem, notion" />
      </Form.Item>

      <Form.Item label="Enabled" name="enabled" valuePropName="checked">
        <Switch />
      </Form.Item>

      <Form.Item label="Transport Type" name="transportType" rules={[{ required: true }]}>
        <Select
          options={[
            { value: 'stdio', label: 'Stdio (Local Process)' },
            { value: 'http', label: 'HTTP (Remote Server)' },
          ]}
          onChange={(value) => setTransportType(value)}
        />
      </Form.Item>

      {transportType === 'http' ? (
        <Form.Item label="URL" name="url" rules={[{ required: true }]}>
          <Input placeholder="https://mcp.example.com" />
        </Form.Item>
      ) : (
        <>
          <Form.Item label="Command" name="command" rules={[{ required: true }]}>
            <Input placeholder="npx" />
          </Form.Item>
          <Form.Item
            label="Arguments"
            name="args"
            extra="Comma-separated arguments"
          >
            <Input placeholder="-y, @modelcontextprotocol/server-filesystem, /path" />
          </Form.Item>
          <Form.Item
            label="Environment Variables"
            name="env"
            extra="One per line: KEY=value"
          >
            <Input.TextArea rows={3} placeholder="NODE_OPTIONS=--max-old-space-size=4096" />
          </Form.Item>
        </>
      )}
    </Form>
  );
}