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
  DatabaseOutlined,
} from '@ant-design/icons';
import { useTranslation } from 'react-i18next';
import { useLayoutStore } from '../store/layoutStore';
import LanguageSwitch from '../components/LanguageSwitch';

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
      key: '/memory',
      icon: <DatabaseOutlined />,
      label: t('nav.memory'),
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
          overflow: 'auto',
        }}
        theme="light"
      >
        <div
          style={{
            padding: sidebarCollapsed ? '12px' : '16px',
            borderBottom: '1px solid #f0f0f0',
            display: 'flex',
            alignItems: 'center',
            justifyContent: sidebarCollapsed ? 'center' : 'flex-start',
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
        <Menu
          mode="inline"
          selectedKeys={[selectedKey]}
          items={menuItems}
          onClick={handleMenuClick}
          style={{
            borderRight: 0,
            marginTop: '8px',
          }}
        />
        {/* Bottom buttons - two rows */}
        <div
          style={{
            position: 'absolute',
            bottom: 0,
            left: 0,
            right: 0,
            borderTop: '1px solid #f0f0f0',
          }}
        >
          {/* Language switch - first row */}
          <div style={{
            padding: '8px',
            display: 'flex',
            justifyContent: 'center',
            borderBottom: '1px solid #f0f0f0',
          }}>
            <LanguageSwitch />
          </div>
          {/* Toggle sidebar - second row */}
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
