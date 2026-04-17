# Settings.md - 设置页面

## 概述

Settings 页面提供 Workspace 和 Agent 的配置管理，使用 Tab 布局。

---

## 页面布局

```
┌───────────────────────────────────────────────────────────────┐
│ Tabs: [Workspace Settings] [Agents Settings]                  │
├───────────────────────────────────────────────────────────────┤
│                                                               │
│  Tab Content Area                                             │
│                                                               │
│  Workspace Settings:                                          │
│  - API Keys 配置                                              │
│  - MCP Servers 配置                                           │
│  - 默认 Model 配置                                            │
│  - 其他全局设置                                               │
│                                                               │
│  Agents Settings:                                             │
│  - Agent 列表                                                 │
│  - Agent 编辑                                                 │
│  - Agent 删除                                                 │
│                                                               │
└───────────────────────────────────────────────────────────────┘
```

---

## Tab 导航

### URL Hash 同步

通过 URL hash 控制 Tab 选择：

- `/settings#workspace` - Workspace Settings Tab
- `/settings#agents` - Agents Settings Tab

```typescript
const getTabFromHash = () => {
  const hash = location.hash.replace('#', '');
  if (hash === 'workspace' || hash === 'agents') {
    return hash;
  }
  return 'workspace'; // 默认
};

const handleTabChange = (key) => {
  setActiveKey(key);
  navigate(`${location.pathname}#${key}`, { replace: true });
};
```

---

## Workspace Settings Tab

### WorkspaceSettings 组件

显示全局 Workspace 配置：

- **API Keys**：各服务的 API 密钥配置
- **MCP Servers**：MCP Server 配置（Playwright 等）
- **Default Model**：默认使用的 LLM 模型
- **File Watcher**：文件监听配置
- **Max Agent Depth**：Agent 递归深度限制

---

## Agents Settings Tab

### AgentsSettings 组件

显示 Agent 配置管理：

- **Agent 列表**：所有 Agent 的配置卡片
- **编辑 Agent**：修改 Agent 属性（名称、描述、权限）
- **删除 Agent**：删除 Agent（需确认）
- **创建 Agent**：创建新 Agent

### Agent 配置项

| 配置项 | 说明 |
|--------|------|
| name | Agent 名称 |
| description | Agent 描述 |
| avatar | Agent 头像（emoji） |
| default_model | 默认模型 |
| tool_permissions | 工具权限配置 |

---

## 组件结构

```typescript
export default function SettingsPage() {
  const items = [
    {
      key: 'workspace',
      label: <span><SettingOutlined />{t('settings.workspace')}</span>,
      children: <WorkspaceSettings />,
    },
    {
      key: 'agents',
      label: <span><TeamOutlined />{t('settings.agents')}</span>,
      children: <AgentsSettings />,
    },
  ];

  return (
    <Tabs
      activeKey={activeKey}
      onChange={handleTabChange}
      items={items}
    />
  );
}
```

---

## 组件依赖

| 组件 | 来源 |
|------|------|
| WorkspaceSettings | `../components/settings/WorkspaceSettings` |
| AgentsSettings | `../components/settings/AgentsSettings` |
| Tabs | `antd` |

---

## 注意事项

1. **URL Hash 导航**：Tab 选择通过 URL hash 同步
2. **浏览器历史**：支持浏览器前进/后退导航
3. **配置持久化**：配置保存到 `workspace/.at/settings.json`