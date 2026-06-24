//! Agents Settings Tab
//!
//! Manage agent configurations
//! Allows setting a default agent for task messaging

import { useEffect, useState } from 'react';
import { useTranslation } from 'react-i18next';
import {
  Card,
  Button,
  Input,
  Modal,
  Empty,
  Spin,
  Avatar,
  Tooltip,
} from 'antd';
import { PlusOutlined, UserOutlined, StarOutlined, StarFilled } from '@ant-design/icons';
import { useSettingsStore } from '../../store/settingsStore';
import { useDefaultAgentStore } from '../../store/defaultAgentStore';
import AgentDetailPanel from './AgentDetailPanel';

export default function AgentsSettings() {
  const { t } = useTranslation();
  const {
    agents,
    selectedAgentId,
    isLoading,
    isSaving,
    loadAgents,
    selectAgent,
    createAgent,
  } = useSettingsStore();

  const { defaultAgentId, setDefaultAgent, clearDefaultAgent } = useDefaultAgentStore();

  const [isCreateModalOpen, setIsCreateModalOpen] = useState(false);
  const [newAgentName, setNewAgentName] = useState('');
  const [newAgentDescription, setNewAgentDescription] = useState('');

  // Load agents on mount
  useEffect(() => {
    loadAgents();
  }, [loadAgents]);

  // Handle create agent
  const handleCreateAgent = async () => {
    if (!newAgentName.trim()) {
      return;
    }

    const agent = await createAgent(newAgentName.trim(), newAgentDescription.trim() || undefined);
    if (agent) {
      setIsCreateModalOpen(false);
      setNewAgentName('');
      setNewAgentDescription('');
    }
  };

  // Get selected agent
  const selectedAgent = agents.find((a) => a.id === selectedAgentId);

  if (isLoading && agents.length === 0) {
    return (
      <div style={{ display: 'flex', justifyContent: 'center', padding: '48px' }}>
        <Spin size="large" />
      </div>
    );
  }

  return (
    <div style={{ display: 'flex', height: '100%', gap: '16px', padding: '16px', overflow: 'auto' }}>
      {/* Agent List */}
      <Card
        title={t('settings.agentList')}
        style={{ width: '280px', flexShrink: 0 }}
        extra={
          <Button
            type="primary"
            icon={<PlusOutlined />}
            size="small"
            onClick={() => setIsCreateModalOpen(true)}
          />
        }
      >
        {agents.length === 0 ? (
          <Empty description={t('settings.noAgents')} style={{ padding: '24px 0' }} />
        ) : (
          <div style={{ display: 'flex', flexDirection: 'column', gap: '8px' }}>
            {agents.map((agent) => {
              const isDefault = defaultAgentId === agent.id;
              return (
                <div
                  key={agent.id}
                  onClick={() => selectAgent(agent.id)}
                  style={{
                    cursor: 'pointer',
                    padding: '12px',
                    borderRadius: '8px',
                    backgroundColor: selectedAgentId === agent.id ? '#e6f4ff' : 'transparent',
                    border: selectedAgentId === agent.id ? '1px solid #1677ff' : '1px solid transparent',
                    display: 'flex',
                    alignItems: 'center',
                    gap: '12px',
                  }}
                >
                  {agent.avatar ? (
                    <div style={{
                      width: 32,
                      height: 32,
                      borderRadius: '50%',
                      display: 'flex',
                      alignItems: 'center',
                      justifyContent: 'center',
                      fontSize: '20px',
                      background: '#f5f5f5',
                    }}>
                      {agent.avatar}
                    </div>
                  ) : (
                    <Avatar
                      style={{ backgroundColor: '#1677ff' }}
                      icon={<UserOutlined />}
                    />
                  )}
                  <div style={{ flex: 1, minWidth: 0 }}>
                    <div style={{ fontWeight: 500, overflow: 'hidden', textOverflow: 'ellipsis' }}>
                      {agent.name}
                    </div>
                    <div style={{ fontSize: '12px', color: '#999' }}>
                      {agent.defaultModel || t('settings.noDefaultModel')}
                    </div>
                  </div>
                  {/* Default agent star */}
                  <Tooltip title={isDefault ? t('settings.defaultAgentTooltip') : t('settings.setDefaultAgentTooltip')}>
                    <Button
                      type="text"
                      size="small"
                      icon={isDefault ? <StarFilled style={{ color: '#faad14' }} /> : <StarOutlined style={{ color: '#d9d9d9' }} />}
                      onClick={(e) => {
                        e.stopPropagation();
                        if (isDefault) {
                          clearDefaultAgent();
                        } else {
                          setDefaultAgent(agent.id);
                        }
                      }}
                      style={{ marginLeft: 'auto' }}
                    />
                  </Tooltip>
                </div>
              );
            })}
          </div>
        )}
      </Card>

      {/* Agent Detail */}
      <Card style={{ flex: 1, overflow: 'auto' }}>
        {selectedAgent ? (
          <AgentDetailPanel agent={selectedAgent} />
        ) : (
          <Empty
            description={t('settings.selectAgentToEdit')}
            style={{ padding: '48px 0' }}
          />
        )}
      </Card>

      {/* Create Agent Modal */}
      <Modal
        title={t('settings.createNewAgent')}
        open={isCreateModalOpen}
        onOk={handleCreateAgent}
        onCancel={() => {
          setIsCreateModalOpen(false);
          setNewAgentName('');
          setNewAgentDescription('');
        }}
        confirmLoading={isSaving}
        okButtonProps={{ disabled: !newAgentName.trim() }}
      >
        <div style={{ marginBottom: '16px' }}>
          <label style={{ display: 'block', marginBottom: '8px' }}>{t('settings.nameRequired')}</label>
          <Input
            value={newAgentName}
            onChange={(e) => setNewAgentName(e.target.value)}
            placeholder={t('settings.agentName')}
            autoFocus
          />
        </div>
        <div>
          <label style={{ display: 'block', marginBottom: '8px' }}>{t('settings.description')}</label>
          <Input.TextArea
            value={newAgentDescription}
            onChange={(e) => setNewAgentDescription(e.target.value)}
            placeholder={t('settings.descriptionOptional')}
            rows={3}
          />
        </div>
      </Modal>
    </div>
  );
}