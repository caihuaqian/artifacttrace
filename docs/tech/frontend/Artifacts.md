# Artifacts.md - 产物列表页

## 概述

Artifacts 页面显示所有 Artifact 的卡片列表，支持搜索、按任务筛选、分页和查看 Trace。

---

## 页面布局

```
┌───────────────────────────────────────────────────────────────┐
│ TopBar: 统计 + 刷新按钮                                       │
├───────────────────────────────────────────────────────────────┤
│ SearchBox + Task Filter Select                                │
├───────────────────────────────────────────────────────────────┤
│                                                               │
│  Artifact Cards Grid (auto-fill, minmax(280px, 1fr))         │
│                                                               │
│  ┌───────────┐  ┌───────────┐  ┌───────────┐  ┌───────────┐ │
│  │ Artifact  │  │ Artifact  │  │ Artifact  │  │ Artifact  │ │
│  │ Card      │  │ Card      │  │ Card      │  │ Card      │ │
│  │           │  │           │  │           │  │           │ │
│  │ TaskID    │  │ TaskID    │  │ TaskID    │  │ TaskID    │ │
│  │ TraceBtn  │  │ TraceBtn  │  │ TraceBtn  │  │ TraceBtn  │ │
│  └───────────┘  └───────────┘  └───────────┘  └───────────┘ │
│                                                               │
├───────────────────────────────────────────────────────────────┤
│ Pagination: < 1/10 >                                          │
└───────────────────────────────────────────────────────────────┘
```

---

## Artifact Card 组件

### ArtifactCard 结构

```typescript
function ArtifactCard({ artifact, onClick, onTrace, viewTraceTitle }) {
  // 显示：
  // - FileIcon (根据扩展名颜色)
  // - 文件名 + 路径
  // - 所属 Task ID
  // - 文件大小
  // - Trace 按钮 (GitBranch icon)
}
```

### 扩展名颜色映射

| 扩展名 | 颜色 |
|--------|------|
| md | system-blue |
| json | system-orange |
| yaml/yml | system-green |
| py | system-blue |
| rs | system-orange |
| ts/tsx | system-blue |
| js/jsx | system-yellow |
| html | system-orange |
| css | system-purple |
| png/jpg/gif | system-pink |
| pdf | system-red |

---

## 数据结构

### ArtifactRecord

```typescript
interface ArtifactRecord {
  id: string;
  path: string;
  name: string;
  ext?: string;
  task_id?: string;
  role: string;        // 'output' | 'input' | 'modified'
  size?: number;
  created_at?: number;
  updated_at?: number;
  is_deleted: boolean;
}
```

---

## API 调用

### 加载产物列表

```typescript
const loadArtifacts = useCallback(async () => {
  const result = await artifactsGlobalList({
    task_id: selectedTask,
    search: search || undefined,
    offset: 0,
    limit: 1000, // 加载全部，前端分页
  });
  setArtifacts(result.artifacts);
}, [selectedTask, search]);
```

### 加载筛选选项

```typescript
async function loadFilters() {
  const filters = await artifactsFilters();
  setFilterOptions({
    task_ids: filters.task_ids,
    extensions: filters.extensions,
    roles: filters.roles,
  });
}
```

---

## 筛选功能

### 搜索

实时搜索，匹配文件名或路径：

```typescript
if (search.trim()) {
  const query = search.toLowerCase();
  result = result.filter(a =>
    a.name.toLowerCase().includes(query) ||
    a.path.toLowerCase().includes(query)
  );
}
```

### 任务筛选

下拉选择框，选择特定任务：

```typescript
<select value={selectedTask || ''} onChange={(e) => setSelectedTask(e.target.value || undefined)}>
  <option value="">{t('artifacts.allTasks')}</option>
  {filterOptions.task_ids.map((id) => (
    <option key={id} value={id}>{id}</option>
  ))}
</select>
```

---

## 导航

### 点击卡片

跳转到产物详情页：

```typescript
function handleArtifactClick(artifact) {
  navigate(`/artifacts/${artifact.id}`);
}
```

### 点击 Trace 按钮

跳转到 Trace 页面：

```typescript
function handleTraceClick(artifact) {
  navigate(`/trace?data_id=${encodeURIComponent(artifact.path)}${artifact.task_id ? `&task_id=${artifact.task_id}` : ''}`);
}
```

---

## 分页

### 前端分页

pageSize 固定为 12（3行 x 4列）：

```typescript
const pageSize = 12;
const totalPages = Math.ceil(filteredArtifacts.length / pageSize);
const paginatedArtifacts = filteredArtifacts.slice(start, start + pageSize);
```

---

## 组件依赖

| 组件/API | 来源 |
|----------|------|
| artifactsGlobalList | `../services/api` |
| artifactsFilters | `../services/api` |
| connectWs | `../services/ws` |
| FileIcon, GitBranch | `../components/Icons` |

---

## 状态流转

```
connecting → loaded → 显示产物列表
            ↓
            error → 显示错误 + 重试按钮
```

---

## 注意事项

1. **前端分页**：加载全部数据，前端筛选分页
2. **筛选重置页码**：搜索或筛选变化时重置到第一页
3. **WebSocket 必需**：页面依赖 WebSocket 连接
4. **Trace 跳转**：点击 Trace 按钮跳转到独立 Trace 页面