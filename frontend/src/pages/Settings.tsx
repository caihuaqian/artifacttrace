//! Settings Page
//!
//! Main settings page with four tabs:
//! - System Settings (系统设置)
//! - External Dependencies (外部依赖)
//! - Agent Settings (智能体设置)
//! - Subprocess (后台进程)
//! Supports URL hash navigation: /settings#system, /settings#dependencies, /settings#agents, /settings#subprocess

import { useState, useEffect } from 'react';
import { Tabs } from 'antd';
import { SettingOutlined, CloudServerOutlined, TeamOutlined, DesktopOutlined } from '@ant-design/icons';
import { useLocation, useNavigate } from 'react-router-dom';
import { useTranslation } from 'react-i18next';
import SystemSettings from '../components/settings/SystemSettings';
import DependenciesSettings from '../components/settings/DependenciesSettings';
import AgentsSettings from '../components/settings/AgentsSettings';
import SubprocessSettings from '../components/settings/SubprocessSettings';

export default function SettingsPage() {
  const location = useLocation();
  const navigate = useNavigate();
  const { t } = useTranslation();

  // Get initial tab from URL hash, default to 'system'
  const getTabFromHash = () => {
    const hash = location.hash.replace('#', '');
    if (hash === 'system' || hash === 'dependencies' || hash === 'agents' || hash === 'subprocess') {
      return hash;
    }
    return 'system';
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

  const tabLabels = [
    {
      key: 'system',
      label: (
        <span>
          <SettingOutlined />
          {t('settings.system', '系统设置')}
        </span>
      ),
    },
    {
      key: 'dependencies',
      label: (
        <span>
          <CloudServerOutlined />
          {t('settings.dependencies', '外部依赖')}
        </span>
      ),
    },
    {
      key: 'agents',
      label: (
        <span>
          <TeamOutlined />
          {t('settings.agents', '智能体设置')}
        </span>
      ),
    },
    {
      key: 'subprocess',
      label: (
        <span>
          <DesktopOutlined />
          {t('settings.subprocess', '后台进程')}
        </span>
      ),
    },
  ];

  const tabContents: Record<string, React.ReactNode> = {
    system: <SystemSettings />,
    dependencies: <DependenciesSettings />,
    agents: <AgentsSettings />,
    subprocess: <SubprocessSettings />,
  };

  return (
    <div style={{ height: '100%', display: 'flex', flexDirection: 'column', overflow: 'hidden' }}>
      <Tabs
        activeKey={activeKey}
        onChange={handleTabChange}
        items={tabLabels}
        style={{ flexShrink: 0, padding: '0 16px' }}
      />
      <div style={{ flex: 1, overflow: 'hidden' }}>
        {tabContents[activeKey]}
      </div>
    </div>
  );
}