# components.md - 前端组件概述

## 概述

ArtifactTrace 前端采用 React + TypeScript + Ant Design 构建，组件按功能模块组织。

---

## 目录结构

```
src/components/
├── Icons/                    # 图标组件
├── TaskBrowseTree/           # 文件树组件
├── TaskChannel/              # 任务 Channel 组件
├── TaskDetailView/           # 详情视图组件
├── editor/                   # 编辑器组件
├── settings/                 # 设置组件
├── AgentStatusBar.tsx        # Agent 状态栏
├── AgentChatPanel.tsx        # Agent 聊天面板
├── AgentListItem.tsx         # Agent 列表项
├── ArtifactTraceDrawer.tsx   # Artifact Trace 抽屉
├── HistoryStatusBar.tsx      # 历史状态栏
├── LanguageSwitch.tsx        # 语言切换
├── MainLayout.tsx            # 主布局
├── NewTaskModal.tsx          # 新任务弹窗
├── RunFeed.tsx               # Run Feed 列表
├── RunFeedCard.tsx           # Run Feed 卡片
├── RunProcessViewer.tsx      # Run 执行过程查看
├── TargetedInputBox.tsx      # 目标输入框
├── WorkspaceChatView.tsx     # 工作群聊天视图
└── ...
```

---

## 核心组件

### MainLayout

主布局组件，包含：

- **侧边栏**：导航菜单（Tasks、Artifacts、Agents、Settings）
- **内容区**：路由页面渲染
- **底部栏**：折叠按钮、语言切换

---

### TaskBrowseTree

任务文件树组件：

| 文件 | 功能 |
|------|------|
| `index.tsx` | 主组件，管理树状态 |
| `TreeNodeView.tsx` | 单个节点渲染 |
| `ContextMenu.tsx` | 右键菜单 |
| `nodeLoading.ts` | 异步加载子节点 |
| `utils.ts` | 工具函数 |
| `types.ts` | 类型定义 |

功能：
- 异步加载目录内容
- Artifact 文件标记
- 右键菜单操作
- 文件/文件夹图标

---

### TaskChannel

任务右侧面板：

```typescript
export type TaskChannelMode = 'overview' | 'workspace' | 'agent' | 'run_detail';
```

| mode | 显示组件 |
|------|----------|
| `overview` | RunFeed（执行记录列表） |
| `workspace` | WorkspaceChatView |
| `agent` | AgentChatPanel |
| `run_detail` | RunProcessViewer |

---

### EditorArea

代码编辑器组件：

- **Monaco Editor**：基于 Monaco 的编辑器
- **Tab 管理**：多标签页
- **文件保存**：Ctrl+S 保存
- **滚动位置**：保存和恢复滚动位置

---

### RunFeed

Run Feed 列表：

- 显示任务所有 Run 记录
- 支持停止/删除操作
- 实时更新运行状态

---

### RunFeedCard

单个 Run 卡片：

- Agent 信息（头像、名称）
- 状态指示器
- Token 统计
- 停止/删除按钮

---

### RunProcessViewer

单个 Run 详情查看：

- 显示所有 Step
- 显示 ToolCall/ModelCall 详情
- 显示输出内容

---

### TargetedInputBox

目标输入框：

- 选择目标 Agent
- 选择目标文件路径
- 输入消息
- 提交执行

---

### AgentChatPanel

Agent 聊天面板：

- 显示聊天消息列表
- 支持输入消息
- 显示 Agent 回复（流式）

---

### WorkspaceChatView

工作群聊天视图：

- 显示所有 Agent 消息
- 支持发送消息到工作群
- 显示文件引用

---

### ArtifactTraceDrawer

Artifact Trace 抽屉：

- 显示文件产生者
- 显示文件使用者
- Trace 关系可视化

---

### AgentStatusBar

Agent 状态栏：

- 显示活跃 Agent
- 显示队列状态
- 点击切换到 Agent 聊天

---

### HistoryStatusBar

历史状态栏：

- 显示历史 Token 统计
- 显示压缩状态
- 压缩操作按钮

---

## 组件通信

### Zustand Store

组件通过 Zustand Store 共享状态：

| Store | 用途 |
|-------|------|
| `taskChannelStore` | Run 状态、Feed Cards |
| `editorStore` | 编辑器标签页、内容 |
| `folderStatusStore` | 文件树状态 |
| `layoutStore` | 布局状态（侧边栏折叠） |
| `tabAttentionStore` | 标签页焦点时间 |

---

## 图标组件

### Icons

统一导出 Lucide React 图标：

```typescript
export {
  FolderIcon,
  FileIcon,
  ArrowLeft,
  Plus,
  RefreshCw,
  Loader2,
  Search,
  // ...
} from 'lucide-react';
```

---

## 样式规范

### CSS 变量

使用 CSS 变量定义样式：

| 变量 | 用途 |
|------|------|
| `--bg` | 背景色 |
| `--bg-card` | 卡片背景色 |
| `--text-primary` | 主文本色 |
| `--text-secondary` | 次文本色 |
| `--separator` | 分隔线色 |
| `--accent` | 强调色 |
| `--space-*` | 间距（space-1 ~ space-8） |
| `--text-*` | 文本大小（caption1 ~ title3） |
| `--weight-*` | 字重（normal ~ semibold） |
| `--radius-*` | 圆角（xs ~ lg） |

---

## 国际化

### i18n 支持

使用 react-i18next：

```typescript
const { t } = useTranslation();
// 使用 t('key') 获取翻译文本
```

语言文件位于 `src/i18n/locales/`：
- `zh.json` - 中文
- `en.json` - 英文

---

## 注意事项

1. **组件拆分**：大组件拆分为多个子组件
2. **Zustand Slice**：大型 Store 使用 Slice 模式拆分
3. **CSS 变量**：统一使用 CSS 变量定义样式
4. **图标统一**：从 Icons 模块导入图标