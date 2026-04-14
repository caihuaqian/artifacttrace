//! Settings Page
//!
//! Main settings page with tabs for workspace and agent configuration
//! Supports URL hash navigation: /settings#workspace or /settings#agents

import { useState, useEffect } from 'react';
import { Tabs } from 'antd';
import { SettingOutlined, TeamOutlined } from '@ant-design/icons';
import { useLocation, useNavigate } from 'react-router-dom';
import { useTranslation } from 'react-i18next';
import WorkspaceSettings from '../components/settings/WorkspaceSettings';
import AgentsSettings from '../components/settings/AgentsSettings';

export default function SettingsPage() {
  const location = useLocation();
  const navigate = useNavigate();
  const { t } = useTranslation();

  // Get initial tab from URL hash, default to 'workspace'
  const getTabFromHash = () => {
    const hash = location.hash.replace('#', '');
    if (hash === 'workspace' || hash === 'agents') {
      return hash;
    }
    return 'workspace';
  };

  const [activeKey, setActiveKey] = useState<string>(getTabFromHash());

  // Update tab when URL hash changes (e.g., browser back/forward)
  useEffect(() => {
    const newTab = getTabFromHash();
    if (newTab !== activeKey) {
      setActiveKey(newTab);
    }
  }, [location.hash]);

  // Handle tab change: update URL hash
  const handleTabChange = (key: string) => {
    setActiveKey(key);
    navigate(`${location.pathname}#${key}`, { replace: true });
  };

  const items = [
    {
      key: 'workspace',
      label: (
        <span>
          <SettingOutlined />
          {t('settings.workspace')}
        </span>
      ),
      children: <WorkspaceSettings />,
    },
    {
      key: 'agents',
      label: (
        <span>
          <TeamOutlined />
          {t('settings.agents')}
        </span>
      ),
      children: <AgentsSettings />,
    },
  ];

  return (
    <div style={{ height: '100%', overflow: 'auto' }}>
      <Tabs
        activeKey={activeKey}
        onChange={handleTabChange}
        items={items}
        style={{ padding: '0 16px' }}
      />
    </div>
  );
}