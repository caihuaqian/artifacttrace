//! Model Provider Form Component
//!
//! Display and edit model providers
//! Uses forwardRef to expose handleAddProvider for external button
//! Fetches available models from provider API

import { useState, forwardRef, useImperativeHandle } from 'react';
import {
  Collapse,
  Button,
  Space,
  Tag,
  Modal,
  Form,
  Input,
  Select,
  InputNumber,
  Switch,
  message,
  Alert,
} from 'antd';
import { EditOutlined, DeleteOutlined, PlusOutlined, ReloadOutlined, LoadingOutlined } from '@ant-design/icons';
import type { ModelProvider, ModelDefinition } from '../../types/settings';

interface Props {
  providers: Record<string, ModelProvider>;
  onSave: (name: string, provider: ModelProvider) => Promise<boolean>;
  onDelete: (name: string) => Promise<boolean>;
}

/// Exposed methods for parent component
export interface ModelProviderFormRef {
  handleAddProvider: () => void;
  handleAddProviderWithValues: (values: { provider_name: string; api_type: string; api_key: string; base_url: string }) => void;
}

/// Model info from API
interface RemoteModelInfo {
  id: string;
  name?: string;
}

const ModelProviderForm = forwardRef<ModelProviderFormRef, Props>(
  function ModelProviderForm({ providers, onSave, onDelete }, ref) {
    const [editingProvider, setEditingProvider] = useState<string | null>(null);
    const [isModalOpen, setIsModalOpen] = useState(false);
    const [form] = Form.useForm();
    const [modelForm] = Form.useForm();
    const [editingModel, setEditingModel] = useState<ModelDefinition | null>(null);
    const [isModelModalOpen, setIsModelModalOpen] = useState(false);
    const [currentProviderModels, setCurrentProviderModels] = useState<ModelDefinition[]>([]);
    /// Store current provider's api type for model inheritance
    const [currentProviderApi, setCurrentProviderApi] = useState<string>('');
    /// Remote models fetched from API
    const [remoteModels, setRemoteModels] = useState<RemoteModelInfo[]>([]);
    const [isLoadingModels, setIsLoadingModels] = useState(false);
    const [modelLoadError, setModelLoadError] = useState<string | null>(null);

    /// Expose method to parent via ref
    useImperativeHandle(ref, () => ({
      handleAddProvider,
      handleAddProviderWithValues,
    }), []);

    /// Handle add new provider
    const handleAddProvider = () => {
      form.resetFields();
      setCurrentProviderModels([]);
      setCurrentProviderApi('');
      setRemoteModels([]);
      setEditingProvider(null);
      setIsModalOpen(true);
    };

    /// Handle add new provider with preset values (OAuth flow)
    const handleAddProviderWithValues = (values: { provider_name: string; api_type: string; api_key: string; base_url: string }) => {
      form.resetFields();
      form.setFieldsValue({
        name: values.provider_name,
        baseUrl: values.base_url,
        apiKey: values.api_key,
        api: values.api_type,
      });
      setCurrentProviderModels([]);
      setCurrentProviderApi(values.api_type);
      setRemoteModels([]);
      setEditingProvider(null);
      setIsModalOpen(true);
    };

    // Handle edit provider
    const handleEditProvider = (name: string) => {
      const provider = providers[name];
      if (provider) {
        form.setFieldsValue({
          name,
          baseUrl: provider.baseUrl,
          apiKey: provider.apiKey,
          api: provider.api,
        });
        /// Store provider api for model inheritance
        setCurrentProviderApi(provider.api);
        setCurrentProviderModels(provider.models);
        setRemoteModels([]);
        setEditingProvider(name);
        setIsModalOpen(true);
      }
    };

    // Handle save provider
    const handleSaveProvider = async () => {
      const values = await form.validateFields();

      const provider: ModelProvider = {
        baseUrl: values.baseUrl,
        apiKey: values.apiKey,
        api: values.api,
        models: currentProviderModels.map(m => ({
          id: m.id,
          name: m.name,
          api: values.api,  /// Model api inherits from provider
          reasoning: m.reasoning,
          input: m.input,
          cost: m.cost,
          contextWindow: m.contextWindow,
          maxTokens: m.maxTokens,
        })),
      };

      const success = await onSave(values.name, provider);
      if (success) {
        message.success('Provider saved');
        setIsModalOpen(false);
        setEditingProvider(null);
      }
    };

    // Handle delete provider
    const handleDeleteProvider = async (name: string) => {
      Modal.confirm({
        title: 'Delete Provider',
        content: `Are you sure you want to delete "${name}"?`,
        onOk: async () => {
          const success = await onDelete(name);
          if (success) {
            message.success('Provider deleted');
          }
        },
      });
    };

    /// Fetch models from provider API
    const fetchModels = async () => {
      const baseUrl = form.getFieldValue('baseUrl');
      const apiKey = form.getFieldValue('apiKey');

      if (!baseUrl || !apiKey) {
        setModelLoadError('请先填写 Base URL 和 API Key');
        return;
      }

      setIsLoadingModels(true);
      setModelLoadError(null);

      try {
        /// 通过后端代理请求，避免跨域问题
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

        const models: RemoteModelInfo[] = (data.models || []).map((m: any) => ({
          id: m.id,
          name: m.name || m.id,
        }));

        setRemoteModels(models);
        message.success(`获取到 ${models.length} 个模型`);
      } catch (err) {
        const errMsg = err instanceof Error ? err.message : String(err);
        setModelLoadError(`获取模型列表失败: ${errMsg}`);
      } finally {
        setIsLoadingModels(false);
      }
    };

    // Handle add model
    const handleAddModel = () => {
      setEditingModel(null);
      modelForm.resetFields();
      setModelLoadError(null);
      setIsModelModalOpen(true);
    };

    // Handle edit model
    const handleEditModel = (model: ModelDefinition) => {
      setEditingModel(model);
      modelForm.setFieldsValue({
        id: model.id,
        name: model.name,
        reasoning: model.reasoning || false,
        contextWindow: model.contextWindow,
        maxTokens: model.maxTokens,
      });
      setIsModelModalOpen(true);
    };

    // Handle save model
    const handleSaveModel = async () => {
      const values = await modelForm.validateFields();

      /// Use current provider's api for model
      const providerApi = currentProviderApi || form.getFieldValue('api') || 'openai-completions';

      const model: ModelDefinition = {
        id: values.id,
        name: values.name || values.id,
        api: providerApi,  /// Model api inherits from provider
        reasoning: values.reasoning || false,
        input: ['text'],
        cost: { input: 0, output: 0 },
        contextWindow: values.contextWindow,
        maxTokens: values.maxTokens,
      };

      if (editingModel) {
        // Update existing model
        setCurrentProviderModels((models) =>
          models.map((m) => (m.id === editingModel.id ? model : m))
        );
      } else {
        // Add new model
        setCurrentProviderModels((models) => [...models, model]);
      }

      setIsModelModalOpen(false);
      setEditingModel(null);
    };

    // Handle delete model
    const handleDeleteModel = (modelId: string) => {
      setCurrentProviderModels((models) => models.filter((m) => m.id !== modelId));
    };

    /// Add models from remote list
    const handleAddSelectedRemoteModels = (selectedIds: string[]) => {
      const providerApi = currentProviderApi || form.getFieldValue('api') || 'openai-completions';

      const newModels: ModelDefinition[] = selectedIds.map(id => {
        const remoteModel = remoteModels.find(m => m.id === id);
        return {
          id,
          name: remoteModel?.name || id,
          api: providerApi,
          reasoning: false,
          input: ['text'],
          cost: { input: 0, output: 0 },
          contextWindow: 128000,
          maxTokens: 8192,
        };
      });

      /// Add to current models (avoid duplicates)
      setCurrentProviderModels((models) => {
        const existingIds = models.map(m => m.id);
        const toAdd = newModels.filter(m => !existingIds.includes(m.id));
        return [...models, ...toAdd];
      });

      message.success(`添加了 ${newModels.length} 个模型`);
    };

    const providerEntries = Object.entries(providers);

    return (
      <>
        {providerEntries.length === 0 ? (
          <div style={{ color: '#999', textAlign: 'center', padding: '24px' }}>
            No model providers configured. Click "Add Provider" to add one.
          </div>
        ) : (
          <Collapse
            accordion
            items={providerEntries.map(([name, provider]) => ({
              key: name,
              label: (
                <div style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'center' }}>
                  <span>
                    <strong>{name}</strong>
                    <Tag style={{ marginLeft: '8px' }}>{provider.api}</Tag>
                  </span>
                  <Space onClick={(e) => e.stopPropagation()}>
                    <Button
                      type="text"
                      size="small"
                      icon={<EditOutlined />}
                      onClick={() => handleEditProvider(name)}
                    />
                    <Button
                      type="text"
                      size="small"
                      danger
                      icon={<DeleteOutlined />}
                      onClick={() => handleDeleteProvider(name)}
                    />
                  </Space>
                </div>
              ),
              children: (
                <div>
                  <div style={{ marginBottom: '8px' }}>
                    <strong>Base URL:</strong> {provider.baseUrl}
                  </div>
                  <div style={{ marginBottom: '8px' }}>
                    <strong>Models:</strong> {provider.models.length}
                  </div>
                  <div>
                    <strong>Model IDs:</strong>{' '}
                    {provider.models.map((m) => m.id).join(', ') || 'None'}
                  </div>
                </div>
              ),
            }))}
          />
        )}

        {/* Provider Edit Modal */}
        <Modal
          title={editingProvider ? `Edit Provider: ${editingProvider}` : 'Add Provider'}
          open={isModalOpen}
          onOk={handleSaveProvider}
          onCancel={() => {
            setIsModalOpen(false);
            setEditingProvider(null);
          }}
          width={700}
        >
          <Form form={form} layout="vertical">
            <Form.Item
              label="Provider Name"
              name="name"
              rules={[{ required: true }]}
            >
              <Input disabled={!!editingProvider} placeholder="e.g., openai, anthropic" />
            </Form.Item>
            <Form.Item label="Base URL" name="baseUrl" rules={[{ required: true }]}>
              <Input placeholder="https://api.example.com/v1" />
            </Form.Item>
            <Form.Item label="API Key" name="apiKey" rules={[{ required: true }]}>
              <Input.Password
                placeholder="sk-..."
              />
            </Form.Item>
            <Form.Item label="API Type" name="api" rules={[{ required: true }]}>
              <Select
                options={[
                  { value: 'openai-completions', label: 'OpenAI Completions' },
                  { value: 'anthropic', label: 'Anthropic' },
                ]}
              />
            </Form.Item>
          </Form>

          {/* Models List */}
          <div style={{ marginTop: '16px' }}>
            <div style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'center', marginBottom: '8px' }}>
              <strong>Models ({currentProviderModels.length})</strong>
              <Space>
                <Button
                  size="small"
                  icon={isLoadingModels ? <LoadingOutlined /> : <ReloadOutlined />}
                  onClick={fetchModels}
                  loading={isLoadingModels}
                >
                  获取模型列表
                </Button>
                <Button size="small" icon={<PlusOutlined />} onClick={handleAddModel}>
                  手动添加
                </Button>
              </Space>
            </div>

            {/* Fetch models section */}
            {modelLoadError && (
              <Alert type="error" showIcon style={{ marginBottom: '8px' }} title={modelLoadError} />
            )}

            {remoteModels.length > 0 && (
              <div style={{ marginBottom: '8px' }}>
                <Select
                  mode="multiple"
                  style={{ width: '100%' }}
                  placeholder="从列表中选择要添加的模型"
                  onChange={handleAddSelectedRemoteModels}
                  options={remoteModels.map(m => ({
                    label: `${m.name || m.id} (${m.id})`,
                    value: m.id,
                  }))}
                  showSearch
                  optionFilterProp="label"
                />
              </div>
            )}

            {currentProviderModels.length === 0 ? (
              <div style={{ color: '#999', padding: '12px 0' }}>No models configured</div>
            ) : (
              <div style={{ maxHeight: '200px', overflow: 'auto' }}>
                {currentProviderModels.map((model) => (
                  <div
                    key={model.id}
                    style={{
                      display: 'flex',
                      justifyContent: 'space-between',
                      alignItems: 'center',
                      padding: '8px',
                      borderBottom: '1px solid #f0f0f0',
                    }}
                  >
                    <div>
                      <strong>{model.name}</strong>
                      <Tag style={{ marginLeft: '8px' }}>{model.id}</Tag>
                      {model.reasoning && <Tag color="blue">reasoning</Tag>}
                    </div>
                    <Space>
                      <Button
                        type="text"
                        size="small"
                        icon={<EditOutlined />}
                        onClick={() => handleEditModel(model)}
                      />
                      <Button
                        type="text"
                        size="small"
                        danger
                        icon={<DeleteOutlined />}
                        onClick={() => handleDeleteModel(model.id)}
                      />
                    </Space>
                  </div>
                ))}
              </div>
            )}
          </div>
        </Modal>

        {/* Model Edit Modal */}
        <Modal
          title={editingModel ? `Edit Model: ${editingModel.id}` : 'Add Model'}
          open={isModelModalOpen}
          onOk={handleSaveModel}
          onCancel={() => {
            setIsModelModalOpen(false);
            setEditingModel(null);
          }}
        >
          <Form form={modelForm} layout="vertical">
            <Form.Item label="Model ID" name="id" rules={[{ required: true }]}>
              <Input placeholder="e.g., gpt-4, claude-3-opus" disabled={!!editingModel} />
            </Form.Item>
            <Form.Item label="Display Name" name="name">
              <Input placeholder="GPT-4 (optional, defaults to ID)" />
            </Form.Item>
            {/* API Type inherits from provider, no need to set */}
            <Form.Item label="Reasoning" name="reasoning" valuePropName="checked">
              <Switch />
            </Form.Item>
            <Form.Item label="Context Window" name="contextWindow" rules={[{ required: true }]}>
              <InputNumber min={1} style={{ width: '100%' }} />
            </Form.Item>
            <Form.Item label="Max Tokens" name="maxTokens" rules={[{ required: true }]}>
              <InputNumber min={1} style={{ width: '100%' }} />
            </Form.Item>
          </Form>
        </Modal>
      </>
    );
  }
);

export default ModelProviderForm;