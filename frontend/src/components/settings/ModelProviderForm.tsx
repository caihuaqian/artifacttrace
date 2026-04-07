//! Model Provider Form Component
//!
//! Display and edit model providers

import { useState } from 'react';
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
} from 'antd';
import { EditOutlined, DeleteOutlined, PlusOutlined } from '@ant-design/icons';
import type { ModelProvider, ModelDefinition } from '../../types/settings';

interface Props {
  providers: Record<string, ModelProvider>;
  onSave: (name: string, provider: ModelProvider) => Promise<boolean>;
  onDelete: (name: string) => Promise<boolean>;
}

export default function ModelProviderForm({ providers, onSave, onDelete }: Props) {
  const [editingProvider, setEditingProvider] = useState<string | null>(null);
  const [isModalOpen, setIsModalOpen] = useState(false);
  const [form] = Form.useForm();
  const [modelForm] = Form.useForm();
  const [editingModel, setEditingModel] = useState<ModelDefinition | null>(null);
  const [isModelModalOpen, setIsModelModalOpen] = useState(false);
  const [currentProviderModels, setCurrentProviderModels] = useState<ModelDefinition[]>([]);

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
      setCurrentProviderModels(provider.models);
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
      models: currentProviderModels,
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

  // Handle add model
  const handleAddModel = () => {
    setEditingModel(null);
    modelForm.resetFields();
    setIsModelModalOpen(true);
  };

  // Handle edit model
  const handleEditModel = (model: ModelDefinition) => {
    setEditingModel(model);
    modelForm.setFieldsValue({
      id: model.id,
      name: model.name,
      api: model.api,
      reasoning: model.reasoning || false,
      contextWindow: model.contextWindow,
      maxTokens: model.maxTokens,
    });
    setIsModelModalOpen(true);
  };

  // Handle save model
  const handleSaveModel = async () => {
    const values = await modelForm.validateFields();
    const model: ModelDefinition = {
      id: values.id,
      name: values.name,
      api: values.api,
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

  const providerEntries = Object.entries(providers);

  if (providerEntries.length === 0) {
    return (
      <div style={{ color: '#999', textAlign: 'center', padding: '24px' }}>
        No model providers configured. Click "Add Provider" to add one.
      </div>
    );
  }

  return (
    <>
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
            <Input.Password placeholder="sk-..." />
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
            <strong>Models</strong>
            <Button size="small" icon={<PlusOutlined />} onClick={handleAddModel}>
              Add Model
            </Button>
          </div>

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
          <Form.Item label="Display Name" name="name" rules={[{ required: true }]}>
            <Input placeholder="GPT-4" />
          </Form.Item>
          <Form.Item label="API Type" name="api" rules={[{ required: true }]}>
            <Input placeholder="openai-completions" />
          </Form.Item>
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