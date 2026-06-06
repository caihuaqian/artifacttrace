# TODO.refine · 03-business-core-refinement

## 目标
统一 `steps/03-business-core-refinement/` 下文档的路径、阶段衔接、输入输出口径与命名说明，清理仍停留在旧工程前缀或旧步骤关系上的表述，使 Step 3 文档与当前总链路状态一致。

---

## 当前判断
Step 3 目录下这几份文件的主体方向基本是对的，核心方法也大体一致：

- Step 3 的职责是基于 Step 2 的 `Platform Core` 草稿，向上提炼 `Business Core`
- 重点是对象、用例、业务上下文
- 要避免把平台观察结果、页面实现细节直接抬升为业务语义

但目前确实还有一批地方没有更新到最新状态，问题主要集中在：

- 仍引用旧路径前缀 `ContextModelGenerator/...`
- Step 1 / Step 2 的输入承接没有按当前文件落点写清楚
- Step 3 的“正式产物方向”仍写成旧路径
- Step 4 的交接路径仍写成旧路径
- `references.md` 中部分来源路径仍是旧写法
- 目录内几份文件的口径虽然接近，但还没有完全收口到当前项目结构

因此建议为 Step 3 做一次和 Step 2 类似的**文档一致性整改**。

---

## 本轮整改目标

### A. 统一为当前项目相对路径口径
- [x] 已清理 `TASK.md` 中的 `ContextModelGenerator/...` 旧路径
- [x] 已清理 `README.md` 中的 `ContextModelGenerator/...` 旧路径
- [x] 已清理 `references.md` 中的 `ContextModelGenerator/...` 旧路径
- [x] 已检查 `checklist.md`，未见需保留的旧路径前缀
- [x] 验收：Step 3 目录文档已改为当前仓库内相对路径表达

### B. 统一 Step 1 → Step 2 → Step 3 的输入衔接
- [x] `TASK.md` 已将 Step 1 输入改为当前真实文件落点
- [x] 已明确 Step 3 应优先读取 `steps/01-scope-and-inputs/result.md`
- [x] 已明确 Step 3 的平台层输入来自 `platform-core/` 与 Step 2 施工材料
- [x] `README.md` 已同步 Step 2 / Step 3 的输入关系描述
- [x] 验收：读者已能明确知道 Step 3 先看什么、再看什么、从哪里承接

### C. 更新 Business Core 正式产物方向
- [x] `TASK.md` 中旧的正式产物路径已更新为当前路径口径：
  - `business-core/object-model.md`
  - `business-core/use-case.md`
  - `business-core/business-context.md`
- [x] `README.md` 中对应正式产物路径已同步更新
- [ ] 是否长期继续使用上述三个正式文件路径，仍可后续随实际结构再确认
- [x] 验收：Step 3 文档中已不再出现旧工程前缀路径

### D. 更新 Step 4 交接去向
- [x] `TASK.md` 中 Step 4 交接路径已改为当前目录结构下的正确口径
- [x] 当前为：`steps/04-cross-review-and-stabilize/`
- [ ] 是否还存在 Step 4 编号、名称或目录名需进一步统一，待结合 Step 4 实际目录再复核
- [x] 验收：Step 3 的交接目标已与当前项目结构一致

### E. 收口 references 的阅读导航写法
- [x] `references.md` 中来源路径已统一改成当前相对路径
- [x] “Platform Core 草稿与 Step 2 材料”一节已更新为当前结构
- [x] 已补一句：`steps/02-platform-core-draft/` 是施工指引层，`platform-core/` 才是正式平台语义层
- [x] 验收：`references.md` 已更像当前可直接阅读的导航

### F. 检查是否需要补充 Step 3 的边界说明
- [x] `TASK.md` / `README.md` 已明确“当前步骤主要产出的是步骤目录文档，用于指导正式正文提炼”
- [x] 已更明确地区分：
  - `platform-core/` 是平台语义层
  - `business-core/` 是业务语义层
  - Step 3 不应退化为页面流总结
- [x] 验收：Step 3 的职责边界已更清楚，且与 Step 2 不混淆

---

## 按文件拆分的待调整点

### 1. `steps/03-business-core-refinement/TASK.md`
- [x] 已替换旧路径前缀 `ContextModelGenerator/...`
- [x] 已收口“主要输入”为当前真实输入文件 / 目录
- [x] 已更新正式产物方向到当前路径口径
- [x] 已更新 Step 4 交接路径
- [ ] “与 Skill 的关系”是否还要继续微调措辞，避免把 Skill 结构映射说得过死，可后续再看

### 2. `steps/03-business-core-refinement/README.md`
- [x] 已替换旧路径前缀 `ContextModelGenerator/...`
- [x] 已更新输入部分，使其显式承接 Step 1 `result.md` 与 Step 2 产物
- [x] 已更新正式产物方向到当前路径口径
- [x] “执行方法”已补：先从 `platform-core/` 的正式草稿看平台语义，再必要时回看 Step 2 施工材料

### 3. `steps/03-business-core-refinement/checklist.md`
- [x] 已通读并同步边界表述，使其与 `TASK.md` / `README.md` 一致
- [x] “未提前创建正式 `business-core/` 正文产物” 口径本轮保留未动
- [x] 本轮仅做了小幅措辞同步，未做大改

### 4. `steps/03-business-core-refinement/references.md`
- [x] 已全量清理旧路径前缀 `ContextModelGenerator/...`
- [x] 已收口为当前可点击 / 可理解的阅读导航
- [x] 已补强 Step 2 材料与 `platform-core/` 正式层的区别说明
- [x] 已增加 `steps/01-scope-and-inputs/result.md` 作为上游上下文入口参考

---

## 可能需要特别确认的小点

### 1. Step 3 是否仍坚持“本步骤不直接创建正式 `business-core/` 正文”
- [ ] 当前 `TASK.md` / `README.md` / `checklist.md` 仍保持这一口径
- [ ] 本轮未改设计，只完成同步整改
- [ ] 是否将其作为长期稳定设计，可后续再拍板

### 2. `Use Case` / `Object Model` / `Business Context` 的英文命名是否保持稳定
- [ ] 当前几份文档基本一致，但大小写 / 复数 / 文件名仍可后续顺手复核
- [ ] 重点是避免不同文件里对正式产物文件名写法不一致

### 3. Step 3 是否需要像 Step 2 一样引入“简单时单文件、复杂时目录化”
- [ ] 当前文档尚未展开这类规则
- [ ] 本轮未扩写，只保留为待观察项
- [ ] 若后续正式进入 `business-core/` 产出阶段，再决定是否需要补结构规则

---

## 本轮建议策略

### 建议做法：先做“口径同步整改”，不做方法重写
- [ ] 先统一路径、阶段输入输出、交接去向
- [ ] 再做少量措辞修正，保证 4 个文件互相不打架
- [ ] 不在本轮引入新的 Step 3 方法论扩写
- [ ] 不把 Step 3 改造成 Step 2 那样更长的施工说明

这样做的好处：
- 能快速清掉旧状态残留
- 风险比重写小
- 便于后续再看 Step 3 是否需要进一步收口或增强
