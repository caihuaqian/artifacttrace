import { Outlet, useLocation, useNavigate } from 'react-router-dom';
import { Layout, Menu } from 'antd';
import {
  AppstoreOutlined,
  TeamOutlined,
  SettingOutlined,
  FileSearchOutlined,
  MenuUnfoldOutlined,
  MenuFoldOutlined,
  BookOutlined,
  CopyOutlined,
} from '@ant-design/icons';
import { useTranslation } from 'react-i18next';
import { useLayoutStore } from '../store/layoutStore';
import LanguageSwitch from '../components/LanguageSwitch';
import { BackgroundProcessesButton } from '../components/BackgroundProcessesButton';

const { Sider, Content } = Layout;

export default function MainLayout() {
  const { t } = useTranslation();
  const location = useLocation();
  const navigate = useNavigate();
  const sidebarCollapsed = useLayoutStore((state) => state.sidebarCollapsed);
  const toggleSidebar = useLayoutStore((state) => state.toggleSidebar);

  const menuItems = [
    {
      key: '/tasks',
      icon: <AppstoreOutlined />,
      label: t('nav.tasks'),
    },
    {
      key: '/artifacts',
      icon: <FileSearchOutlined />,
      label: t('nav.artifacts'),
    },
    {
      key: '/agents',
      icon: <TeamOutlined />,
      label: t('nav.agents'),
    },
    {
      key: '/docs',
      icon: <BookOutlined />,
      label: t('nav.docs'),
    },
    {
      key: '/templates',
      icon: <CopyOutlined />,
      label: t('nav.templates'),
    },
    {
      key: '/settings',
      icon: <SettingOutlined />,
      label: t('nav.settings'),
    },
  ];

  const handleMenuClick = ({ key }: { key: string }) => {
    navigate(key);
  };

  // Get current selected key from path
  const selectedKey = location.pathname === '/' ? '/tasks' : location.pathname;

  return (
    <Layout style={{ height: '100vh', overflow: 'hidden' }}>
      <Sider
        width={200}
        collapsedWidth={60}
        collapsed={sidebarCollapsed}
        style={{
          background: '#F6F7F7',
          borderRight: '1px solid #f0f0f0',
          overflow: 'hidden',
        }}
        theme="light"
      >
        {/* Custom flex container to handle height properly */}
        <div style={{
          height: '100%',
          display: 'flex',
          flexDirection: 'column',
        }}>
          {/* Header */}
          <div
            style={{
              padding: sidebarCollapsed ? '12px' : '16px',
              borderBottom: '1px solid #f0f0f0',
              display: 'flex',
              alignItems: 'center',
              justifyContent: sidebarCollapsed ? 'center' : 'flex-start',
              flexShrink: 0,
            }}
          >
            <img
              src={sidebarCollapsed ? "/fav.png" : "/banner.png"}
              alt="ArtifactTrace"
              style={{
                width: sidebarCollapsed ? '32px' : '100%',
                maxWidth: sidebarCollapsed ? '32px' : '168px',
                height: 'auto',
                cursor: 'pointer',
              }}
              onClick={toggleSidebar}
              title={sidebarCollapsed ? t('common.expandMenu') : t('common.collapseMenu')}
            />
          </div>

          {/* Menu - scrollable if needed */}
          <div style={{ flex: 1, overflow: 'auto', marginTop: '8px' }}>
            <Menu
              mode="inline"
              selectedKeys={[selectedKey]}
              items={menuItems}
              onClick={handleMenuClick}
              style={{ borderRight: 0 }}
            />
          </div>

          {/* Bottom buttons - fixed at bottom */}
          <div
            style={{
              flexShrink: 0,
              borderTop: '1px solid #f0f0f0',
            }}
          >
            {/* 全局后台进程入口（跨 task，防泄露） */}
            <BackgroundProcessesButton />
            {/* Language switch */}
            <div style={{
              padding: '8px',
              display: 'flex',
              justifyContent: 'center',
              borderBottom: '1px solid #f0f0f0',
            }}>
              <LanguageSwitch />
            </div>
            {/* Toggle sidebar */}
            <div style={{
              padding: '8px',
              display: 'flex',
              justifyContent: 'center',
            }}>
              <button
                onClick={toggleSidebar}
                style={{
                  background: 'transparent',
                  border: 'none',
                  cursor: 'pointer',
                  fontSize: '16px',
                  color: '#666',
                  display: 'flex',
                  alignItems: 'center',
                  justifyContent: 'center',
                  padding: '4px',
                }}
                title={sidebarCollapsed ? t('common.expandMenu') : t('common.collapseMenu')}
              >
                {sidebarCollapsed ? <MenuUnfoldOutlined /> : <MenuFoldOutlined />}
              </button>
            </div>
          </div>
        </div>
      </Sider>
      <Layout style={{ overflow: 'hidden' }}>
        <Content
          style={{
            background: '#f5f5f5',
            height: '100%',
            overflow: 'hidden',
          }}
        >
          <Outlet />
        </Content>
      </Layout>
    </Layout>
  );
}