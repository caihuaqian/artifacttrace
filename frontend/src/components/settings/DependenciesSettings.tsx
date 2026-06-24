//! Dependencies Settings Tab
//!
//! External dependencies management: Chrome, Memory Gateway, OAuth, Model Providers, MCP Servers

import { useEffect, useCallback, useState, useRef } from 'react';
import { useTranslation } from 'react-i18next';
import {
  Card,
  Input,
  Button,
  Space,
  Spin,
  Alert,
  App,
  Table,
  Tag,
  Typography,
  Select,
  Checkbox,
  InputNumber,
  Divider,
} from 'antd';
import {
  PlusOutlined,
  ReloadOutlined,
  CheckCircleOutlined,
  ExclamationCircleOutlined,
  LoginOutlined,
  LogoutOutlined,
} from '@ant-design/icons';
import { useSettingsStore } from '../../store/settingsStore';
import { useChromeStore } from '../../store/chromeStore';
import { useMemoryGatewayStore } from '../../store/memoryGatewayStore';
import {
  listPersistentServices,
  addPersistentService,
} from '../../services/persistentServicesApi';
import ModelProviderForm, { type ModelProviderFormRef } from './ModelProviderForm';
import McpServerForm from './McpServerForm';
import { toolsList } from '../../services/api';
import type { ToolInfo } from '../../services/api';

const { Text } = Typography;

// ==================== Chrome Management Component ====================

function ChromeManagement() {
  const { t } = useTranslation();
  const {
    chromePath,
    alternativePaths,
    isChromeRunning,
    chromePort,
    chromePid,
    chromeVersion,
    isLoading,
    error,
    detectChrome,
    setChromePath,
    checkChromeStatus,
    clearError,
  } = useChromeStore();

  const [port, setPort] = useState(9222);
  const [autoStart, setAutoStart] = useState(false);
  const [loadingAutoStart, setLoadingAutoStart] = useState(false);
  const [initialized, setInitialized] = useState(false);

  // 更新 persistent_services.json 中的 Chrome 配置（路径、端口、autoStart）
  const updateChromeServiceConfig = async (updates: { command?: string; port?: number; autoStart?: boolean }) => {
    try {
      const services = await listPersistentServices();
      const existing = services.find(s => s.name === 'chrome_browser');

      const serviceConfig = {
        name: 'chrome_browser',
        type: 'chrome' as const,
        command: updates.command ?? existing?.command ?? chromePath ?? undefined,
        port: updates.port ?? existing?.port ?? port,
        autoStart: updates.autoStart ?? existing?.autoStart ?? autoStart,
        description: 'Chrome browser for debugging',
        initTimeoutSeconds: 60,
        timeoutSeconds: 30,
      };

      if (existing) {
        await import('../../services/persistentServicesApi').then(m => m.updatePersistentService('chrome_browser', serviceConfig));
      } else {
        await addPersistentService(serviceConfig);
      }
    } catch (e) {
      console.error('Failed to update chrome config:', e);
    }
  };

  // 检查 persistent_services.json 中是否有 chrome 配置，并同步路径和端口
  useEffect(() => {
    const checkAutoStart = async () => {
      try {
        const services = await listPersistentServices();
        const chromeService = services.find(s => s.type === 'chrome');
        if (chromeService) {
          setAutoStart(chromeService.autoStart || false);
          // 从配置中恢复路径和端口
          if (chromeService.command) {
            setChromePath(chromeService.command);
          }
          if (chromeService.port) {
            setPort(chromeService.port);
          }
        }
        setInitialized(true);
      } catch (e) {
        console.error('Failed to check chrome auto-start:', e);
        setInitialized(true);
      }
    };
    checkAutoStart();
  }, [setChromePath]);

  useEffect(() => {
    detectChrome();
    checkChromeStatus();
  }, []);

  useEffect(() => {
    if (chromePort && chromePort !== port) {
      setPort(chromePort);
    }
  }, [chromePort]);

  useEffect(() => {
    const interval = setInterval(checkChromeStatus, 5000);
    return () => clearInterval(interval);
  }, [checkChromeStatus]);

  // 路径变化时更新配置（不管 autoStart）
  const handleChromePathChange = (newPath: string) => {
    setChromePath(newPath);
    if (initialized) {
      updateChromeServiceConfig({ command: newPath });
    }
  };

  // 端口变化时更新配置（不管 autoStart）
  const handlePortChange = (newPort: number) => {
    setPort(newPort);
    if (initialized) {
      updateChromeServiceConfig({ port: newPort });
    }
  };

  // 处理 autoStart 变化
  const handleAutoStartChange = async (checked: boolean) => {
    setLoadingAutoStart(true);
    try {
      setAutoStart(checked);
      updateChromeServiceConfig({ autoStart: checked });
    } catch (e) {
      console.error('Failed to update chrome auto-start:', e);
    } finally {
      setLoadingAutoStart(false);
    }
  };

  return (
    <Card
      title={t('settings.chromeManagement')}
      style={{ marginBottom: '16px' }}
      extra={
        <Button
          icon={<ReloadOutlined />}
          onClick={() => {
            detectChrome();
            checkChromeStatus();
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
            onChange={(e) => handleChromePathChange(e.target.value)}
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
                  onClick={() => handleChromePathChange(path)}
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
          onChange={(v) => handlePortChange(v || 9222)}
          min={1024}
          max={65535}
          style={{ width: 200 }}
        />
      </div>

      {/* Auto Start Checkbox - 随系统启动 */}
      <div style={{ marginBottom: '16px' }}>
        <Checkbox
          checked={autoStart}
          onChange={(e) => handleAutoStartChange(e.target.checked)}
          disabled={loadingAutoStart}
        >
          {t('settings.autoStartChrome', '随系统启动')}
        </Checkbox>
        <Text type="secondary" style={{ marginLeft: '8px', fontSize: 12 }}>
          {t('settings.autoStartHint', '勾选后 Chrome 将在系统启动时自动启动')}
        </Text>
      </div>

      {/* Status - 只显示状态，启停功能在 Subprocess 页面 */}
      <div style={{ marginBottom: '16px' }}>
        <Space>
          {isChromeRunning ? (
            <>
              <Tag color="success" icon={<CheckCircleOutlined />}>
                {t('settings.running')} (PID: {chromePid}, {t('settings.port')}: {chromePort})
              </Tag>
              {chromeVersion && <Text type="secondary">{chromeVersion}</Text>}
              <Text type="secondary" style={{ fontSize: 12 }}>
                ({t('settings.startStopInSubprocess', '启停请前往 子进程 页面')})
              </Text>
            </>
          ) : (
            <>
              <Tag color="default" icon={<ExclamationCircleOutlined />}>
                {t('settings.notRunning')}
              </Tag>
              <Text type="secondary" style={{ fontSize: 12 }}>
                ({t('settings.startStopInSubprocess', '启停请前往 子进程 页面')})
              </Text>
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
  );
}

// ==================== Memory Gateway Management Component ====================

function MemoryGatewayManagement() {
  const { message } = App.useApp();
  const { t } = useTranslation();
  const { testConnection } = useMemoryGatewayStore();
  const [gatewayUrl, setGatewayUrl] = useState('http://127.0.0.1:8867');
  const [isChecking, setIsChecking] = useState(false);
  const [isConnected, setIsConnected] = useState(false);
  const [healthInfo, setHealthInfo] = useState<string | null>(null);

  // 检测 Memory Gateway 连接（通过后端代理，避免跨域）
  const checkConnection = async () => {
    setIsChecking(true);
    setHealthInfo(null);
    try {
      const result = await testConnection(gatewayUrl);
      if (result.success) {
        setIsConnected(true);
        setHealthInfo(result.healthStatus || 'healthy');
        message.success(t('settings.memoryGatewayConnected', 'Memory Gateway 连接成功'));
      } else {
        setIsConnected(false);
        message.error(t('settings.memoryGatewayConnectFailed', '连接失败: ') + (result.error || ''));
      }
    } catch (e) {
      setIsConnected(false);
      message.error(t('settings.memoryGatewayConnectFailed', '连接失败: ') + (e instanceof Error ? e.message : String(e)));
    } finally {
      setIsChecking(false);
    }
  };

  // url 变化时重置连接状态
  const handleUrlChange = (url: string) => {
    setGatewayUrl(url);
    setIsConnected(false);
    setHealthInfo(null);
  };

  return (
    <Card
      title={t('settings.memoryGatewayManagement', 'Memory Gateway 管理')}
      style={{ marginBottom: '16px' }}
      extra={
        <Button
          icon={<ReloadOutlined />}
          onClick={checkConnection}
          loading={isChecking}
        >
          {t('settings.checkConnection', '检测连接')}
        </Button>
      }
    >
      {/* URL 配置 */}
      <div style={{ marginBottom: '16px' }}>
        <label style={{ display: 'block', marginBottom: '8px', fontWeight: 500 }}>
          {t('settings.memoryGatewayUrl', 'Memory 服务地址')}
        </label>
        <Space.Compact style={{ width: '100%' }}>
          <Input
            value={gatewayUrl}
            placeholder="http://127.0.0.1:8867"
            onChange={(e) => handleUrlChange(e.target.value)}
            style={{ width: 'calc(100% - 100px)' }}
          />
          <Button
            type="primary"
            onClick={checkConnection}
            loading={isChecking}
          >
            {t('settings.test', '测试')}
          </Button>
        </Space.Compact>
        <Text type="secondary" style={{ fontSize: 12, marginTop: 4 }}>
          {t('settings.memoryGatewayUrlHint', '填写 Memory 服务地址，将通过 /health 接口检测服务可用性')}
        </Text>
      </div>

      {/* 连接状态 */}
      <div style={{ marginBottom: '16px' }}>
        <Space>
          {isConnected ? (
            <>
              <Tag color="success" icon={<CheckCircleOutlined />}>
                {t('settings.connected', '已连接')}
              </Tag>
              {healthInfo && <Text type="secondary">{t('settings.health')}: {healthInfo}</Text>}
            </>
          ) : (
            <Tag color="default" icon={<ExclamationCircleOutlined />}>
              {t('settings.notConnected', '未连接')}
            </Tag>
          )}
        </Space>
      </div>

      {/* API 说明 */}
      <Alert
        type="info"
        showIcon
        title={
          <span>
            {t('settings.memoryGatewayApis', '提供的 API')}: <Text code>/health</Text>, <Text code>/recall</Text>, <Text code>/capture</Text>, <Text code>/seed</Text>
          </span>
        }
      />
    </Card>
  );
}

// ==================== Playwright MCP Status Component ====================

function PlaywrightMcpStatus({ servers }: { servers: Array<{ name: string; enabled: boolean }> }) {
  const { t } = useTranslation();

  // 检查是否有 localweb MCP 配置
  const localwebServer = servers.find(s => s.name === 'localweb');
  const hasLocalweb = !!localwebServer;
  const localwebEnabled = localwebServer?.enabled ?? false;

  if (hasLocalweb && localwebEnabled) {
    return (
      <Alert
        type="success"
        showIcon
        style={{ marginBottom: '16px' }}
        title={
          <span>
            <Tag color="success" icon={<CheckCircleOutlined />} style={{ marginRight: 8 }}>
              Playwright MCP
            </Tag>
            {t('settings.playwrightMcpConfigured', '已配置 "localweb" MCP Server')}
          </span>
        }
        description={t('settings.playwrightMcpHint', '启动 Chrome 后，MCP 将自动连接浏览器。在下方 MCP Servers 中查看/编辑配置。')}
      />
    );
  }

  if (hasLocalweb && !localwebEnabled) {
    return (
      <Alert
        type="warning"
        showIcon
        style={{ marginBottom: '16px' }}
        title={
          <span>
            <Tag color="warning" icon={<ExclamationCircleOutlined />} style={{ marginRight: 8 }}>
              Playwright MCP
            </Tag>
            {t('settings.playwrightMcpDisabled', '"localweb" MCP Server 已禁用')}
          </span>
        }
        description={t('settings.playwrightMcpEnableHint', '在下方 MCP Servers 中启用 localweb 以使用 Playwright 浏览器自动化。')}
      />
    );
  }

  return (
    <Alert
      type="info"
      showIcon
      style={{ marginBottom: '16px' }}
      title={
        <span>
          <Tag color="default" icon={<ExclamationCircleOutlined />} style={{ marginRight: 8 }}>
            Playwright MCP
          </Tag>
          {t('settings.playwrightMcpNotConfigured', '未配置 Playwright MCP')}
        </span>
      }
      description={
        <span>
          {t('settings.playwrightMcpAddHint', '在下方 MCP Servers 中添加 "localweb" 配置，命令: ')}
          <Text code>npx @playwright/mcp@latest --cdp-endpoint http://127.0.0.1:9222</Text>
        </span>
      }
    />
  );
}

// ==================== Main Dependencies Settings Component ====================

export default function DependenciesSettings() {
  const { message } = App.useApp();
  const { t } = useTranslation();
  const {
    settings,
    isLoading,
    error,
    loadSettings,
    updateSettings,
    clearError,
  } = useSettingsStore();

  /// Ref for ModelProviderForm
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

  // Default model state
  const [defaultModel, setDefaultModel] = useState<string | null>(null);

  useEffect(() => {
    loadSettings();
  }, [loadSettings]);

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

  const handleOAuthLogin = async () => {
    const redirectUri = encodeURIComponent('http://localhost:8868/auth/callback');
    const oauthUrl = `https://account.opl.chat/oidc/auth?client_id=7wf1j4lyz6kboz7vrac4m&redirect_uri=${redirectUri}&response_type=code&scope=openid%20custom_data`;
    window.location.href = oauthUrl;
  };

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
        sessionStorage.removeItem('oauth_provider_ready');
        setTimeout(() => {
          modelProviderFormRef.current?.handleAddProviderWithValues(values);
        }, 500);
      } catch (e) {
        console.error('[OAuth] Failed to parse oauth_provider_ready:', e);
        sessionStorage.removeItem('oauth_provider_ready');
      }
    }
  }, []);

  // Sync defaultModel from settings
  useEffect(() => {
    if (settings?.defaultModel) {
      setDefaultModel(settings.defaultModel);
    }
  }, [settings?.defaultModel]);

  // Handle default model change
  const handleDefaultModelChange = async (value: string | null) => {
    setDefaultModel(value);
    await updateSettings({ defaultModel: value || undefined });
  };

  // Get all models for default model selector
  const allModels = settings
    ? Object.entries(settings.modelProviders).flatMap(([providerName, provider]) =>
        provider.models.map((model) => ({
          value: `${providerName}/${model.id}`,
          label: `${providerName}/${model.name}`,
        }))
      )
    : [];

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
    <div style={{ height: '100%', overflow: 'auto', padding: '24px', maxWidth: '900px' }}>
      {/* Model Providers - 最上面 */}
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

      {/* Default Model - 在模型提供商下面 */}
      <Card title={t('settings.defaultModelSection')} style={{ marginBottom: '16px' }}>
        <div>
          <label style={{ display: 'block', marginBottom: '8px', fontWeight: 500 }}>
            {t('settings.defaultModel')}
          </label>
          <Select
            value={defaultModel}
            onChange={handleDefaultModelChange}
            placeholder={t('settings.selectDefaultModel')}
            allowClear
            showSearch
            optionFilterProp="label"
            options={allModels}
            style={{ width: '100%' }}
          />
          <div style={{ marginTop: '8px', fontSize: 12, color: 'var(--text-tertiary)' }}>
            {t('settings.defaultModelFormat')}
          </div>
        </div>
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

      {/* Chrome Browser Management */}
      <ChromeManagement />

      {/* Playwright MCP Status - 放在 MCP Servers 之前 */}
      <PlaywrightMcpStatus servers={settings.mcpServers || []} />

      {/* MCP Servers */}
      <Card title={t('settings.mcpServers')} style={{ marginBottom: '16px' }}>
        <McpServerForm
          servers={settings.mcpServers || []}
          onSave={async (servers) => {
            return updateSettings({ mcpServers: servers });
          }}
        />
      </Card>

      {/* MCP Tools Test - 在 Memory Gateway 上面 */}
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

      {/* Memory Gateway - 最后，因为依赖 Chrome/Playwright */}
      <MemoryGatewayManagement />
    </div>
  );
}