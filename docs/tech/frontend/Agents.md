# Agents.md - Agent 页面

## 概述

Agents 页面显示所有 Agent 的列表，支持创建、查看历史和与 Agent 聊天。

---

## 页面布局

```
┌───────────────────────────────────────────────────────────────┐
│ Toolbar: Agent 数量统计 + 刷新 + 创建按钮                     │
├────────────────────┬──────────────────────────────────────────┤
│                    │                                          │
│  Agent List        │  Agent Chat Panel                        │
│  (240px)           │  (flex-1)                                │
│                    │                                          │
│  ┌──────────────┐  │  - 聊天消息列表                          │
│  │ AgentListItem│  │  - 输入框                                │
│  │ (头像+名称)  │  │                                          │
│  └──────────────┘  │                                          │
│  ┌──────────────┐  │                                          │
│  │ AgentListItem│  │                                          │
│  └──────────────┘  │                                          │
│                    │                                          │
├────────────────────┴──────────────────────────────────────────┤
│ Create Agent Modal (创建时显示)                               │
└───────────────────────────────────────────────────────────────┘
```

---

## Agent List Item

### AgentListItem 组件

```typescript
function AgentListItem({ agent, isSelected, onClick }) {
  // 显示：
  // - Agent 头像 (avatar 或 User icon)
  // - Agent 名称
  // - Agent 描述 (可选)
  // - 选中状态高亮
}
```

---

## Agent Chat Panel

### AgentChatPanel 组件

选中 Agent 后显示聊天面板：

```typescript
<AgentChatPanel
  agent={selectedAgent}
  taskId={undefined}   // Agent 独立模式，不关联任务
  mode="agent"
  showInput={true}
  onClose={onCloseAgent}
  agents={agents}
  selectedFilePath={undefined}
  currentSelection={undefined}
/>
```

---

## URL Hash 导航

### Agent 选择同步

通过 URL hash 选择 Agent：

- `#agentId` - 直接选中指定 Agent

```typescript
function getAgentIdFromHash() {
  const hash = location.hash.slice(1);
  if (!hash) return null;
  return decodeURIComponent(hash);
}

// 选择 Agent 时更新 hash
function handleSelectAgent(agent) {
  setSelectedAgent(agent);
  window.history.replaceState(null, '', `#${agent.id}`);
}
```

---

## 创建 Agent

### Create Agent Modal

```typescript
// Modal 输入
const [createName, setCreateName] = useState('');
const [createDescription, setCreateDescription] = useState('');

// 创建逻辑
async function handleCreateAgent() {
  const newAgent = await agentsCreate({
    name: createName.trim(),
    description: createDescription.trim() || undefined,
  });

  // 刷新列表
  const list = await agentsList();
  setAgents(list);

  // 选中新 Agent
  setSelectedAgent(newAgent);
  window.history.replaceState(null, '', `#${newAgent.id}`);
}
```

---

## 数据结构

### Agent 接口

```typescript
interface Agent {
  id: string;
  name: string;
  description?: string;
  avatar?: string;
  defaultModel?: string;
  toolPermissions: ToolPermissions;
  metadata: AgentMetadata;
}

interface ToolPermissions {
  mode: 'all' | 'whitelist' | 'blacklist';
  allowed: string[];
  denied: string[];
}

interface AgentMetadata {
  version: string;
  createdAt?: string;
  createdBy?: string;
}
```

---

## API 调用

### 加载 Agent 列表

```typescript
async function loadAgents() {
  const list = await agentsList();
  setAgents(list);

  // 检查 URL hash 并选择对应 Agent
  const agentId = getAgentIdFromHash();
  if (agentId) {
    const agent = list.find(a => a.id === agentId);
    if (agent) setSelectedAgent(agent);
  }
}
```

### 创建 Agent

```typescript
const newAgent = await agentsCreate({
  name: string,
  description?: string,
  avatar?: string,
  default_model?: string,
  tool_permissions?: ToolPermissions,
});
```

---

## 组件依赖

| 组件/API | 来源 |
|----------|------|
| agentsList | `../services/api` |
| agentsCreate | `../services/api` |
| AgentListItem | `../components/AgentListItem` |
| AgentChatPanel | `../components/AgentChatPanel` |

---

## 状态流转

```
connecting → loaded → 显示 Agent 列表
            ↓
            error → 显示错误 + 重试按钮
            ↓
            showCreateModal → 创建 Agent
```

---

## 注意事项

1. **URL Hash 导航**：Agent 选择通过 URL hash 同步
2. **独立聊天模式**：Agent 页面聊天不关联任务
3. **创建后跳转**：创建完成后自动选中新 Agent
4. **WebSocket 必需**：页面依赖 WebSocket 连接