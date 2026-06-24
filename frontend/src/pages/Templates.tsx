//! Templates page - 模板管理页面
//!
//! 功能:
//! - 两个 Tab: Task Templates 和 Skills
//! - Task Templates: 管理 workspace/templates/tasks/ 目录下的 TASK.md
//! - Skills: 管理 workspace/skills/ 目录下的 SKILL.md
//! - 搜索过滤
//! - 卡片列表展示
//! - 创建/编辑/删除模板

import { useState, useEffect, useMemo } from 'react';
import { useTranslation } from 'react-i18next';
import { Tabs, Card, Button, Input, Modal, Form, message, Empty, Spin, Popconfirm } from 'antd';
import { PlusOutlined, SearchOutlined, EditOutlined, DeleteOutlined, CopyOutlined, ToolOutlined, ReloadOutlined } from '@ant-design/icons';
import { templatesList, templatesGet, templatesCreate, templatesUpdate, templatesDelete, skillsList } from '../services/api';
import type { TaskTemplateSummary, TaskTemplate, SkillSummary } from '../services/api';

/// Task Template Card component
function TaskTemplateCard({ template, onEdit, onDelete }: {
  template: TaskTemplateSummary;
  onEdit: () => void;
  onDelete: () => void;
}) {
  const { t } = useTranslation();

  return (
    <Card
      size="small"
      style={{
        height: '100%',
        border: '1px solid var(--separator)',
        display: 'flex',
        flexDirection: 'column',
      }}
      styles={{
        body: {
          padding: '12px 16px',
          flex: 1,
          display: 'flex',
          flexDirection: 'column',
        }
      }}
    >
      <Card.Meta
        title={template.name}
        description={template.description || t('templates.templateDescription')}
      />
      <div style={{
        marginTop: 8,
        fontSize: 12,
        color: 'var(--text-tertiary)',
        flex: 1,
      }}>
        ID: {template.id}
      </div>
      {/* Buttons at the bottom */}
      <div style={{
        marginTop: 'auto',
        paddingTop: 12,
        display: 'flex',
        gap: 8,
        borderTop: '1px solid var(--separator)',
      }}>
        <Button
          type="text"
          size="small"
          icon={<EditOutlined />}
          onClick={onEdit}
        >
          {t('templates.editTemplate')}
        </Button>
        <Popconfirm
          title={t('templates.deleteConfirmTitle')}
          description={t('templates.deleteConfirmContent', { name: template.name })}
          onConfirm={onDelete}
          okText={t('common.confirm')}
          cancelText={t('common.cancel')}
        >
          <Button
            type="text"
            size="small"
            danger
            icon={<DeleteOutlined />}
          >
            {t('templates.deleteTemplate')}
          </Button>
        </Popconfirm>
      </div>
    </Card>
  );
}

/// Skill Card component
function SkillCard({ skill }: {
  skill: SkillSummary;
}) {
  const { t } = useTranslation();

  return (
    <Card
      size="small"
      style={{
        height: '100%',
        border: '1px solid var(--separator)',
      }}
      styles={{
        body: { padding: '12px 16px' }
      }}
    >
      <Card.Meta
        avatar={<ToolOutlined style={{ fontSize: 24, color: 'var(--accent)' }} />}
        title={skill.name}
        description={skill.description || t('templates.templateDescription')}
      />
      <div style={{
        marginTop: 8,
        fontSize: 12,
        color: 'var(--text-tertiary)',
      }}>
        ID: {skill.skill_id}
      </div>
    </Card>
  );
}

/// Create/Edit Template Modal
function TemplateModal({ visible, template, onClose, onSubmit }: {
  visible: boolean;
  template: TaskTemplate | null;
  onClose: () => void;
  onSubmit: (values: {
    id: string;
    name: string;
    description?: string;
    context: string[];
    skills: string[];
    artifacts: string[];
  }) => Promise<void>;
}) {
  const { t } = useTranslation();
  const [form] = Form.useForm();
  const [loading, setLoading] = useState(false);
  const isEdit = template !== null;

  useEffect(() => {
    if (visible) {
      if (template) {
        form.setFieldsValue({
          id: template.id,
          name: template.name,
          description: template.description,
          context: template.context || [],
          skills: template.skills || [],
          artifacts: template.artifacts || [],
        });
      } else {
        form.resetFields();
      }
    }
  }, [visible, template, form]);

  const handleSubmit = async () => {
    try {
      const values = await form.validateFields();
      setLoading(true);
      await onSubmit(values);
      setLoading(false);
      onClose();
    } catch (err) {
      setLoading(false);
      console.error('Form validation failed:', err);
    }
  };

  return (
    <Modal
      title={isEdit ? t('templates.editTemplate') : t('templates.createTemplate')}
      open={visible}
      onCancel={onClose}
      onOk={handleSubmit}
      confirmLoading={loading}
      width={600}
    >
      <Form
        form={form}
        layout="vertical"
      >
        <Form.Item
          name="id"
          label={t('templates.templateId')}
          rules={[{ required: true, message: 'Template ID is required' }]}
        >
          <Input
            placeholder={t('templates.idPlaceholder')}
            disabled={isEdit}
          />
        </Form.Item>

        <Form.Item
          name="name"
          label={t('templates.templateName')}
          rules={[{ required: true, message: 'Name is required' }]}
        >
          <Input placeholder={t('templates.namePlaceholder')} />
        </Form.Item>

        <Form.Item
          name="description"
          label={t('templates.templateDescription')}
        >
          <Input.TextArea placeholder={t('templates.descriptionPlaceholder')} rows={3} />
        </Form.Item>

        <Form.Item
          name="context"
          label={t('templates.context')}
        >
          <Form.List name="context">
            {(fields, { add, remove }) => (
              <>
                {fields.map(({ key, name, ...restField }) => (
                  <div key={key} style={{ display: 'flex', gap: 8, marginBottom: 8 }}>
                    <Form.Item
                      {...restField}
                      name={name}
                      style={{ flex: 1, marginBottom: 0 }}
                    >
                      <Input />
                    </Form.Item>
                    <Button
                      type="text"
                      danger
                      icon={<DeleteOutlined />}
                      onClick={() => remove(name)}
                    />
                  </div>
                ))}
                <Button type="dashed" onClick={() => add()} block icon={<PlusOutlined />}>
                  {t('templates.addContext')}
                </Button>
              </>
            )}
          </Form.List>
        </Form.Item>

        <Form.Item
          name="skills"
          label={t('templates.skills')}
        >
          <Form.List name="skills">
            {(fields, { add, remove }) => (
              <>
                {fields.map(({ key, name, ...restField }) => (
                  <div key={key} style={{ display: 'flex', gap: 8, marginBottom: 8 }}>
                    <Form.Item
                      {...restField}
                      name={name}
                      style={{ flex: 1, marginBottom: 0 }}
                    >
                      <Input />
                    </Form.Item>
                    <Button
                      type="text"
                      danger
                      icon={<DeleteOutlined />}
                      onClick={() => remove(name)}
                    />
                  </div>
                ))}
                <Button type="dashed" onClick={() => add()} block icon={<PlusOutlined />}>
                  {t('templates.addSkill')}
                </Button>
              </>
            )}
          </Form.List>
        </Form.Item>

        <Form.Item
          name="artifacts"
          label={t('templates.artifacts')}
        >
          <Form.List name="artifacts">
            {(fields, { add, remove }) => (
              <>
                {fields.map(({ key, name, ...restField }) => (
                  <div key={key} style={{ display: 'flex', gap: 8, marginBottom: 8 }}>
                    <Form.Item
                      {...restField}
                      name={name}
                      style={{ flex: 1, marginBottom: 0 }}
                    >
                      <Input />
                    </Form.Item>
                    <Button
                      type="text"
                      danger
                      icon={<DeleteOutlined />}
                      onClick={() => remove(name)}
                    />
                  </div>
                ))}
                <Button type="dashed" onClick={() => add()} block icon={<PlusOutlined />}>
                  {t('templates.addArtifact')}
                </Button>
              </>
            )}
          </Form.List>
        </Form.Item>
      </Form>
    </Modal>
  );
}

export default function TemplatesPage() {
  const { t } = useTranslation();
  const [activeTab, setActiveTab] = useState('templates');

  // Task Templates state
  const [templates, setTemplates] = useState<TaskTemplateSummary[]>([]);
  const [templatesLoading, setTemplatesLoading] = useState(true);
  const [templatesError, setTemplatesError] = useState<string | null>(null);
  const [templatesSearch, setTemplatesSearch] = useState('');

  // Skills state
  const [skills, setSkills] = useState<SkillSummary[]>([]);
  const [skillsLoading, setSkillsLoading] = useState(true);
  const [skillsError, setSkillsError] = useState<string | null>(null);
  const [skillsSearch, setSkillsSearch] = useState('');

  // Modal state
  const [modalVisible, setModalVisible] = useState(false);
  const [editingTemplate, setEditingTemplate] = useState<TaskTemplate | null>(null);

  // Load templates
  const loadTemplates = async () => {
    setTemplatesLoading(true);
    setTemplatesError(null);
    try {
      const list = await templatesList(templatesSearch);
      setTemplates(list);
    } catch (err) {
      setTemplatesError(t('templates.loadFailed'));
      console.error('Failed to load templates:', err);
    } finally {
      setTemplatesLoading(false);
    }
  };

  // Load skills
  const loadSkills = async () => {
    setSkillsLoading(true);
    setSkillsError(null);
    try {
      const list = await skillsList(skillsSearch);
      setSkills(list);
    } catch (err) {
      setSkillsError(t('templates.loadFailed'));
      console.error('Failed to load skills:', err);
    } finally {
      setSkillsLoading(false);
    }
  };

  // Initial load
  useEffect(() => {
    loadTemplates();
    loadSkills();
  }, []);

  // Reload on search change
  useEffect(() => {
    loadTemplates();
  }, [templatesSearch]);

  useEffect(() => {
    loadSkills();
  }, [skillsSearch]);

  // Handle create template
  const handleCreateTemplate = () => {
    setEditingTemplate(null);
    setModalVisible(true);
  };

  // Handle edit template
  const handleEditTemplate = async (templateId: string) => {
    try {
      const template = await templatesGet(templateId);
      setEditingTemplate(template);
      setModalVisible(true);
    } catch (err) {
      message.error(t('templates.loadFailed'));
    }
  };

  // Handle delete template
  const handleDeleteTemplate = async (templateId: string) => {
    try {
      await templatesDelete(templateId);
      message.success(t('templates.deleteSuccess'));
      loadTemplates();
    } catch (err) {
      message.error(t('templates.deleteFailed'));
    }
  };

  // Handle submit template
  const handleSubmitTemplate = async (values: {
    id: string;
    name: string;
    description?: string;
    context: string[];
    skills: string[];
    artifacts: string[];
  }) => {
    try {
      if (editingTemplate) {
        await templatesUpdate(editingTemplate.id, {
          name: values.name,
          description: values.description || '',
          context: values.context,
          skills: values.skills,
          artifacts: values.artifacts,
        });
        message.success(t('templates.saveSuccess'));
      } else {
        await templatesCreate({
          template_id: values.id,
          name: values.name,
          description: values.description || '',
          context: values.context,
          skills: values.skills,
          artifacts: values.artifacts,
        });
        message.success(t('templates.createSuccess'));
      }
      loadTemplates();
    } catch (err) {
      message.error(editingTemplate ? t('templates.updateFailed') : t('templates.createFailed'));
      throw err;
    }
  };

  // Filtered templates
  const filteredTemplates = useMemo(() => {
    if (!templatesSearch.trim()) return templates;
    const query = templatesSearch.toLowerCase();
    return templates.filter(t =>
      t.id.toLowerCase().includes(query) ||
      t.name.toLowerCase().includes(query) ||
      (t.description && t.description.toLowerCase().includes(query))
    );
  }, [templates, templatesSearch]);

  // Filtered skills
  const filteredSkills = useMemo(() => {
    if (!skillsSearch.trim()) return skills;
    const query = skillsSearch.toLowerCase();
    return skills.filter(s =>
      s.skill_id.toLowerCase().includes(query) ||
      s.name.toLowerCase().includes(query) ||
      s.description.toLowerCase().includes(query)
    );
  }, [skills, skillsSearch]);

  const tabItems = [
    {
      key: 'templates',
      label: (
        <span>
          <CopyOutlined />
          {t('templates.taskTemplatesTab')}
        </span>
      ),
      children: (
        <div style={{ padding: 16 }}>
          {/* Header */}
          <div style={{
            display: 'flex',
            alignItems: 'center',
            justifyContent: 'space-between',
            marginBottom: 16,
          }}>
            <div style={{ display: 'flex', alignItems: 'center', gap: 8 }}>
              <span style={{ fontSize: 14, color: 'var(--text-secondary)' }}>
                {t('templates.totalTemplates', { count: filteredTemplates.length })}
              </span>
            </div>
            <div style={{ display: 'flex', alignItems: 'center', gap: 8 }}>
              <Button
                icon={<ReloadOutlined />}
                onClick={loadTemplates}
                loading={templatesLoading}
              >
                {t('common.refresh')}
              </Button>
              <Button
                type="primary"
                icon={<PlusOutlined />}
                onClick={handleCreateTemplate}
              >
                {t('templates.createTemplate')}
              </Button>
            </div>
          </div>

          {/* Search */}
          <Input
            placeholder={t('templates.searchPlaceholder')}
            prefix={<SearchOutlined />}
            value={templatesSearch}
            onChange={(e) => setTemplatesSearch(e.target.value)}
            style={{ marginBottom: 16, maxWidth: 300 }}
            allowClear
          />

          {/* Content */}
          {templatesLoading ? (
            <div style={{ textAlign: 'center', padding: 40 }}>
              <Spin />
            </div>
          ) : templatesError ? (
            <div style={{ textAlign: 'center', padding: 40, color: 'var(--system-red)' }}>
              {templatesError}
              <Button onClick={loadTemplates} style={{ marginTop: 16 }}>
                {t('common.retry')}
              </Button>
            </div>
          ) : filteredTemplates.length === 0 ? (
            <Empty
              description={templatesSearch ? t('templates.noMatchingTemplates') : t('templates.noTemplates')}
            />
          ) : (
            <div style={{
              display: 'grid',
              gridTemplateColumns: 'repeat(auto-fill, minmax(280px, 1fr))',
              gap: 16,
            }}>
              {filteredTemplates.map((template) => (
                <TaskTemplateCard
                  key={template.id}
                  template={template}
                  onEdit={() => handleEditTemplate(template.id)}
                  onDelete={() => handleDeleteTemplate(template.id)}
                />
              ))}
            </div>
          )}
        </div>
      ),
    },
    {
      key: 'skills',
      label: (
        <span>
          <ToolOutlined />
          {t('templates.skillsTab')}
        </span>
      ),
      children: (
        <div style={{ padding: 16 }}>
          {/* Header */}
          <div style={{
            display: 'flex',
            alignItems: 'center',
            justifyContent: 'space-between',
            marginBottom: 16,
          }}>
            <span style={{ fontSize: 14, color: 'var(--text-secondary)' }}>
              {t('templates.totalSkills', { count: filteredSkills.length })}
            </span>
            <Button
              icon={<ReloadOutlined />}
              onClick={loadSkills}
              loading={skillsLoading}
            >
              {t('common.refresh')}
            </Button>
          </div>

          {/* Search */}
          <Input
            placeholder={t('templates.searchPlaceholder')}
            prefix={<SearchOutlined />}
            value={skillsSearch}
            onChange={(e) => setSkillsSearch(e.target.value)}
            style={{ marginBottom: 16, maxWidth: 300 }}
            allowClear
          />

          {/* Content */}
          {skillsLoading ? (
            <div style={{ textAlign: 'center', padding: 40 }}>
              <Spin />
            </div>
          ) : skillsError ? (
            <div style={{ textAlign: 'center', padding: 40, color: 'var(--system-red)' }}>
              {skillsError}
              <Button onClick={loadSkills} style={{ marginTop: 16 }}>
                {t('common.retry')}
              </Button>
            </div>
          ) : filteredSkills.length === 0 ? (
            <Empty
              description={skillsSearch ? t('templates.noMatchingSkills') : t('templates.noSkills')}
            />
          ) : (
            <div style={{
              display: 'grid',
              gridTemplateColumns: 'repeat(auto-fill, minmax(280px, 1fr))',
              gap: 16,
            }}>
              {filteredSkills.map((skill) => (
                <SkillCard key={skill.skill_id} skill={skill} />
              ))}
            </div>
          )}
        </div>
      ),
    },
  ];

  return (
    <div style={{ height: '100%', overflow: 'auto' }}>
      <Tabs
        activeKey={activeTab}
        onChange={setActiveTab}
        items={tabItems}
        style={{ padding: '0 16px' }}
      />

      {/* Template Modal */}
      <TemplateModal
        visible={modalVisible}
        template={editingTemplate}
        onClose={() => {
          setModalVisible(false);
          setEditingTemplate(null);
        }}
        onSubmit={handleSubmitTemplate}
      />
    </div>
  );
}