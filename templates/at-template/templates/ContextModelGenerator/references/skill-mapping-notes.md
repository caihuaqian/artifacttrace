# Skill Mapping Notes

## 用途

为后续步骤提供“面向 Skill 生成的反向约束参考”。它不是让当前步骤直接写 Skill，而是提醒执行者：Context Model 需要沉淀哪些信息，才能被后续稳定地裁成 `skill.md`。

## 关键摘录

- `Skill` 和 `Context Model` 是两个不同层次的产物：
  - `Context Model` 面向 AppWeave 内部，信息更详细、可执行、可吸收底层变化
  - `Skill` 面向智能体，信息更简洁、业务化、稳定
- `Skill` 不是 UI，也不是执行脚本；它是面向智能体的业务能力说明。
- 当前关于 Skill 的一个核心口径是：
  - 不是“四类 Skill”
  - 而是一份 Skill 中包含四类业务语义块：
    - `What`：业务对象语义
    - `When`：状态语义
    - `Allowed`：规则语义
    - `How`：能力语义
- 对 Context Model 的直观映射可粗略理解为：
  - `Object Model` → `What`
  - 业务阶段 / 上下文相关语义 → `When`
  - 风险、限制、确认要求 → `Allowed`
  - `Use Case` 及其输入输出和前置条件 → `How`

### 边界提醒

- 不要把生成 Skill 的目标，误解为当前要在 Context Model 里直接写 `skill.md`。
- 不要把 DOM、selector、Playwright、API 地址、内部调度策略直接暴露给 Skill。
- `Platform Core` 的职责是支撑执行，不是把底层细节原样透给智能体。

### 常见混淆点

- “状态语义”并不等于平台状态机本身；面向 Skill 的 `When` 更偏业务上可理解的阶段与条件。
- `Allowed` 不只是权限，还包括风险边界、确认要求和禁止自动执行事项。
- `How` 不是点击步骤清单，而是业务能力的调用语义。

### 待确认提醒

- 源文档中部分映射描述仍带有较早期的术语口径；后续步骤引用时，应抓“Skill 对 Context Model 的信息需求”，不要机械映射旧章节名。

## 本地使用建议

- `Step 2` 写 `Use Case` 与 `Business Context` 时会直接用到这份参考。
- `Step 3` 写 `Platform Core` 时可用它提醒自己：哪些底层信息应留在内部，哪些只是为了支撑 Skill 生成。
- `Step 4` 交叉校验时，可用它反问：当前 Context Model 是否足以产出清晰、稳定、业务化的 Skill。

## 来源文档

- `design/ascm/skill-mapping.md`
- `design/ascm/context-model-design/overview.md`
