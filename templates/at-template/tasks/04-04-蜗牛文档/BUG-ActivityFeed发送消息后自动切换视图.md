# BUG-003: ActivityFeed 按回车发送消息后自动切换到 RunProcessViewer

## 基本信息

| 项目 | 内容 |
|------|------|
| **状态** | 待修复 |
| **优先级** | 高 🔴 |
| **发现时间** | 2026-04-04 |
| **报告人** | @用户 |
| **模块** | 前端 / ActivityFeed / RunProcessViewer |
| **组件** | ActivityFeed |

---

## 问题描述

在 `ActivityFeed` 组件中输入消息并按**回车键**发送后，页面会自动切换到 `RunProcessViewer`。期望的行为是：**发送消息后保持当前页面不变**，不要自动跳转。

---

## 复现步骤

1. 打开 `ActivityFeed` 页面/组件
2. 在输入框中输入消息内容
3. 按 **Enter/回车键** 发送消息
4. 观察到页面自动跳转到 `RunProcessViewer`

---

## 期望结果

发送消息后：
- ✅ 消息正常发送
- ✅ 输入框清空，可继续输入
- ✅ **保持当前页面（ActivityFeed），不自动切换视图**

## 实际结果

发送消息后，页面自动切换到 `RunProcessViewer`，打断用户操作流程。

---

## 初步分析

**可能原因**：
1. 消息发送成功后，代码中显式调用了路由跳转或视图切换逻辑
2. 消息发送事件与视图切换事件存在错误的关联/回调
3. `RunProcessViewer` 的触发条件过于宽泛，被消息发送误触发
4. 状态管理中存在副作用，发送消息后错误地触发了视图切换

**相关代码位置**：
- `ActivityFeed` 组件的消息发送处理（`onSubmit` / `handleSend`）
- 消息发送后的成功回调逻辑
- 视图路由/状态切换逻辑
- `RunProcessViewer` 的显示条件判断

---

## 修复建议

1. **检查发送回调**: 在 `ActivityFeed` 的消息发送成功回调中，移除或注释掉任何路由跳转/视图切换代码
2. **隔离视图切换**: 确保 `RunProcessViewer` 的显示只由特定条件触发（如点击运行按钮），而非消息发送
3. **事件审查**: 检查是否有全局事件监听错误地响应了消息发送事件

**排查方向**：
```typescript
// 检查类似这样的代码
const handleSendMessage = async () => {
  await sendMessage(content);
  // ❌ 可能有这行导致跳转
  // navigate('/run-process'); 
  // 或
  // setCurrentView('RunProcessViewer');
};
```

---

## 验证方案

- [ ] 修复后，在 ActivityFeed 发送消息，页面保持不动
- [ ] 连续发送多条消息，确认无跳转
- [ ] 确认 RunProcessViewer 仍可通过正常方式（如点击运行按钮）打开
- [ ] 检查其他输入场景（如 Shift+Enter 换行）无异常

---

## 进度更新

| 时间 | 更新内容 |
|------|----------|
| 2026-04-04 | 问题发现，创建 BUG 记录 |

---

*关联: BUG.md, ActivityFeed 组件, RunProcessViewer 组件*
