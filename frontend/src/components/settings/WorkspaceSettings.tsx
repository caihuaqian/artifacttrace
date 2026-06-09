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
  LoginOutlined,
  LogoutOutlined,
} from '@ant-design/icons';
import { useSettingsStore } from '../../store/settingsStore';
import { useChromeStore } from '../../store/chromeStore';
import { useMemoryGatewayStore } from '../../store/memoryGatewayStore';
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

  const [port, setPort] = useState(9222);

  // 检测 Chrome 和 Playwright 状态
  useEffect(() => {
    detectChrome();
    checkChromeStatus();
    checkPlaywrightStatus();
  }, []);

  // 同步 port state 与 chromePort
  useEffect(() => {
    if (chromePort && chromePort !== port) {
      setPort(chromePort);
    }
  }, [chromePort]);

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
            onChange={(v) => setPort(v || 9222)}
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

// ==================== Memory Gateway Management Component ====================

function MemoryGatewayManagement() {
  const { message } = App.useApp();
  const { t } = useTranslation();
  const {
    available,
    isRunning,
    port,
    gatewayUrl,
    healthStatus,
    isLoading,
    isStarting,
    isStopping,
    isRestarting,
    error,
    checkStatus,
    startGateway,
    stopGateway,
    restartGateway,
    clearError,
  } = useMemoryGatewayStore();

  const [configPort, setConfigPort] = useState(8867);

  // 检查状态
  useEffect(() => {
    checkStatus();
  }, []);

  // 同步 port state 与 gateway port
  useEffect(() => {
    if (port && port !== configPort) {
      setConfigPort(port);
    }
  }, [port]);

  // 定时检查状态 (每 5 秒)
  useEffect(() => {
    const interval = setInterval(checkStatus, 5000);
    return () => clearInterval(interval);
  }, [checkStatus]);

  return (
    <Card
      title={t('settings.memoryGatewayManagement', 'Memory Gateway 管理')}
      style={{ marginBottom: '16px' }}
      extra={
        <Button
          icon={<ReloadOutlined />}
          onClick={checkStatus}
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

      {/* 可用性提示 */}
      {!available && (
        <Alert
          type="warning"
          showIcon
          style={{ marginBottom: '16px' }}
          title={t('settings.memoryGatewayNotAvailable', 'Memory Gateway 库未安装')}
          description={t('settings.memoryGatewayInstallHint', '请将 TencentDB-Agent-Memory 安装到 node_playwright/dependentlib/ 目录')}
        />
      )}

      {/* 端口配置 */}
      <div style={{ marginBottom: '16px' }}>
        <label style={{ display: 'block', marginBottom: '8px', fontWeight: 500 }}>
          {t('settings.gatewayPort', '监听端口')}
        </label>
        <InputNumber
          value={configPort}
          onChange={(v) => setConfigPort(v || 8867)}
          min={1024}
          max={65535}
          style={{ width: 200 }}
        />
      </div>

      {/* 状态显示 */}
      <div style={{ marginBottom: '16px' }}>
        <Space>
          {isRunning ? (
            <>
              <Tag color="success" icon={<CheckCircleOutlined />}>
                {t('settings.running')} ({t('settings.port')}: {port})
              </Tag>
              {healthStatus && <Text type="secondary">{t('settings.health')}: {healthStatus}</Text>}
              <Button
                danger
                icon={<StopOutlined />}
                onClick={stopGateway}
                loading={isStopping}
              >
                {t('settings.stop')}
              </Button>
              <Button
                icon={<ReloadOutlined />}
                onClick={restartGateway}
                loading={isRestarting}
              >
                {t('settings.restart')}
              </Button>
            </>
          ) : (
            <>
              <Tag color="default" icon={<ExclamationCircleOutlined />}>
                {t('settings.notRunning')}
              </Tag>
              <Tooltip title={!available ? t('settings.memoryGatewayNotAvailable') : ''}>
                <Button
                  type="primary"
                  icon={<PlayCircleOutlined />}
                  onClick={() => startGateway(configPort)}
                  loading={isStarting}
                  disabled={!available}
                >
                  {t('settings.startGateway', '启动 Gateway')}
                </Button>
              </Tooltip>
            </>
          )}
        </Space>
      </div>

      {/* Gateway URL */}
      {isRunning && (
        <div style={{ marginBottom: '16px' }}>
          <label style={{ display: 'block', marginBottom: '8px', fontWeight: 500 }}>
            {t('settings.gatewayUrl', 'Gateway 地址')}
          </label>
          <Space.Compact style={{ width: '100%' }}>
            <Input
              style={{ width: 'calc(100% - 40px)' }}
              value={gatewayUrl}
              readOnly
            />
            <Tooltip title={t('settings.copy')}>
              <Button
                icon={<CopyOutlined />}
                onClick={() => {
                  navigator.clipboard.writeText(gatewayUrl);
                  message.success(t('settings.copiedToClipboard'));
                }}
              />
            </Tooltip>
          </Space.Compact>
        </div>
      )}

      {/* API 说明 */}
      <Alert
        type="info"
        showIcon
        title={
          <span>
            {t('settings.memoryGatewayApis', '提供的 API')}: <Text code>/health</Text>, <Text code>/recall</Text>, <Text code>/capture</Text>, <Text code>/seed</Text>, <Text code>/api/memory/markdown-files</Text>
          </span>
        }
      />
    </Card>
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

  // OAuth state
  const [oauthStatus, setOauthStatus] = useState<{
    authenticated: boolean;
    user_id?: string;
    updated_at?: string;
    expires_at?: number;
    api_key_masked?: string;
    base_url?: string;
  } | null>(null);
  const [oauthLoading, setOauthLoading] = useState(false);

  // Fetch OAuth status
  useEffect(() => {
    const fetchOAuthStatus = async () => {
      try {
        const response = await fetch('/api/oauth/status');
        const data = await response.json();
        setOauthStatus(data);
      } catch (e) {
        console.error('Failed to fetch OAuth status:', e);
      }
    };
    fetchOAuthStatus();
  }, []);

  // OAuth login - open in current tab
  const handleOAuthLogin = async () => {
    // 使用 Web OAuth 回调（而非 at:// URI scheme）
    const redirectUri = encodeURIComponent('http://localhost:8868/auth/callback');
    const oauthUrl = `https://account.opl.chat/oidc/auth?client_id=7wf1j4lyz6kboz7vrac4m&redirect_uri=${redirectUri}&response_type=code&scope=openid%20custom_data`;

    // 直接在当前标签页打开 OAuth 授权页面
    window.location.href = oauthUrl;
  };

  // Refresh OAuth status
  const refreshOAuthStatus = async () => {
    setOauthLoading(true);
    try {
      const response = await fetch('/api/oauth/status');
      const data = await response.json();
      setOauthStatus(data);
      message.success(t('oauth.statusRefreshed', 'OAuth status refreshed'));
    } catch (e) {
      message.error(t('oauth.refreshFailed', 'Failed to refresh OAuth status'));
    }
    setOauthLoading(false);
  };

  // OAuth logout
  const handleOAuthLogout = async () => {
    setOauthLoading(true);
    try {
      const response = await fetch('/api/oauth/logout', { method: 'DELETE' });
      const data = await response.json();
      if (data.success) {
        setOauthStatus({ authenticated: false });
        message.success(t('oauth.loggedOut', 'Logged out successfully'));
      } else {
        message.error(data.error || t('oauth.logoutFailed', 'Failed to logout'));
      }
    } catch (e) {
      message.error(t('oauth.logoutFailed', 'Failed to logout'));
    }
    setOauthLoading(false);
  };

  // Check for OAuth Provider Ready from sessionStorage
  useEffect(() => {
    const oauthProviderReady = sessionStorage.getItem('oauth_provider_ready');
    if (oauthProviderReady) {
      try {
        const values = JSON.parse(oauthProviderReady);
        console.log('[OAuth] Found oauth_provider_ready in sessionStorage:', values);

        // Clear from sessionStorage
        sessionStorage.removeItem('oauth_provider_ready');

        // Open Add Provider dialog with preset values after a short delay
        setTimeout(() => {
          modelProviderFormRef.current?.handleAddProviderWithValues(values);
        }, 500);
      } catch (e) {
        console.error('[OAuth] Failed to parse oauth_provider_ready:', e);
        sessionStorage.removeItem('oauth_provider_ready');
      }
    }
  }, []);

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

        {/* OAuth Login */}
        <Card
          title={t('settings.oauthLogin', 'OPL OAuth Login')}
          style={{ marginBottom: '16px' }}
          extra={
            oauthStatus?.authenticated && (
              <Button
                icon={<ReloadOutlined />}
                onClick={refreshOAuthStatus}
                loading={oauthLoading}
              >
                {t('settings.refresh', 'Refresh')}
              </Button>
            )
          }
        >
          {oauthStatus?.authenticated ? (
            <div>
              <p style={{ marginBottom: '8px' }}>
                <Tag color="success" icon={<CheckCircleOutlined />}>
                  {t('oauth.connected', 'Connected')}
                </Tag>
              </p>
              <div style={{ marginBottom: '8px' }}>
                <Text strong>User ID: </Text>
                <Text>{oauthStatus.user_id}</Text>
              </div>
              <div style={{ marginBottom: '8px' }}>
                <Text strong>Updated: </Text>
                <Text>{oauthStatus.updated_at ? new Date(oauthStatus.updated_at).toLocaleString() : 'N/A'}</Text>
              </div>
              <div style={{ marginBottom: '8px' }}>
                <Text strong>Expires: </Text>
                <Text>{oauthStatus.expires_at ? new Date(oauthStatus.expires_at * 1000).toLocaleString() : 'N/A'}</Text>
              </div>
              {oauthStatus.api_key_masked && (
                <div style={{ marginBottom: '8px' }}>
                  <Text strong>API Key: </Text>
                  <Text type="secondary">{oauthStatus.api_key_masked}</Text>
                </div>
              )}
              {oauthStatus.base_url && (
                <div style={{ marginBottom: '8px' }}>
                  <Text strong>Base URL: </Text>
                  <Text type="secondary">{oauthStatus.base_url}</Text>
                </div>
              )}
              <Divider style={{ margin: '12px 0' }} />
              <Button
                danger
                icon={<LogoutOutlined />}
                onClick={handleOAuthLogout}
                loading={oauthLoading}
              >
                {t('oauth.logout', 'Logout')}
              </Button>
            </div>
          ) : (
            <div>
              <p style={{ marginBottom: '16px' }}>
                <Tag color="default" icon={<ExclamationCircleOutlined />}>
                  {t('oauth.notLoggedIn', 'Not Logged In')}
                </Tag>
              </p>
              <Button
                type="primary"
                icon={<LoginOutlined />}
                onClick={handleOAuthLogin}
              >
                {t('oauth.loginWithOPL', 'Login with OPL')}
              </Button>
            </div>
          )}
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

        {/* Memory Gateway Management */}
        <MemoryGatewayManagement />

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