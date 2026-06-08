import { BrowserRouter, Routes, Route, useNavigate } from 'react-router-dom';
import { ConfigProvider, App as AntdApp, Spin, message } from 'antd';
import { useTranslation } from 'react-i18next';
import { QueryClient, QueryClientProvider } from '@tanstack/react-query';
import { DndProvider } from 'react-dnd';
import { HTML5Backend } from 'react-dnd-html5-backend';
import MainLayout from './layouts/MainLayout';
import TasksListPage from './pages/Tasks';
import TaskDetailPage from './pages/TaskDetail';
import AgentsPage from './pages/Agents';
import SettingsPage from './pages/Settings';
import ArtifactsPage from './pages/Artifacts';
import ArtifactDetailPage from './pages/ArtifactDetail';
import TracePage from './pages/Trace';
import DocsPage from './pages/Docs';
import TemplatesPage from './pages/Templates';
import MemoryPage from './pages/Memory';
import SetupWizard, { isSetupComplete } from './components/SetupWizard';
import { useSettingsStore } from './store/settingsStore';
import { useEffect, useState, useRef } from 'react';
import { getWsClient } from './services/ws';

// OAuth Provider Ready 事件处理器
function OAuthProviderReadyHandler() {
  const navigate = useNavigate();
  const { t } = useTranslation();
  const { loadSettings } = useSettingsStore();

  useEffect(() => {
    const unsubscribe = getWsClient().subscribe('oauth-provider-ready', (msg) => {
      console.log('[OAuth] Received oauth-provider-ready event:', msg.payload);
      const payload = msg.payload as {
        provider_name?: string;
        api_type?: string;
        api_key?: string;
        base_url?: string;
        user_id?: string;
      };
      const { provider_name, api_type, api_key, base_url, user_id } = payload || {};

      // 保存 OAuth Provider 信息到 sessionStorage，供 Settings 页面使用
      sessionStorage.setItem('oauth_provider_ready', JSON.stringify({
        provider_name,
        api_type,
        api_key,
        base_url,
        user_id,
      }));

      // 刷新 settings，更新 provider 列表
      loadSettings();

      // 显示提示
      message.success(t('oauth.providerReady', 'OAuth Provider ready! Please add it in Settings.'));

      // 导航到 Settings 页面
      navigate('/settings');
    });

    return () => unsubscribe();
  }, [navigate, t, loadSettings]);

  return null;
}

function AppContent() {
  const { t } = useTranslation();
  const { settings, isLoading, loadSettings } = useSettingsStore();
  const [showWizard, setShowWizard] = useState(false);
  const hasLoaded = useRef(false);

  // 加载设置（只加载一次）
  useEffect(() => {
    if (!hasLoaded.current) {
      hasLoaded.current = true;
      loadSettings();
    }
  }, [loadSettings]);

  // 判断是否需要显示配置向导
  useEffect(() => {
    if (!isLoading && settings && !showWizard) {
      if (!isSetupComplete(settings)) {
        setShowWizard(true);
      }
    }
  }, [isLoading, settings, showWizard]);

  // 加载中
  if (isLoading && !settings) {
    return (
      <div style={{
        height: '100vh',
        display: 'flex',
        alignItems: 'center',
        justifyContent: 'center',
      }}>
        <Spin size="large" description={t('common.loading')} />
      </div>
    );
  }

  // 显示配置向导
  if (showWizard) {
    return <SetupWizard onComplete={() => setShowWizard(false)} />;
  }

  // 显示主应用
  return (
    <BrowserRouter>
      <OAuthProviderReadyHandler />
      <Routes>
        <Route path="/" element={<MainLayout />}>
          <Route index element={<TasksListPage />} />
          <Route path="tasks" element={<TasksListPage />} />
          <Route path="tasks/:taskId" element={<TaskDetailPage />} />
          <Route path="artifacts" element={<ArtifactsPage />} />
          <Route path="artifacts/:id" element={<ArtifactDetailPage />} />
          <Route path="trace" element={<TracePage />} />
          <Route path="memory" element={<MemoryPage />} />
          <Route path="agents" element={<AgentsPage />} />
          <Route path="docs" element={<DocsPage />} />
          <Route path="templates" element={<TemplatesPage />} />
          <Route path="settings" element={<SettingsPage />} />
        </Route>
      </Routes>
    </BrowserRouter>
  );
}

// Create QueryClient instance
const queryClient = new QueryClient({
  defaultOptions: {
    queries: {
      staleTime: 5 * 60 * 1000, // 5 minutes
      retry: 1,
    },
  },
});

function App() {
  return (
    <QueryClientProvider client={queryClient}>
      <DndProvider backend={HTML5Backend}>
        <ConfigProvider
          theme={{
            token: {
              colorPrimary: '#1677ff',
            },
          }}
        >
          <AntdApp>
            <AppContent />
          </AntdApp>
        </ConfigProvider>
      </DndProvider>
    </QueryClientProvider>
  );
}

export default App;
