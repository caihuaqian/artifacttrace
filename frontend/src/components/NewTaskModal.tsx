//! New Task Modal - 新建任务对话框
//!
//! 功能:
//! - 输入任务名称
//! - 输入任务描述
//! - 选择任务模板

import { useEffect, useState } from 'react';
import { Modal, Form, Input, Select, message } from 'antd';
import { useTranslation } from 'react-i18next';
import { templatesList } from '../services/api';
import type { TaskTemplateSummary } from '../services/api';

interface NewTaskModalProps {
  visible: boolean;
  onClose: () => void;
  onSubmit: (title: string, templateId?: string, description?: string) => Promise<void>;
}

export default function NewTaskModal({ visible, onClose, onSubmit }: NewTaskModalProps) {
  const { t } = useTranslation();
  const [form] = Form.useForm();
  const [loading, setLoading] = useState(false);
  const [templates, setTemplates] = useState<TaskTemplateSummary[]>([]);
  const [templatesLoading, setTemplatesLoading] = useState(false);

  // 加载模板列表
  useEffect(() => {
    if (visible) {
      loadTemplates();
      form.resetFields();
    }
  }, [visible, form]);

  const loadTemplates = async () => {
    setTemplatesLoading(true);
    try {
      const list = await templatesList();
      setTemplates(list);
    } catch (err) {
      console.error('Failed to load templates:', err);
    } finally {
      setTemplatesLoading(false);
    }
  };

  const handleSubmit = async () => {
    try {
      const values = await form.validateFields();
      setLoading(true);
      await onSubmit(
        values.title,
        values.template_id || undefined,
        values.description || undefined
      );
      setLoading(false);
      onClose();
    } catch (err) {
      setLoading(false);
      if (err instanceof Error && err.message !== 'Validation failed') {
        message.error(t('tasks.createFailed'));
      }
    }
  };

  const templateOptions = [
    { value: '', label: t('tasks.noTemplate') },
    ...templates.map(t => ({
      value: t.id,
      label: t.description ? `${t.name} - ${t.description}` : t.name,
    })),
  ];

  return (
    <Modal
      title={t('tasks.createTitle')}
      open={visible}
      onCancel={onClose}
      onOk={handleSubmit}
      confirmLoading={loading}
      okText={t('common.create')}
      cancelText={t('common.cancel')}
      width={480}
    >
      <Form
        form={form}
        layout="vertical"
        requiredMark="optional"
      >
        <Form.Item
          name="title"
          label={t('tasks.taskName')}
          rules={[{ required: true, message: t('tasks.nameRequired') }]}
        >
          <Input placeholder={t('tasks.namePlaceholder')} autoFocus />
        </Form.Item>

        <Form.Item
          name="template_id"
          label={t('tasks.taskTemplate')}
        >
          <Select
            placeholder={t('tasks.selectTemplate')}
            options={templateOptions}
            loading={templatesLoading}
            allowClear
          />
        </Form.Item>

        <Form.Item
          name="description"
          label={t('tasks.taskDescription')}
        >
          <Input.TextArea
            placeholder={t('tasks.descriptionPlaceholder')}
            rows={3}
          />
        </Form.Item>
      </Form>
    </Modal>
  );
}