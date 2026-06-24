//! System Settings Tab
//!
//! Internal system configuration: API, trace, compact, multi-agent
//! All changes are saved immediately (instant save mode)

import { useEffect, useCallback, useState } from 'react';
import { useTranslation } from 'react-i18next';
import {
  Card,
  Input,
  InputNumber,
  Button,
  Divider,
  Spin,
  Alert,
  App,
  Switch,
  Typography,
} from 'antd';
import { ReloadOutlined } from '@ant-design/icons';
import { useSettingsStore } from '../../store/settingsStore';

const { Text } = Typography;

export default function SystemSettings() {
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

  // Local state for instant editing
  const [apiHost, setApiHost] = useState('');
  const [apiPort, setApiPort] = useState(0);
  const [textTrunc, setTextTrunc] = useState(200000);
  const [toolTrunc, setToolTrunc] = useState(100000);
  const [compactKeepRecent, setCompactKeepRecent] = useState(5);
  const [autoCompactEnabled, setAutoCompactEnabled] = useState(true);
  const [autoCompactThresholdTokens, setAutoCompactThresholdTokens] = useState(30000);
  const [autoCompactMinRunsToCompact, setAutoCompactMinRunsToCompact] = useState(2);
  const [autoCompactMaxRetries, setAutoCompactMaxRetries] = useState(2);
  const [maxAgentDepth, setMaxAgentDepth] = useState(4);
  const [maxCallagentPerRun, setMaxCallagentPerRun] = useState(4);
  const [runTimeoutSeconds, setRunTimeoutSeconds] = useState(600);

  // Load settings on mount
  useEffect(() => {
    loadSettings();
  }, [loadSettings]);

  // Update local state when settings loaded
  useEffect(() => {
    if (settings) {
      setApiHost(settings.api.host);
      setApiPort(settings.api.port);
      setTextTrunc(settings.trace?.textTrunc || 200000);
      setToolTrunc(settings.trace?.toolTrunc || 100000);
      setCompactKeepRecent(settings.compactKeepRecent || 5);
      setAutoCompactEnabled(settings.autoCompact?.enabled ?? true);
      setAutoCompactThresholdTokens(settings.autoCompact?.thresholdTokens || 30000);
      setAutoCompactMinRunsToCompact(settings.autoCompact?.minRunsToCompact || 2);
      setAutoCompactMaxRetries(settings.autoCompact?.maxRetries || 2);
      setMaxAgentDepth(settings.maxAgentDepth || 4);
      setMaxCallagentPerRun(settings.maxCallagentPerRun || 4);
      setRunTimeoutSeconds(settings.runTimeoutSeconds || 600);
    }
  }, [settings]);

  // Instant save handler
  const handleSave = useCallback(async (field: string, value: any) => {
    const success = await updateSettings({ [field]: value });
    if (success) {
      message.success(t('settings.settingsSaved'));
    }
  }, [updateSettings, message, t]);

  // Complex save handler for nested fields
  const handleSaveApi = useCallback(async () => {
    const success = await updateSettings({
      api: { host: apiHost, port: apiPort },
    });
    if (success) {
      message.success(t('settings.settingsSaved'));
    }
  }, [updateSettings, message, t, apiHost, apiPort]);

  const handleSaveTrace = useCallback(async () => {
    const success = await updateSettings({
      trace: { textTrunc, toolTrunc },
    });
    if (success) {
      message.success(t('settings.settingsSaved'));
    }
  }, [updateSettings, message, t, textTrunc, toolTrunc]);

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
      {/* API Configuration */}
      <Card
        title={t('settings.apiConfiguration')}
        style={{ marginBottom: '16px' }}
        extra={
          <Button
            icon={<ReloadOutlined />}
            onClick={handleSaveApi}
            size="small"
          >
            {t('settings.saveSettings')}
          </Button>
        }
      >
        <div style={{ marginBottom: '16px' }}>
          <label style={{ display: 'block', marginBottom: '8px', fontWeight: 500 }}>
            {t('settings.host')}
          </label>
          <Input
            value={apiHost}
            onChange={(e) => setApiHost(e.target.value)}
            placeholder="127.0.0.1"
          />
        </div>
        <div>
          <label style={{ display: 'block', marginBottom: '8px', fontWeight: 500 }}>
            {t('settings.port')}
          </label>
          <InputNumber
            value={apiPort}
            onChange={(v) => setApiPort(v || 0)}
            min={1}
            max={65535}
            style={{ width: '100%' }}
          />
        </div>
      </Card>

      {/* Trace Configuration */}
      <Card
        title={t('settings.traceConfiguration')}
        style={{ marginBottom: '16px' }}
        extra={
          <Button
            icon={<ReloadOutlined />}
            onClick={handleSaveTrace}
            size="small"
          >
            {t('settings.saveSettings')}
          </Button>
        }
      >
        <div style={{ marginBottom: '16px' }}>
          <label style={{ display: 'block', marginBottom: '8px', fontWeight: 500 }}>
            {t('settings.textTruncation')}
          </label>
          <InputNumber
            value={textTrunc}
            onChange={(v) => setTextTrunc(v || 0)}
            min={0}
            style={{ width: '100%' }}
          />
          <Text type="secondary" style={{ fontSize: 12 }}>
            {t('settings.textTruncationExtra')}
          </Text>
        </div>
        <div>
          <label style={{ display: 'block', marginBottom: '8px', fontWeight: 500 }}>
            {t('settings.toolTruncation')}
          </label>
          <InputNumber
            value={toolTrunc}
            onChange={(v) => setToolTrunc(v || 0)}
            min={0}
            style={{ width: '100%' }}
          />
          <Text type="secondary" style={{ fontSize: 12 }}>
            {t('settings.toolTruncationExtra')}
          </Text>
        </div>
      </Card>

      {/* History Compact Configuration */}
      <Card title={t('settings.historyCompact')} style={{ marginBottom: '16px' }}>
        <div style={{ marginBottom: '16px' }}>
          <label style={{ display: 'block', marginBottom: '8px', fontWeight: 500 }}>
            {t('settings.keepRecentRuns')}
          </label>
          <InputNumber
            value={compactKeepRecent}
            onChange={(v) => {
              setCompactKeepRecent(v || 5);
              handleSave('compactKeepRecent', v || 5);
            }}
            min={1}
            max={50}
            style={{ width: '100%' }}
          />
          <Text type="secondary" style={{ fontSize: 12 }}>
            {t('settings.keepRecentRunsExtra')}
          </Text>
        </div>

        <Divider plain>{t('settings.autoCompact')}</Divider>

        <div style={{ marginBottom: '16px' }}>
          <label style={{ display: 'block', marginBottom: '8px', fontWeight: 500 }}>
            {t('settings.autoCompactEnabled')}
          </label>
          <Switch
            checked={autoCompactEnabled}
            onChange={(checked) => {
              setAutoCompactEnabled(checked);
              handleSave('autoCompact', {
                enabled: checked,
                thresholdTokens: autoCompactThresholdTokens,
                minRunsToCompact: autoCompactMinRunsToCompact,
                maxRetries: autoCompactMaxRetries,
              });
            }}
          />
        </div>

        <div style={{ marginBottom: '16px' }}>
          <label style={{ display: 'block', marginBottom: '8px', fontWeight: 500 }}>
            {t('settings.autoCompactThresholdTokens')}
          </label>
          <InputNumber
            value={autoCompactThresholdTokens}
            onChange={(v) => {
              setAutoCompactThresholdTokens(v || 30000);
              handleSave('autoCompact', {
                enabled: autoCompactEnabled,
                thresholdTokens: v || 30000,
                minRunsToCompact: autoCompactMinRunsToCompact,
                maxRetries: autoCompactMaxRetries,
              });
            }}
            min={5000}
            max={200000}
            step={1000}
            style={{ width: '100%' }}
          />
          <Text type="secondary" style={{ fontSize: 12 }}>
            {t('settings.autoCompactThresholdTokensExtra')}
          </Text>
        </div>

        <div style={{ marginBottom: '16px' }}>
          <label style={{ display: 'block', marginBottom: '8px', fontWeight: 500 }}>
            {t('settings.autoCompactMinRuns')}
          </label>
          <InputNumber
            value={autoCompactMinRunsToCompact}
            onChange={(v) => {
              setAutoCompactMinRunsToCompact(v || 2);
              handleSave('autoCompact', {
                enabled: autoCompactEnabled,
                thresholdTokens: autoCompactThresholdTokens,
                minRunsToCompact: v || 2,
                maxRetries: autoCompactMaxRetries,
              });
            }}
            min={1}
            max={20}
            style={{ width: '100%' }}
          />
          <Text type="secondary" style={{ fontSize: 12 }}>
            {t('settings.autoCompactMinRunsExtra')}
          </Text>
        </div>

        <div>
          <label style={{ display: 'block', marginBottom: '8px', fontWeight: 500 }}>
            {t('settings.autoCompactMaxRetries')}
          </label>
          <InputNumber
            value={autoCompactMaxRetries}
            onChange={(v) => {
              setAutoCompactMaxRetries(v || 2);
              handleSave('autoCompact', {
                enabled: autoCompactEnabled,
                thresholdTokens: autoCompactThresholdTokens,
                minRunsToCompact: autoCompactMinRunsToCompact,
                maxRetries: v || 2,
              });
            }}
            min={0}
            max={5}
            style={{ width: '100%' }}
          />
          <Text type="secondary" style={{ fontSize: 12 }}>
            {t('settings.autoCompactMaxRetriesExtra')}
          </Text>
        </div>
      </Card>

      {/* Multi-Agent Scheduling Configuration */}
      <Card title={t('settings.multiAgentScheduling')} style={{ marginBottom: '16px' }}>
        <div style={{ marginBottom: '16px' }}>
          <label style={{ display: 'block', marginBottom: '8px', fontWeight: 500 }}>
            {t('settings.maxAgentDepth')}
          </label>
          <InputNumber
            value={maxAgentDepth}
            onChange={(v) => {
              setMaxAgentDepth(v || 4);
              handleSave('maxAgentDepth', v || 4);
            }}
            min={1}
            max={20}
            style={{ width: '100%' }}
          />
          <Text type="secondary" style={{ fontSize: 12 }}>
            {t('settings.maxAgentDepthExtra')}
          </Text>
        </div>

        <div style={{ marginBottom: '16px' }}>
          <label style={{ display: 'block', marginBottom: '8px', fontWeight: 500 }}>
            {t('settings.maxCallagentPerRun')}
          </label>
          <InputNumber
            value={maxCallagentPerRun}
            onChange={(v) => {
              setMaxCallagentPerRun(v || 4);
              handleSave('maxCallagentPerRun', v || 4);
            }}
            min={1}
            max={20}
            style={{ width: '100%' }}
          />
          <Text type="secondary" style={{ fontSize: 12 }}>
            {t('settings.maxCallagentPerRunExtra')}
          </Text>
        </div>

        <div>
          <label style={{ display: 'block', marginBottom: '8px', fontWeight: 500 }}>
            {t('settings.runTimeoutSeconds')}
          </label>
          <InputNumber
            value={runTimeoutSeconds}
            onChange={(v) => {
              setRunTimeoutSeconds(v || 600);
              handleSave('runTimeoutSeconds', v || 600);
            }}
            min={60}
            max={3600}
            style={{ width: '100%' }}
          />
          <Text type="secondary" style={{ fontSize: 12 }}>
            {t('settings.runTimeoutSecondsExtra')}
          </Text>
        </div>
      </Card>
    </div>
  );
}