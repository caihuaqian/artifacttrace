//! Workspace Settings Tab
//!
//! Manage settings.json configuration
//! Includes Chrome/Chromium browser management

import { useEffect, useCallback, useState } from 'react';
import {
  Card,
  Form,
  Input,
  InputNumber,
  Select,
  Button,
  Divider,
  Space,
  Spin,
  Alert,
  App,
  Table,
  Tag,
  Typography,
  Tooltip,
} from 'antd';
import {
  SaveOutlined,
  PlusOutlined,
  ReloadOutlined,
  PlayCircleOutlined,
  StopOutlined,
  CheckCircleOutlined,
  ExclamationCircleOutlined,
  CopyOutlined,
} from '@ant-design/icons';
import { useSettingsStore } from '../../store/settingsStore';
import { useChromeStore } from '../../store/chromeStore';
import ModelProviderForm from './ModelProviderForm';
import McpServerForm from './McpServerForm';
import { toolsList } from '../../services/api';
import type { ToolInfo } from '../../services/api';

const { Text } = Typography;

// ==================== Chrome Management Component ====================

function ChromeManagement() {
  const { message } = App.useApp();
  const {
    chromePath,
    alternativePaths,
    isChromeRunning,
    chromePort,
    chromePid,
    chromeVersion,
    playwrightStatus,
    isLoading,
    isStarting,
    isStopping,
    error,
    detectChrome,
    setChromePath,
    startChrome,
    stopChrome,
    checkChromeStatus,
    checkPlaywrightStatus,
    clearError,
  } = useChromeStore();

  const [port, setPort] = useState(9223);

  // 检测 Chrome 和 Playwright 状态
  useEffect(() => {
    detectChrome();
    checkChromeStatus();
    checkPlaywrightStatus();
  }, []);

  // 定时检查 Chrome 状态 (每 5 秒)
  useEffect(() => {
    const interval = setInterval(checkChromeStatus, 5000);
    return () => clearInterval(interval);
  }, [checkChromeStatus]);

  // 复制 MCP 命令
  const copyMcpCommand = () => {
    const cmd = `npx @playwright/mcp@latest --cdp-endpoint http://127.0.0.1:${port}`;
    navigator.clipboard.writeText(cmd);
    message.success('已复制到剪贴板');
  };

  // 复制安装命令
  const copyInstallCommand = () => {
    const cmd = 'npx playwright install';
    navigator.clipboard.writeText(cmd);
    message.success('已复制到剪贴板');
  };

  return (
    <>
      {/* Chrome Browser Management */}
      <Card
        title="Chrome 浏览器管理"
        style={{ marginBottom: '16px' }}
        extra={
          <Button
            icon={<ReloadOutlined />}
            onClick={() => {
              detectChrome();
              checkChromeStatus();
              checkPlaywrightStatus();
            }}
            loading={isLoading}
          >
            刷新
          </Button>
        }
      >
        {error && (
          <Alert
            type="error"
            showIcon
            message={error}
            closable
            onClose={clearError}
            style={{ marginBottom: '16px' }}
          />
        )}

        {/* Chrome Path */}
        <div style={{ marginBottom: '16px' }}>
          <label style={{ display: 'block', marginBottom: '8px', fontWeight: 500 }}>
            Chrome 可执行路径
          </label>
          <Space.Compact style={{ width: '100%' }}>
            <Input
              value={chromePath || ''}
              placeholder="自动检测或手动输入路径..."
              onChange={(e) => setChromePath(e.target.value)}
            />
            <Button onClick={detectChrome} loading={isLoading}>
              检测
            </Button>
          </Space.Compact>
          {alternativePaths.length > 0 && !chromePath && (
            <div style={{ marginTop: '8px' }}>
              <Text type="secondary">可选路径：</Text>
              {alternativePaths.map((path, i) => (
                <div key={i}>
                  <Button
                    type="link"
                    size="small"
                    onClick={() => setChromePath(path)}
                  >
                    {path}
                  </Button>
                </div>
              ))}
            </div>
          )}
        </div>

        {/* Debug Port */}
        <div style={{ marginBottom: '16px' }}>
          <label style={{ display: 'block', marginBottom: '8px', fontWeight: 500 }}>
            调试端口
          </label>
          <InputNumber
            value={port}
            onChange={(v) => setPort(v || 9223)}
            min={1024}
            max={65535}
            style={{ width: 200 }}
          />
        </div>

        {/* Status & Controls */}
        <div style={{ marginBottom: '16px' }}>
          <Space>
            {isChromeRunning ? (
              <>
                <Tag color="success" icon={<CheckCircleOutlined />}>
                  运行中 (PID: {chromePid}, 端口: {chromePort})
                </Tag>
                {chromeVersion && <Text type="secondary">{chromeVersion}</Text>}
                <Button
                  danger
                  icon={<StopOutlined />}
                  onClick={() => stopChrome()}
                  loading={isStopping}
                >
                  停止
                </Button>
              </>
            ) : (
              <>
                <Tag color="default" icon={<ExclamationCircleOutlined />}>
                  未运行
                </Tag>
                <Tooltip title={!chromePath ? '请先设置 Chrome 路径' : ''}>
                  <Button
                    type="primary"
                    icon={<PlayCircleOutlined />}
                    onClick={() => startChrome(port)}
                    loading={isStarting}
                    disabled={!chromePath}
                  >
                    启动 Chrome
                  </Button>
                </Tooltip>
              </>
            )}
          </Space>
        </div>

        {/* User Data Dir Info */}
        <Alert
          type="info"
          showIcon
          message={
            <span>
              用户数据目录: <Text code>{'{workspace}/browser/chrome-user-data'}</Text>
            </span>
          }
        />
      </Card>

      {/* Playwright Status */}
      <Card title="Playwright 依赖" style={{ marginBottom: '16px' }}>
        {playwrightStatus.installed ? (
          <>
            <Space style={{ marginBottom: '12px' }}>
              <Tag color="success" icon={<CheckCircleOutlined />}>
                已安装
              </Tag>
              {playwrightStatus.version && (
                <Text type="secondary">{playwrightStatus.version}</Text>
              )}
            </Space>

            {/* MCP Command */}
            <div style={{ marginTop: '12px' }}>
              <label style={{ display: 'block', marginBottom: '8px', fontWeight: 500 }}>
                MCP 连接命令
              </label>
              <Input.Group compact>
                <Input
                  style={{ width: 'calc(100% - 60px)' }}
                  value={`npx @playwright/mcp@latest --cdp-endpoint http://127.0.0.1:${port}`}
                  readOnly
                />
                <Tooltip title="复制">
                  <Button icon={<CopyOutlined />} onClick={copyMcpCommand} />
                </Tooltip>
              </Input.Group>
            </div>
          </>
        ) : (
          <>
            <Space style={{ marginBottom: '12px' }}>
              <Tag color="warning" icon={<ExclamationCircleOutlined />}>
                未安装
              </Tag>
              <Text type="secondary">
                请运行以下命令安装 Playwright：
              </Text>
            </Space>

            <Input.Group compact>
              <Input
                style={{ width: 'calc(100% - 60px)' }}
                value="npx playwright install"
                readOnly
              />
              <Tooltip title="复制">
                <Button icon={<CopyOutlined />} onClick={copyInstallCommand} />
              </Tooltip>
            </Input.Group>

            <Alert
              type="info"
              showIcon
              style={{ marginTop: '12px' }}
              message="在终端中运行上述命令以安装 Playwright 及其浏览器。"
            />
          </>
        )}
      </Card>
    </>
  );
}

export default function WorkspaceSettings() {
  const { message } = App.useApp();
  const {
    settings,
    isLoading,
    isSaving,
    error,
    loadSettings,
    updateSettings,
    clearError,
  } = useSettingsStore();

  const [form] = Form.useForm();

  // MCP Tools testing state
  const [mcpToolsLoading, setMcpToolsLoading] = useState(false);
  const [mcpTools, setMcpTools] = useState<ToolInfo[]>([]);
  const [mcpToolsError, setMcpToolsError] = useState<string | null>(null);

  // Load settings on mount
  useEffect(() => {
    loadSettings();
  }, [loadSettings]);

  // Update form when settings loaded
  useEffect(() => {
    if (settings) {
      form.setFieldsValue({
        host: settings.api.host,
        port: settings.api.port,
        defaultModel: settings.defaultModel,
        textTrunc: settings.trace?.textTrunc || 200000,
        toolTrunc: settings.trace?.toolTrunc || 100000,
        compactKeepRecent: settings.compactKeepRecent || 5,
        maxAgentDepth: settings.maxAgentDepth || 4,
        maxCallagentPerRun: settings.maxCallagentPerRun || 4,
        runTimeoutSeconds: settings.runTimeoutSeconds || 600,
      });
    }
  }, [settings, form]);

  // Handle save
  const handleSave = useCallback(async (values: any) => {
    const success = await updateSettings({
      api: {
        host: values.host,
        port: values.port,
      },
      defaultModel: values.defaultModel,
      trace: {
        textTrunc: values.textTrunc,
        toolTrunc: values.toolTrunc,
      },
      compactKeepRecent: values.compactKeepRecent,
      maxAgentDepth: values.maxAgentDepth,
      maxCallagentPerRun: values.maxCallagentPerRun,
      runTimeoutSeconds: values.runTimeoutSeconds,
    });

    if (success) {
      message.success('Settings saved');
    }
  }, [updateSettings]);

  // Load MCP tools
  const handleLoadMcpTools = useCallback(async () => {
    setMcpToolsLoading(true);
    setMcpToolsError(null);
    try {
      const result = await toolsList();
      setMcpTools(result.tools);
      message.success(`Loaded ${result.total} tools`);
    } catch (err) {
      const errMsg = err instanceof Error ? err.message : String(err);
      setMcpToolsError(errMsg);
      message.error(`Failed to load tools: ${errMsg}`);
    } finally {
      setMcpToolsLoading(false);
    }
  }, [message]);

  // Get all models for default model selector
  const allModels = settings
    ? Object.entries(settings.modelProviders).flatMap(([providerName, provider]) =>
        provider.models.map((model) => ({
          value: `${providerName}/${model.id}`,
          label: `${providerName}/${model.name}`,
        }))
      )
    : [];

  // Table columns for MCP tools
  const toolColumns = [
    {
      title: 'Name',
      dataIndex: 'name',
      key: 'name',
      width: 200,
      render: (name: string) => <Text code>{name}</Text>,
    },
    {
      title: 'Source',
      dataIndex: 'source',
      key: 'source',
      width: 100,
      render: (source: string) => (
        <Tag color={source === 'builtin' ? 'blue' : 'green'}>
          {source === 'builtin' ? 'Built-in' : 'MCP'}
        </Tag>
      ),
    },
    {
      title: 'Server',
      dataIndex: 'server',
      key: 'server',
      width: 120,
      render: (server?: string) => server || '-',
    },
    {
      title: 'Description',
      dataIndex: 'description',
      key: 'description',
      ellipsis: true,
    },
  ];

  if (isLoading) {
    return (
      <div style={{ display: 'flex', justifyContent: 'center', padding: '48px' }}>
        <Spin size="large" />
      </div>
    );
  }

  if (error) {
    return (
      <Alert
        type="error"
        title="Error loading settings"
        description={error}
        showIcon
        closable
        onClose={clearError}
        action={
          <Button size="small" onClick={loadSettings}>
            Retry
          </Button>
        }
      />
    );
  }

  if (!settings) {
    return (
      <Alert
        type="warning"
        title="Settings not loaded"
        description="Please check your workspace configuration."
        showIcon
      />
    );
  }

  return (
    <div style={{ padding: '24px', maxWidth: '900px' }}>
      <Form
        form={form}
        layout="vertical"
        onFinish={handleSave}
        initialValues={{
          host: settings.api.host,
          port: settings.api.port,
          defaultModel: settings.defaultModel,
          textTrunc: settings.trace?.textTrunc || 200000,
          toolTrunc: settings.trace?.toolTrunc || 100000,
          compactKeepRecent: settings.compactKeepRecent || 5,
          maxAgentDepth: settings.maxAgentDepth || 4,
          maxCallagentPerRun: settings.maxCallagentPerRun || 4,
          runTimeoutSeconds: settings.runTimeoutSeconds || 600,
        }}
      >
        {/* API Configuration */}
        <Card title="API Configuration" style={{ marginBottom: '16px' }}>
          <Form.Item label="Host" name="host" rules={[{ required: true }]}>
            <Input placeholder="127.0.0.1" />
          </Form.Item>
          <Form.Item label="Port" name="port" rules={[{ required: true }]}>
            <InputNumber min={1} max={65535} style={{ width: '100%' }} />
          </Form.Item>
        </Card>

        {/* Default Model */}
        <Card title="Default Model" style={{ marginBottom: '16px' }}>
          <Form.Item
            label="Default Model"
            name="defaultModel"
            extra="Format: provider/modelId"
          >
            <Select
              placeholder="Select default model"
              allowClear
              showSearch
              optionFilterProp="label"
              options={allModels}
            />
          </Form.Item>
        </Card>

        {/* Model Providers */}
        <Card
          title="Model Providers"
          style={{ marginBottom: '16px' }}
          extra={
            <Button type="primary" icon={<PlusOutlined />} size="small">
              Add Provider
            </Button>
          }
        >
          <ModelProviderForm
            providers={settings.modelProviders}
            onSave={async (name, provider) => {
              const updated = { ...settings.modelProviders, [name]: provider };
              return updateSettings({ modelProviders: updated });
            }}
            onDelete={async (name) => {
              const updated = { ...settings.modelProviders };
              delete updated[name];
              return updateSettings({ modelProviders: updated });
            }}
          />
        </Card>

        {/* MCP Servers */}
        <Card title="MCP Servers" style={{ marginBottom: '16px' }}>
          <McpServerForm
            servers={settings.mcpServers || []}
            onSave={async (servers) => {
              return updateSettings({ mcpServers: servers });
            }}
          />
        </Card>

        {/* MCP Tools Test */}
        <Card
          title="MCP Tools Test"
          style={{ marginBottom: '16px' }}
          extra={
            <Button
              type="primary"
              icon={<ReloadOutlined />}
              onClick={handleLoadMcpTools}
              loading={mcpToolsLoading}
            >
              Load Tools
            </Button>
          }
        >
          <Alert
            type="info"
            showIcon
            style={{ marginBottom: '16px' }}
            message="Click 'Load Tools' to fetch all available tools (Built-in + MCP)"
          />

          {mcpToolsError && (
            <Alert
              type="error"
              showIcon
              style={{ marginBottom: '16px' }}
              message="Failed to load tools"
              description={mcpToolsError}
            />
          )}

          {mcpTools.length > 0 && (
            <Table
              dataSource={mcpTools}
              columns={toolColumns}
              rowKey="name"
              size="small"
              pagination={{ pageSize: 10 }}
              summary={() => (
                <Table.Summary.Row>
                  <Table.Summary.Cell index={0} colSpan={4}>
                    <Text strong>Total: {mcpTools.length} tools</Text>
                    {' | '}
                    <Text type="secondary">
                      Built-in: {mcpTools.filter(t => t.source === 'builtin').length}
                    </Text>
                    {' | '}
                    <Text type="secondary">
                      MCP: {mcpTools.filter(t => t.source === 'mcp').length}
                    </Text>
                  </Table.Summary.Cell>
                </Table.Summary.Row>
              )}
            />
          )}

          {mcpTools.length === 0 && !mcpToolsLoading && !mcpToolsError && (
            <div style={{ padding: '24px', textAlign: 'center', color: '#999' }}>
              No tools loaded yet. Click "Load Tools" to test MCP connection.
            </div>
          )}
        </Card>

        {/* Chrome Browser Management */}
        <ChromeManagement />

        {/* Trace Configuration */}
        <Card title="Trace Configuration" style={{ marginBottom: '16px' }}>
          <Form.Item
            label="Text Truncation (chars)"
            name="textTrunc"
            extra="Maximum characters for text content in trace (0 = no limit)"
          >
            <InputNumber min={0} style={{ width: '100%' }} />
          </Form.Item>
          <Form.Item
            label="Tool Truncation (chars)"
            name="toolTrunc"
            extra="Maximum characters for tool calls in trace (0 = no limit)"
          >
            <InputNumber min={0} style={{ width: '100%' }} />
          </Form.Item>
        </Card>

        {/* History Compact Configuration */}
        <Card title="History Compact" style={{ marginBottom: '16px' }}>
          <Form.Item
            label="Keep Recent Runs"
            name="compactKeepRecent"
            extra="Number of recent runs to keep when compacting history (default: 5)"
          >
            <InputNumber min={1} max={50} style={{ width: '100%' }} />
          </Form.Item>
        </Card>

        {/* Multi-Agent Scheduling Configuration */}
        <Card title="Multi-Agent Scheduling" style={{ marginBottom: '16px' }}>
          <Form.Item
            label="Max Agent Depth"
            name="maxAgentDepth"
            extra="Maximum depth for agent-to-agent delegation calls (default: 4, prevents infinite chains)"
          >
            <InputNumber min={1} max={20} style={{ width: '100%' }} />
          </Form.Item>
          <Form.Item
            label="Max Callagent Per Run"
            name="maxCallagentPerRun"
            extra="Maximum callagent calls allowed per run (default: 4, prevents resource exhaustion)"
          >
            <InputNumber min={1} max={20} style={{ width: '100%' }} />
          </Form.Item>
          <Form.Item
            label="Run Timeout (seconds)"
            name="runTimeoutSeconds"
            extra="Maximum execution time for a run (default: 600 = 10 minutes)"
          >
            <InputNumber min={60} max={3600} style={{ width: '100%' }} />
          </Form.Item>
        </Card>

        {/* Save Button */}
        <Divider />
        <Form.Item>
          <Space>
            <Button
              type="primary"
              htmlType="submit"
              icon={<SaveOutlined />}
              loading={isSaving}
            >
              Save Settings
            </Button>
          </Space>
        </Form.Item>
      </Form>
    </div>
  );
}