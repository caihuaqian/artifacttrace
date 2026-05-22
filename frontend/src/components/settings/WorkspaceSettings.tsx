//! Workspace Settings Tab
//!
//! Manage settings.json configuration
//! Includes Chrome/Chromium browser management

import { useEffect, useCallback, useState, useRef } from 'react';
import { useTranslation } from 'react-i18next';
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
  Switch,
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
import ModelProviderForm, { type ModelProviderFormRef } from './ModelProviderForm';
import McpServerForm from './McpServerForm';
import { toolsList } from '../../services/api';
import type { ToolInfo } from '../../services/api';

const { Text } = Typography;

// ==================== Chrome Management Component ====================

function ChromeManagement() {
  const { message } = App.useApp();
  const { t } = useTranslation();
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
    message.success(t('settings.copiedToClipboard'));
  };

  // 复制安装命令
  const copyInstallCommand = () => {
    const cmd = 'npx playwright install';
    navigator.clipboard.writeText(cmd);
    message.success(t('settings.copiedToClipboard'));
  };

  return (
    <>
      {/* Chrome Browser Management */}
      <Card
        title={t('settings.chromeManagement')}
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
            {t('common.refresh')}
          </Button>
        }
      >
        {error && (
          <Alert
            type="error"
            showIcon
            title={error}
            closable
            onClose={clearError}
            style={{ marginBottom: '16px' }}
          />
        )}

        {/* Chrome Path */}
        <div style={{ marginBottom: '16px' }}>
          <label style={{ display: 'block', marginBottom: '8px', fontWeight: 500 }}>
            {t('settings.chromePath')}
          </label>
          <Space.Compact style={{ width: '100%' }}>
            <Input
              value={chromePath || ''}
              placeholder={t('settings.chromePathPlaceholder')}
              onChange={(e) => setChromePath(e.target.value)}
            />
            <Button onClick={detectChrome} loading={isLoading}>
              {t('settings.detect')}
            </Button>
          </Space.Compact>
          {alternativePaths.length > 0 && !chromePath && (
            <div style={{ marginTop: '8px' }}>
              <Text type="secondary">{t('settings.optionalPaths')}</Text>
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
            {t('settings.debugPort')}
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
                  {t('settings.running')} (PID: {chromePid}, {t('settings.port')}: {chromePort})
                </Tag>
                {chromeVersion && <Text type="secondary">{chromeVersion}</Text>}
                <Button
                  danger
                  icon={<StopOutlined />}
                  onClick={() => stopChrome()}
                  loading={isStopping}
                >
                  {t('settings.stop')}
                </Button>
              </>
            ) : (
              <>
                <Tag color="default" icon={<ExclamationCircleOutlined />}>
                  {t('settings.notRunning')}
                </Tag>
                <Tooltip title={!chromePath ? t('settings.pleaseSetChromePath') : ''}>
                  <Button
                    type="primary"
                    icon={<PlayCircleOutlined />}
                    onClick={() => startChrome(port)}
                    loading={isStarting}
                    disabled={!chromePath}
                  >
                    {t('settings.startChrome')}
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
          title={
            <span>
              {t('settings.userDataDir')}: <Text code>{'{workspace}/browser/chrome-user-data'}</Text>
            </span>
          }
        />
      </Card>

      {/* Playwright Status */}
      <Card title={t('settings.playwrightDeps')} style={{ marginBottom: '16px' }}>
        {playwrightStatus.installed ? (
          <>
            <Space style={{ marginBottom: '12px' }}>
              <Tag color="success" icon={<CheckCircleOutlined />}>
                {t('settings.installed')}
              </Tag>
              {playwrightStatus.version && (
                <Text type="secondary">{playwrightStatus.version}</Text>
              )}
            </Space>

            {/* MCP Command */}
            <div style={{ marginTop: '12px' }}>
              <label style={{ display: 'block', marginBottom: '8px', fontWeight: 500 }}>
                {t('settings.mcpConnectCommand')}
              </label>
              <Space.Compact style={{ width: '100%' }}>
                <Input
                  style={{ width: 'calc(100% - 40px)' }}
                  value={`npx @playwright/mcp@latest --cdp-endpoint http://127.0.0.1:${port}`}
                  readOnly
                />
                <Tooltip title={t('settings.copy')}>
                  <Button icon={<CopyOutlined />} onClick={copyMcpCommand} />
                </Tooltip>
              </Space.Compact>
            </div>
          </>
        ) : (
          <>
            <Space style={{ marginBottom: '12px' }}>
              <Tag color="warning" icon={<ExclamationCircleOutlined />}>
                {t('settings.notInstalled')}
              </Tag>
              <Text type="secondary">
                {t('settings.runCommandToInstall')}
              </Text>
            </Space>

            <Space.Compact style={{ width: '100%' }}>
              <Input
                style={{ width: 'calc(100% - 40px)' }}
                value="npx playwright install"
                readOnly
              />
              <Tooltip title={t('settings.copy')}>
                <Button icon={<CopyOutlined />} onClick={copyInstallCommand} />
              </Tooltip>
            </Space.Compact>

            <Alert
              type="info"
              showIcon
              style={{ marginTop: '12px' }}
              title={t('settings.runInTerminal')}
            />
          </>
        )}
      </Card>
    </>
  );
}

export default function WorkspaceSettings() {
  const { message } = App.useApp();
  const { t } = useTranslation();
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

  /// Ref for ModelProviderForm to trigger add provider
  const modelProviderFormRef = useRef<ModelProviderFormRef>(null);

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
        autoCompactEnabled: settings.autoCompact?.enabled ?? true,
        autoCompactThresholdTokens: settings.autoCompact?.thresholdTokens || 30000,
        autoCompactMinRunsToCompact: settings.autoCompact?.minRunsToCompact || 2,
        autoCompactMaxRetries: settings.autoCompact?.maxRetries || 2,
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
      autoCompact: {
        enabled: values.autoCompactEnabled,
        thresholdTokens: values.autoCompactThresholdTokens,
        minRunsToCompact: values.autoCompactMinRunsToCompact,
        maxRetries: values.autoCompactMaxRetries,
      },
      maxAgentDepth: values.maxAgentDepth,
      maxCallagentPerRun: values.maxCallagentPerRun,
      runTimeoutSeconds: values.runTimeoutSeconds,
    });

    if (success) {
      message.success(t('settings.settingsSaved'));
    }
  }, [updateSettings, message, t]);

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
        title={t('settings.errorLoadingSettings')}
        description={error}
        showIcon
        closable
        onClose={clearError}
        action={
          <Button size="small" onClick={loadSettings}>
            {t('settings.retry')}
          </Button>
        }
      />
    );
  }

  if (!settings) {
    return (
      <Alert
        type="warning"
        title={t('settings.settingsNotLoaded')}
        description={t('settings.checkWorkspaceConfig')}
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
          autoCompactEnabled: settings.autoCompact?.enabled ?? true,
          autoCompactThresholdTokens: settings.autoCompact?.thresholdTokens || 30000,
          autoCompactMinRunsToCompact: settings.autoCompact?.minRunsToCompact || 2,
          autoCompactMaxRetries: settings.autoCompact?.maxRetries || 2,
          maxAgentDepth: settings.maxAgentDepth || 4,
          maxCallagentPerRun: settings.maxCallagentPerRun || 4,
          runTimeoutSeconds: settings.runTimeoutSeconds || 600,
        }}
      >
        {/* API Configuration */}
        <Card title={t('settings.apiConfiguration')} style={{ marginBottom: '16px' }}>
          <Form.Item label={t('settings.host')} name="host" rules={[{ required: true }]}>
            <Input placeholder="127.0.0.1" />
          </Form.Item>
          <Form.Item label={t('settings.port')} name="port" rules={[{ required: true }]}>
            <InputNumber min={1} max={65535} style={{ width: '100%' }} />
          </Form.Item>
        </Card>

        {/* Default Model */}
        <Card title={t('settings.defaultModelSection')} style={{ marginBottom: '16px' }}>
          <Form.Item
            label={t('settings.defaultModel')}
            name="defaultModel"
            extra={t('settings.defaultModelFormat')}
          >
            <Select
              placeholder={t('settings.selectDefaultModel')}
              allowClear
              showSearch
              optionFilterProp="label"
              options={allModels}
            />
          </Form.Item>
        </Card>

        {/* Model Providers */}
        <Card
          title={t('settings.modelProviders')}
          style={{ marginBottom: '16px' }}
          extra={
            <Button
              type="primary"
              icon={<PlusOutlined />}
              size="small"
              onClick={() => modelProviderFormRef.current?.handleAddProvider()}
            >
              {t('settings.addProvider')}
            </Button>
          }
        >
          <ModelProviderForm
            ref={modelProviderFormRef}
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
        <Card title={t('settings.mcpServers')} style={{ marginBottom: '16px' }}>
          <McpServerForm
            servers={settings.mcpServers || []}
            onSave={async (servers) => {
              return updateSettings({ mcpServers: servers });
            }}
          />
        </Card>

        {/* MCP Tools Test */}
        <Card
          title={t('settings.mcpToolsTest')}
          style={{ marginBottom: '16px' }}
          extra={
            <Button
              type="primary"
              icon={<ReloadOutlined />}
              onClick={handleLoadMcpTools}
              loading={mcpToolsLoading}
            >
              {t('settings.loadTools')}
            </Button>
          }
        >
          <Alert
            type="info"
            showIcon
            style={{ marginBottom: '16px' }}
            title={t('settings.clickLoadTools')}
          />

          {mcpToolsError && (
            <Alert
              type="error"
              showIcon
              style={{ marginBottom: '16px' }}
              title={t('settings.failedToLoadTools')}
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
              {t('settings.noToolsLoaded')}
            </div>
          )}
        </Card>

        {/* Chrome Browser Management */}
        <ChromeManagement />

        {/* Trace Configuration */}
        <Card title={t('settings.traceConfiguration')} style={{ marginBottom: '16px' }}>
          <Form.Item
            label={t('settings.textTruncation')}
            name="textTrunc"
            extra={t('settings.textTruncationExtra')}
          >
            <InputNumber min={0} style={{ width: '100%' }} />
          </Form.Item>
          <Form.Item
            label={t('settings.toolTruncation')}
            name="toolTrunc"
            extra={t('settings.toolTruncationExtra')}
          >
            <InputNumber min={0} style={{ width: '100%' }} />
          </Form.Item>
        </Card>

        {/* History Compact Configuration */}
        <Card title={t('settings.historyCompact')} style={{ marginBottom: '16px' }}>
          <Form.Item
            label={t('settings.keepRecentRuns')}
            name="compactKeepRecent"
            extra={t('settings.keepRecentRunsExtra')}
          >
            <InputNumber min={1} max={50} style={{ width: '100%' }} />
          </Form.Item>

          <Divider plain>{t('settings.autoCompact')}</Divider>

          <Form.Item
            label={t('settings.autoCompactEnabled')}
            name="autoCompactEnabled"
            valuePropName="checked"
          >
            <Switch />
          </Form.Item>

          <Form.Item
            label={t('settings.autoCompactThresholdTokens')}
            name="autoCompactThresholdTokens"
            extra={t('settings.autoCompactThresholdTokensExtra')}
          >
            <InputNumber min={5000} max={200000} step={1000} style={{ width: '100%' }} />
          </Form.Item>

          <Form.Item
            label={t('settings.autoCompactMinRuns')}
            name="autoCompactMinRunsToCompact"
            extra={t('settings.autoCompactMinRunsExtra')}
          >
            <InputNumber min={1} max={20} style={{ width: '100%' }} />
          </Form.Item>

          <Form.Item
            label={t('settings.autoCompactMaxRetries')}
            name="autoCompactMaxRetries"
            extra={t('settings.autoCompactMaxRetriesExtra')}
          >
            <InputNumber min={0} max={5} style={{ width: '100%' }} />
          </Form.Item>
        </Card>

        {/* Multi-Agent Scheduling Configuration */}
        <Card title={t('settings.multiAgentScheduling')} style={{ marginBottom: '16px' }}>
          <Form.Item
            label={t('settings.maxAgentDepth')}
            name="maxAgentDepth"
            extra={t('settings.maxAgentDepthExtra')}
          >
            <InputNumber min={1} max={20} style={{ width: '100%' }} />
          </Form.Item>
          <Form.Item
            label={t('settings.maxCallagentPerRun')}
            name="maxCallagentPerRun"
            extra={t('settings.maxCallagentPerRunExtra')}
          >
            <InputNumber min={1} max={20} style={{ width: '100%' }} />
          </Form.Item>
          <Form.Item
            label={t('settings.runTimeoutSeconds')}
            name="runTimeoutSeconds"
            extra={t('settings.runTimeoutSecondsExtra')}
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
              {t('settings.saveSettings')}
            </Button>
          </Space>
        </Form.Item>
      </Form>
    </div>
  );
}