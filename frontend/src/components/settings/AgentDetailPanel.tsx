//! Agent Detail Panel
//!
//! Edit agent configuration

import { useEffect } from 'react';
import {
  Form,
  Input,
  Select,
  Button,
  Divider,
  Space,
  App,
  Popconfirm,
} from 'antd';
import { SaveOutlined, DeleteOutlined, SmileOutlined } from '@ant-design/icons';
import { useSettingsStore } from '../../store/settingsStore';
import ToolPermissionsEditor from './ToolPermissionsEditor';
import type { Agent, ToolPermissions } from '../../services/api';

//! Random emoji candidates for avatar
const RANDOM_EMOJIS = [
  '🤖', '🦄', '🦊', '🐱', '🐶', '🐼', '🐨', '🦁', '🐯', '🐸',
  '🐵', '🐔', '🐧', '🦋', '🦀', '🐙', '🦈', '🐳', '🦜', '🦩',
  '🌟', '⭐', '🔥', '💎', '🎯', '🚀', '💡', '🎭', '🎨', '🎪',
  '👨‍💻', '👩‍💻', '🧙', '🧝', '🧛', '🧟', '👨‍🔬', '👩‍🔬', '🤠', '🥷',
  '🦸', '🦹', '👽', '🤴', '👸', '🧑‍🚀', '🧑‍🎨', '🧑‍🔧', '🧑‍🍳', '🧑‍💼',
];

//! Get a random emoji
function getRandomEmoji(): string {
  return RANDOM_EMOJIS[Math.floor(Math.random() * RANDOM_EMOJIS.length)];
}

interface Props {
  agent: Agent;
}

export default function AgentDetailPanel({ agent }: Props) {
  const { message } = App.useApp();
  const { settings, updateAgent, deleteAgent, isSaving } = useSettingsStore();
  const [form] = Form.useForm();

  // Initialize form with agent data
  useEffect(() => {
    form.setFieldsValue({
      name: agent.name,
      description: agent.description || '',
      avatar: agent.avatar || '',
      defaultModel: agent.defaultModel || '',
    });
  }, [agent, form]);

  // Get all models for selector
  const allModels = settings
    ? Object.entries(settings.modelProviders).flatMap(([providerName, provider]) =>
        provider.models.map((model) => ({
          value: `${providerName}/${model.id}`,
          label: `${providerName}/${model.name}`,
        }))
      )
    : [];

  // Handle save
  const handleSave = async (values: any) => {
    const success = await updateAgent({
      agent_id: agent.id,
      name: values.name,
      description: values.description || undefined,
      avatar: values.avatar || undefined,
      default_model: values.defaultModel || undefined,
    });

    if (success) {
      message.success('Agent saved');
    }
  };

  // Handle delete
  const handleDelete = async () => {
    const success = await deleteAgent(agent.id);
    if (success) {
      message.success('Agent deleted');
    }
  };

  // Handle tool permissions change
  const handlePermissionsChange = async (
    mode: ToolPermissions['mode'],
    allowed: string[],
    denied: string[]
  ) => {
    const success = await updateAgent({
      agent_id: agent.id,
      tool_permissions: {
        mode,
        allowed,
        denied,
      },
    });

    if (success) {
      message.success('Permissions updated');
    }
  };

  return (
    <div style={{ maxWidth: '800px', padding: '16px' }}>
      <Form
        form={form}
        layout="vertical"
        onFinish={handleSave}
      >
        {/* Basic Info */}
        <Divider plain>Basic Info</Divider>

        <Form.Item label="ID">
          <Input value={agent.id} disabled />
        </Form.Item>

        <Form.Item label="Name" name="name" rules={[{ required: true }]}>
          <Input />
        </Form.Item>

        <Form.Item label="Description" name="description">
          <Input.TextArea rows={2} />
        </Form.Item>

        <div style={{ marginBottom: 24 }}>
          <label style={{ display: 'block', marginBottom: 8, color: 'var(--text-primary)', fontSize: 14 }}>
            Avatar (emoji)
          </label>
          <Space.Compact style={{ width: 'auto', display: 'flex', alignItems: 'stretch' }}>
            <Form.Item name="avatar" noStyle style={{ margin: 0 }}>
              <Input maxLength={4} style={{ width: '120px' }} />
            </Form.Item>
            <Button
              icon={<SmileOutlined />}
              onClick={() => {
                form.setFieldValue('avatar', getRandomEmoji());
              }}
            >
              Random
            </Button>
          </Space.Compact>
        </div>

        {/* Model Configuration */}
        <Divider>Model Configuration</Divider>

        <Form.Item label="Default Model" name="defaultModel">
          <Select
            placeholder="Select default model"
            allowClear
            showSearch
            optionFilterProp="label"
            options={allModels}
          />
        </Form.Item>

        {/* Tool Permissions */}
        <Divider>Tool Permissions</Divider>

        <ToolPermissionsEditor
          permissions={agent.toolPermissions}
          onChange={handlePermissionsChange}
        />

        {/* Actions */}
        <Divider />

        <Space>
          <Button
            type="primary"
            htmlType="submit"
            icon={<SaveOutlined />}
            loading={isSaving}
          >
            Save Agent
          </Button>

          <Popconfirm
            title="Delete this agent?"
            description="This action cannot be undone."
            onConfirm={handleDelete}
            okText="Delete"
            okButtonProps={{ danger: true }}
          >
            <Button danger icon={<DeleteOutlined />}>
              Delete Agent
            </Button>
          </Popconfirm>
        </Space>
      </Form>
    </div>
  );
}