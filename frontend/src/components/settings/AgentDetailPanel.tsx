//! Agent Detail Panel
//!
//! Edit agent configuration

import { useEffect } from 'react';
import { useTranslation } from 'react-i18next';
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
  const { t } = useTranslation();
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
      message.success(t('settings.agentSaved'));
    }
  };

  // Handle delete
  const handleDelete = async () => {
    const success = await deleteAgent(agent.id);
    if (success) {
      message.success(t('settings.agentDeleted'));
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
      message.success(t('settings.permissionsUpdated'));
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
        <Divider plain>{t('settings.basicInfo')}</Divider>

        <Form.Item label="ID">
          <Input value={agent.id} disabled />
        </Form.Item>

        <Form.Item label={t('settings.name')} name="name" rules={[{ required: true }]}>
          <Input />
        </Form.Item>

        <Form.Item label={t('settings.description')} name="description">
          <Input.TextArea rows={2} />
        </Form.Item>

        <div style={{ marginBottom: 24 }}>
          <label style={{ display: 'block', marginBottom: 8, color: 'var(--text-primary)', fontSize: 14 }}>
            {t('settings.avatarEmoji')}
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
              {t('settings.random')}
            </Button>
          </Space.Compact>
        </div>

        {/* Model Configuration */}
        <Divider>{t('settings.modelConfiguration')}</Divider>

        <Form.Item label={t('settings.defaultModel')} name="defaultModel">
          <Select
            placeholder={t('settings.selectDefaultModel')}
            allowClear
            showSearch
            optionFilterProp="label"
            options={allModels}
          />
        </Form.Item>

        {/* Tool Permissions */}
        <Divider>{t('settings.toolPermissions')}</Divider>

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
            {t('settings.saveAgent')}
          </Button>

          <Popconfirm
            title={t('settings.deleteConfirmTitle')}
            description={t('settings.deleteConfirmDesc')}
            onConfirm={handleDelete}
            okText={t('settings.deleteAgent')}
            okButtonProps={{ danger: true }}
          >
            <Button danger icon={<DeleteOutlined />}>
              {t('settings.deleteAgent')}
            </Button>
          </Popconfirm>
        </Space>
      </Form>
    </div>
  );
}