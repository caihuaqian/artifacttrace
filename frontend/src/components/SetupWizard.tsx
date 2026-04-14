//! Setup Wizard Component
//!
//! 首次登录配置向导
//! Step 1: 配置 LLM Provider (URL, API Key)
//! Step 2: 选择模型并设置默认模型

import { useState, useEffect } from 'react';
import {
  Steps,
  Card,
  Form,
  Input,
  Button,
  Select,
  Space,
  Alert,
  Typography,
  Divider,
  message,
  Result,
} from 'antd';
import {
  ApiOutlined,
  CloudServerOutlined,
  CheckCircleOutlined,
  LoadingOutlined,
  ReloadOutlined,
} from '@ant-design/icons';
import { useSettingsStore } from '../store/settingsStore';
import type { Settings, ModelProvider } from '../types/settings';

const { Title, Text, Paragraph } = Typography;

// 判断配置是否完整
export function isSetupComplete(settings: Settings | null): boolean {
  if (!settings) return false;

  const providers = settings.modelProviders;
  if (!providers || Object.keys(providers).length === 0) return false;

  // 检查是否有有效的 provider
  for (const provider of Object.values(providers)) {
    if (provider.baseUrl &&
        provider.apiKey &&
        provider.baseUrl !== 'url/v1' &&
        provider.apiKey !== 'api-token' &&
        provider.models &&
        provider.models.length > 0) {
      return true;
    }
  }

  return false;
}

// 模型信息接口
interface ModelInfo {
  id: string;
  name: string;
  contextWindow?: number;
  maxTokens?: number;
  reasoning?: boolean;
}

export default function SetupWizard({ onComplete }: { onComplete: () => void }) {
  const { settings, updateSettings, isSaving } = useSettingsStore();
  const [currentStep, setCurrentStep] = useState(0);
  const [form] = Form.useForm();

  // Step 1 state
  const [providerName, setProviderName] = useState('openai');
  const [baseUrl, setBaseUrl] = useState('');
  const [apiKey, setApiKey] = useState('');

  // Step 2 state
  const [availableModels, setAvailableModels] = useState<ModelInfo[]>([]);
  const [selectedModels, setSelectedModels] = useState<string[]>([]);
  const [defaultModel, setDefaultModel] = useState<string>('');
  const [isLoadingModels, setIsLoadingModels] = useState(false);
  const [modelLoadError, setModelLoadError] = useState<string | null>(null);

  // 初始化表单（从已有的 settings 中读取）
  useEffect(() => {
    if (settings?.modelProviders) {
      const providers = Object.entries(settings.modelProviders);
      if (providers.length > 0) {
        const [name, provider] = providers[0];
        setProviderName(name);
        setBaseUrl(provider.baseUrl || '');
        setApiKey(provider.apiKey || '');
        form.setFieldsValue({
          providerName: name,
          baseUrl: provider.baseUrl || '',
          apiKey: provider.apiKey || '',
        });
      }
    }
  }, [settings, form]);

  // 获取可用模型列表（通过后端代理，避免跨域问题）
  const fetchModels = async () => {
    if (!baseUrl || !apiKey) {
      setModelLoadError('请先填写 URL 和 API Key');
      return;
    }

    setIsLoadingModels(true);
    setModelLoadError(null);

    try {
      // 通过后端代理请求，避免跨域问题
      const response = await fetch('/api/models/fetch', {
        method: 'POST',
        headers: {
          'Content-Type': 'application/json',
        },
        body: JSON.stringify({
          base_url: baseUrl,
          api_key: apiKey,
        }),
      });

      if (!response.ok) {
        throw new Error(`HTTP ${response.status}: ${response.statusText}`);
      }

      const data = await response.json();

      if (!data.success) {
        throw new Error(data.error || '获取模型列表失败');
      }

      const models: ModelInfo[] = (data.models || []).map((m: any) => ({
        id: m.id,
        name: m.name || m.id,
        reasoning: m.reasoning || false,
      }));

      setAvailableModels(models);

      if (models.length > 0) {
        setSelectedModels([models[0].id]);
        setDefaultModel(models[0].id);
      }
    } catch (err) {
      const errMsg = err instanceof Error ? err.message : String(err);
      setModelLoadError(`获取模型列表失败: ${errMsg}`);
    } finally {
      setIsLoadingModels(false);
    }
  };

  // 保存配置
  const handleSave = async () => {
    if (selectedModels.length === 0) {
      message.error('请至少选择一个模型');
      return;
    }

    if (!defaultModel) {
      message.error('请选择默认模型');
      return;
    }

    // 构建 provider 配置
    const models = availableModels
      .filter(m => selectedModels.includes(m.id))
      .map(m => ({
        id: m.id,
        name: m.name,
        api: 'openai-completions',
        reasoning: m.reasoning || false,
        input: ['text'],
        cost: {
          input: 0,
          output: 0,
        },
        contextWindow: m.contextWindow || 128000,
        maxTokens: m.maxTokens || 8192,
      }));

    const provider: ModelProvider = {
      baseUrl,
      apiKey,
      api: 'openai-completions',
      models,
    };

    const success = await updateSettings({
      defaultModel: `${providerName}/${defaultModel}`,
      modelProviders: {
        ...settings?.modelProviders,
        [providerName]: provider,
      },
    });

    if (success) {
      setCurrentStep(2); // 完成步骤
    }
  };

  const steps = [
    {
      title: '配置 LLM 服务',
      icon: <ApiOutlined />,
    },
    {
      title: '选择模型',
      icon: <CloudServerOutlined />,
    },
    {
      title: '完成',
      icon: <CheckCircleOutlined />,
    },
  ];

  return (
    <div style={{
      minHeight: '100vh',
      display: 'flex',
      alignItems: 'center',
      justifyContent: 'center',
      background: 'linear-gradient(135deg, #667eea 0%, #764ba2 100%)',
    }}>
      <Card
        style={{
          width: 600,
          maxWidth: '90vw',
          boxShadow: '0 4px 24px rgba(0,0,0,0.15)',
        }}
      >
        <div style={{ textAlign: 'center', marginBottom: 24 }}>
          <Title level={3} style={{ marginBottom: 8 }}>
            🐌 小蜗牛 ArtifactTrace
          </Title>
          <Text type="secondary">
            首次使用配置向导
          </Text>
        </div>

        <Steps
          current={currentStep}
          items={steps}
          style={{ marginBottom: 32 }}
        />

        {currentStep === 0 && (
          <>
            <Alert
              type="info"
              showIcon
              style={{ marginBottom: 24 }}
              title="配置 LLM 服务"
              description="请填写您的 OpenAI 兼容 API 地址和密钥。支持 OpenAI、DeepSeek、Kimi、Qwen 等兼容服务。"
            />

            <Form
              form={form}
              layout="vertical"
              onFinish={() => setCurrentStep(1)}
            >
              <Form.Item
                label="Provider 名称"
                name="providerName"
                rules={[{ required: true, message: '请输入 Provider 名称' }]}
              >
                <Input
                  placeholder="例如: openai, deepseek, kimi"
                  value={providerName}
                  onChange={(e) => setProviderName(e.target.value)}
                />
              </Form.Item>

              <Form.Item
                label="API URL"
                name="baseUrl"
                rules={[
                  { required: true, message: '请输入 API URL' },
                  { type: 'url', message: '请输入有效的 URL' },
                ]}
              >
                <Input
                  placeholder="例如: https://api.openai.com/v1"
                  value={baseUrl}
                  onChange={(e) => setBaseUrl(e.target.value)}
                />
              </Form.Item>

              <Form.Item
                label="API Key"
                name="apiKey"
                rules={[{ required: true, message: '请输入 API Key' }]}
              >
                <Input.Password
                  placeholder="sk-..."
                  value={apiKey}
                  onChange={(e) => setApiKey(e.target.value)}
                />
              </Form.Item>

              <Divider />

              <Space style={{ width: '100%', justifyContent: 'flex-end' }}>
                <Button
                  type="primary"
                  htmlType="submit"
                  disabled={!baseUrl || !apiKey}
                >
                  下一步
                </Button>
              </Space>
            </Form>
          </>
        )}

        {currentStep === 1 && (
          <>
            <Alert
              type="info"
              showIcon
              style={{ marginBottom: 24 }}
              title="选择模型"
              description='点击"获取模型列表"从您的 LLM 服务获取可用模型，然后选择要使用的模型。'
            />

            <div style={{ marginBottom: 24 }}>
              <Space>
                <Button
                  type="primary"
                  icon={isLoadingModels ? <LoadingOutlined /> : <ReloadOutlined />}
                  onClick={fetchModels}
                  loading={isLoadingModels}
                >
                  获取模型列表
                </Button>
                <Text type="secondary">
                  URL: {baseUrl}
                </Text>
              </Space>
            </div>

            {modelLoadError && (
              <Alert
                type="error"
                showIcon
                style={{ marginBottom: 24 }}
                title={modelLoadError}
              />
            )}

            {availableModels.length > 0 && (
              <>
                <Form layout="vertical">
                  <Form.Item label="选择要使用的模型">
                    <Select
                      mode="multiple"
                      style={{ width: '100%' }}
                      placeholder="选择模型"
                      value={selectedModels}
                      onChange={setSelectedModels}
                      options={availableModels.map(m => ({
                        label: m.name,
                        value: m.id,
                      }))}
                    />
                  </Form.Item>

                  <Form.Item label="默认模型">
                    <Select
                      style={{ width: '100%' }}
                      placeholder="选择默认模型"
                      value={defaultModel}
                      onChange={setDefaultModel}
                      options={selectedModels.map(id => ({
                        label: id,
                        value: id,
                      }))}
                    />
                  </Form.Item>
                </Form>
              </>
            )}

            {availableModels.length === 0 && !isLoadingModels && !modelLoadError && (
              <div style={{
                padding: 40,
                textAlign: 'center',
                background: '#fafafa',
                borderRadius: 8,
              }}>
                <CloudServerOutlined style={{ fontSize: 48, color: '#bbb' }} />
                <Paragraph type="secondary" style={{ marginTop: 16 }}>
                  点击上方按钮获取可用模型列表
                </Paragraph>
              </div>
            )}

            <Divider />

            <Space style={{ width: '100%', justifyContent: 'space-between' }}>
              <Button onClick={() => setCurrentStep(0)}>
                上一步
              </Button>
              <Button
                type="primary"
                onClick={handleSave}
                loading={isSaving}
                disabled={selectedModels.length === 0 || !defaultModel}
              >
                保存配置
              </Button>
            </Space>
          </>
        )}

        {currentStep === 2 && (
          <Result
            status="success"
            title="配置完成！"
            subTitle="您已成功配置 LLM 服务，现在可以开始使用小蜗牛了。"
            extra={[
              <Button type="primary" key="start" onClick={onComplete}>
                开始使用
              </Button>,
            ]}
          />
        )}
      </Card>
    </div>
  );
}