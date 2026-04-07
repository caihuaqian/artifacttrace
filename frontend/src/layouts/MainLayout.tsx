import { Outlet, useLocation, useNavigate } from 'react-router-dom';
import { Layout, Menu } from 'antd';
import {
  AppstoreOutlined,
  TeamOutlined,
  SettingOutlined,
  FileSearchOutlined,
  MenuUnfoldOutlined,
  MenuFoldOutlined,
} from '@ant-design/icons';
import { useLayoutStore } from '../store/layoutStore';

const { Sider, Content } = Layout;

const menuItems = [
  {
    key: '/tasks',
    icon: <AppstoreOutlined />,
    label: 'Tasks',
  },
  {
    key: '/artifacts',
    icon: <FileSearchOutlined />,
    label: 'Artifacts',
  },
  {
    key: '/agents',
    icon: <TeamOutlined />,
    label: 'Agents',
  },
  {
    key: '/settings',
    icon: <SettingOutlined />,
    label: 'Settings',
  },
];

export default function MainLayout() {
  const location = useLocation();
  const navigate = useNavigate();
  const sidebarCollapsed = useLayoutStore((state) => state.sidebarCollapsed);
  const toggleSidebar = useLayoutStore((state) => state.toggleSidebar);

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
            title={sidebarCollapsed ? '展开菜单' : '收起菜单'}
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
        {/* Toggle button at bottom */}
        <div
          style={{
            position: 'absolute',
            bottom: 0,
            left: 0,
            right: 0,
            padding: '12px',
            display: 'flex',
            justifyContent: 'center',
            borderTop: '1px solid #f0f0f0',
          }}
        >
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
            title={sidebarCollapsed ? '展开菜单' : '收起菜单'}
          >
            {sidebarCollapsed ? <MenuUnfoldOutlined /> : <MenuFoldOutlined />}
          </button>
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