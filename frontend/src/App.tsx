import { BrowserRouter, Routes, Route } from 'react-router-dom';
import { ConfigProvider, App as AntdApp } from 'antd';
import MainLayout from './layouts/MainLayout';
import TasksListPage from './pages/Tasks';
import TaskDetailPage from './pages/TaskDetail';
import AgentsPage from './pages/Agents';
import SettingsPage from './pages/Settings';
import ArtifactsPage from './pages/Artifacts';
import ArtifactDetailPage from './pages/ArtifactDetail';
import TracePage from './pages/Trace';

function App() {
  return (
    <ConfigProvider
      theme={{
        token: {
          colorPrimary: '#1677ff',
        },
      }}
    >
      <AntdApp>
        <BrowserRouter>
          <Routes>
            <Route path="/" element={<MainLayout />}>
              <Route index element={<TasksListPage />} />
              <Route path="tasks" element={<TasksListPage />} />
              <Route path="tasks/:taskId" element={<TaskDetailPage />} />
              <Route path="artifacts" element={<ArtifactsPage />} />
              <Route path="artifacts/:id" element={<ArtifactDetailPage />} />
              <Route path="trace" element={<TracePage />} />
              <Route path="agents" element={<AgentsPage />} />
              <Route path="settings" element={<SettingsPage />} />
            </Route>
          </Routes>
        </BrowserRouter>
      </AntdApp>
    </ConfigProvider>
  );
}

export default App;