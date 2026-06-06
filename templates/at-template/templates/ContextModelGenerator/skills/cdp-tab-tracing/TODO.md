# TODO - cdp-tab-tracing server 化改造

## 目标
将当前 `cdp-tab-tracing` 从“前台 start 持有 tracing + stop 文件通知”模式，改造成三部分结构：
1. 一个常驻后台的 Python server
2. 一个 `start` 客户端脚本/命令
3. 一个 `stop` 客户端脚本/命令

其中：
- server 负责维护稳定的 CDP 连接与 tracing 生命周期
- `start` / `stop` 作为两个独立短命进程，通过本地接口调用 server
- tracing 的 `Tracing.start` / `Tracing.end` / `Tracing.tracingComplete` / `IO.read` 都由 server 持有并完成

---

## 一、总体设计

### 1.1 目标进程结构
- `cdp_tab_trace_server.py`
  - 常驻后台服务
  - 持有 Playwright / CDP 连接
  - 持有当前活动 trace session
  - 暴露本地 HTTP API（建议）

- `cdp_tab_trace_start.py`
  - 短命客户端
  - 调用 server 的 `/start` 接口

- `cdp_tab_trace_stop.py`
  - 短命客户端
  - 调用 server 的 `/stop` 接口

可选：
- `cdp_tab_trace_status.py`
  - 查询当前 server 状态 / 活跃 trace / 最近一次产物

---

## 二、接口与协议设计

### 2.1 server 监听方式
建议优先实现本地 HTTP 服务：
- host: `127.0.0.1`
- port: 约定默认值，例如 `8765`

原因：
- 本地调试简单
- Python 标准库即可实现基础 HTTP server
- 客户端用 `urllib.request` 即可，不依赖额外库

### 2.2 建议 API

#### `POST /start`
请求体 JSON：
```json
{
  "cdpPort": "9222",
  "targetHint": "dashboard",
  "outputDir": "outputs/evidence",
  "outputBasename": "ipms-dashboard-trace",
  "tracePreset": "ui-js-network",
  "traceCategories": [],
  "compress": false
}
```

返回 JSON：
- `ok`
- `traceId`
- `status`
- `title`
- `url`
- `traceCategories`
- `message`

#### `POST /stop`
请求体 JSON：
```json
{
  "traceId": "..."
}
```

若只允许单 active trace，也可允许空 body，由 server 默认 stop 当前 trace。

返回 JSON：
- `ok`
- `traceId`
- `status`
- `message`
- 若 stop 完成较快，也可附带 outputs

#### `GET /status`
返回：
- server 是否存活
- 当前是否有 active trace
- active trace 的 `traceId`
- 当前目标页标题 / URL
- 最近一次输出文件路径
- 最近错误信息

#### `GET /healthz`
返回：
- `ok: true`
- server version

---

## 三、server 内部状态模型

### 3.1 需要维护的全局状态
建议至少维护一个内存对象：
- `server_started_at`
- `active_trace`（可能为 `None`）
- `last_completed_trace`
- `last_error`

### 3.2 active_trace 建议字段
- `traceId`
- `status`：`starting` / `running` / `stopping` / `completed` / `failed`
- `cdpPort`
- `targetHint`
- `outputDir`
- `outputBasename`
- `tracePreset`
- `traceCategories`
- `compress`
- `title`
- `url`
- `startedAt`
- `stoppedAt`
- `outputs`
- `error`

### 3.3 需要持有的运行时对象
仅 server 内存持有，不写入普通 session 文件：
- Playwright 实例
- browser 连接
- page 对象
- cdp_session
- tracingComplete 回调状态
- network 事件缓存

注意：这些对象不能期望在两个短命客户端之间序列化传递。

---

## 四、关键实现点

### 4.1 server 启动时初始化策略
两种可选：

#### 方案 A：server 启动即初始化 Playwright
- 优点：请求时延更小
- 缺点：如果没在 tracing，也会一直占用连接

#### 方案 B：收到 `/start` 时再初始化连接
- 优点：更节制
- 缺点：首次 start 延迟略高

建议：先实现方案 B，简单稳妥。

### 4.2 page 匹配逻辑
复用当前逻辑：
- 遍历所有 contexts/pages
- 根据 `targetHint` 匹配标题或 URL 包含
- 不传时取第一个页面

### 4.3 tracing 生命周期
server 在 `/start` 中做：
1. connect_over_cdp
2. pick_page
3. `page.bring_to_front()`
4. `page.context.new_cdp_session(page)`
5. 注册 network 事件记录
6. `Tracing.start`
7. 将运行时对象保存到 `active_trace`

server 在 `/stop` 中做：
1. 校验有 active trace
2. 调用 `Tracing.end`
3. 等待 `Tracing.tracingComplete`
4. 用 `IO.read` 读取 stream
5. 写出 trace/network/metadata
6. 更新状态为 completed / failed
7. 释放运行时对象

### 4.4 只能允许单 active trace
建议初版明确限制：
- 同一时刻只允许一个活动 tracing 任务
- 如果已有 active trace，再次 `/start` 应返回错误

原因：
- 避免 session / page / output 管理复杂化
- 先把基本可用性做稳

### 4.5 结果输出
沿用当前命名：
- `${outputDir}/${outputBasename}.trace.json`
- `${outputDir}/${outputBasename}.network.json`
- `${outputDir}/${outputBasename}.metadata.json`

metadata 建议额外包含：
- `traceId`
- `startedAt`
- `stoppedAt`
- `title`
- `url`
- `traceCategories`
- `serverPid`

---

## 五、客户端脚本设计

### 5.1 start 客户端
建议文件：
- `cdp_tab_trace_start.py`

职责：
- 解析命令行参数
- 组装 JSON body
- POST 到 server `/start`
- 打印 JSON 返回
- 非 2xx 时返回非零退出码

### 5.2 stop 客户端
建议文件：
- `cdp_tab_trace_stop.py`

职责：
- 解析参数
- POST 到 server `/stop`
- 支持：
  - 指定 `traceId`
  - 或默认 stop 当前 active trace
- 打印 JSON 返回

### 5.3 status 客户端（建议但可选）
建议文件：
- `cdp_tab_trace_status.py`

职责：
- GET `/status`
- 便于人工判断 server 是否活着、当前 trace 是否还在跑

---

## 六、推荐目录结构

建议改造成：
- `skills/cdp-tab-tracing/cdp_tab_trace_server.py`
- `skills/cdp-tab-tracing/cdp_tab_trace_start.py`
- `skills/cdp-tab-tracing/cdp_tab_trace_stop.py`
- `skills/cdp-tab-tracing/cdp_tab_trace_status.py`（可选）
- `skills/cdp-tab-tracing/trace_runtime.py`（可选，放共用逻辑）
- `skills/cdp-tab-tracing/SKILL.md`
- `skills/cdp-tab-tracing/EXECUTION_LOG.md`
- `skills/cdp-tab-tracing/TODO.md`

---

## 七、文档需要同步修改的点

### 7.1 `SKILL.md`
需要改写为“server + client”模式，至少包含：
- 为什么需要常驻 server
- server 的启动方法
- start / stop / status 的调用方式
- 失败场景说明
- 端口与本地接口说明

### 7.2 `EXECUTION_LOG.md`
需要新增：
- 用户要求改成 server 方案
- 原文件轮询双进程方案保留为过渡版
- server 版的实现与验证记录

### 7.3 根级 `skills/skill-summary.md`
需要更新 skill 描述，明确它已变成：
- server 持有 tracing 生命周期
- start/stop 为 API client

---

## 八、实现步骤建议

### Phase 1：抽公共逻辑
- [ ] 从 `cdp_tab_tracing.py` 中抽出：
  - page 选择
  - categories 解析
  - output path 构造
  - stream 读取

### Phase 2：实现 server
- [ ] 新建 `cdp_tab_trace_server.py`
- [ ] 实现本地 HTTP server
- [ ] 实现 `/healthz`
- [ ] 实现 `/status`
- [ ] 实现 `/start`
- [ ] 实现 `/stop`
- [ ] 增加单 active trace 保护
- [ ] 增加异常处理与错误 JSON 返回

### Phase 3：实现客户端
- [ ] 新建 `cdp_tab_trace_start.py`
- [ ] 新建 `cdp_tab_trace_stop.py`
- [ ] 可选：新建 `cdp_tab_trace_status.py`

### Phase 4：文档和记录
- [ ] 更新 `SKILL.md`
- [ ] 更新 `EXECUTION_LOG.md`
- [ ] 更新 `skills/skill-summary.md`
- [ ] 视情况更新根级 `TODO.md`

### Phase 5：验证
- [ ] 启动 server
- [ ] 调 `/healthz`
- [ ] 调 `/start`
- [ ] 人工操作页面
- [ ] 调 `/stop`
- [ ] 检查 trace / network / metadata 是否生成
- [ ] 验证 stop 后 server 仍然存活，可再次 start
- [ ] 验证重复 start 时的错误处理

---

## 九、风险与注意事项

### 9.1 连接稳定性
- server 必须保持持有 tracing 对应的 CDP 连接
- 若 server 进程退出，本次 trace 基本不可恢复

### 9.2 并发限制
- 初版不要做多 trace 并发
- 先明确单 active trace 约束

### 9.3 网络日志能力
- 当前先沿用 page `request` / `response` 事件
- 后续如需更全数据，再升级到 `Network.*` domain

### 9.4 关闭与清理
- server 退出时若存在 active trace，需要定义清理策略：
  - 尽量尝试 stop 并落盘
  - 如果失败，要记录错误状态

### 9.5 接口安全
- 默认只监听 `127.0.0.1`
- 不暴露到公网

---

## 十、建议的最小可用命令形态

### 启动 server
```bash
python3 skills/cdp-tab-tracing/cdp_tab_trace_server.py --host 127.0.0.1 --port 8765
```

### start
```bash
python3 skills/cdp-tab-tracing/cdp_tab_trace_start.py \
  --server http://127.0.0.1:8765 \
  --cdp-port 9222 \
  --target-hint 'dashboard' \
  --output-dir outputs/evidence \
  --output-basename ipms-dashboard-trace
```

### stop
```bash
python3 skills/cdp-tab-tracing/cdp_tab_trace_stop.py \
  --server http://127.0.0.1:8765
```

### status（可选）
```bash
python3 skills/cdp-tab-tracing/cdp_tab_trace_status.py \
  --server http://127.0.0.1:8765
```

---

## 十一、给本地 Claude Code 的实现提示

### 优先级最高
1. 先做单 active trace
2. 先做本地 HTTP API
3. 先保证 `start -> 人工操作 -> stop -> 落盘` 跑通
4. 暂时不要引入数据库、消息队列、复杂异步框架

### 建议技术边界
- 可以只用 Python 标准库 + Playwright
- HTTP server 可以先用：
  - `http.server`
  - 或 `socketserver`
- 客户端可用：
  - `urllib.request`

### 验收最低标准
- server 常驻
- start / stop 为两个独立短命进程
- tracing 生命周期由 server 持有
- stop 后能得到可读 trace 文件
- server 不因一次 stop 自动退出
