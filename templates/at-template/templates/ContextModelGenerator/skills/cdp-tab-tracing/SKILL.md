# Skill: 通过 CDP 对指定 tab 启停 Chrome Tracing（Server-Client 架构）

## 目的
连接到已开启 CDP 的 Chrome / Chromium，定位某个已打开 tab，支持两阶段 tracing：
- **start**：通过客户端命令启动 tracing（默认启用页面注入脚本监听交互事件）
- 用户人工操作目标页面
- **stop**：通过客户端命令停止 tracing 并导出结果

**核心目标：支持 UI 交互回放自动化脚本生成。**

---

## 架构设计

### 为什么需要常驻 Server
根据前期实测结论：
- **纯粹"两个互不关联的短命进程"方案不可行**
- `start` 进程调用 `Tracing.start` 后退出
- `stop` 进程重新连接并调用 `Tracing.end`
- Chrome 返回：`Protocol error (Tracing.end): Tracing is not started`

这说明 tracing 会会**必须由某个进程持续持有**，不能在两个独立短命进程之间通过文件传递。

### 当前架构
采用 **Server-Client** 模式：

```
┌─────────────────────┐
│  cdp_tab_trace_     │
│      server.py      │ ← 常驻后台，持有 CDP 连接、Tracing、注入脚本
│  (localhost:8765)   │
└─────────────────────┘
        ↑ HTTP API
        │
  ┌─────┴─────┐
  │           │
┌─┴───┐   ┌───┴──┐
│start│   │ stop │ ← 短命客户端，仅调用 HTTP API
│.py  │   │ .py  │
└─────┘   └──────┘
```

- **server**：常驻后台进程，维护 CDP 连接、tracing 生命周期、页面注入脚本
- **start**：短命客户端，调用 server 的 `/start` 接口
- **stop**：短命客户端，调用 server 的 `/stop` 接口
- **status**：短命客户端，查询 server 当前状态

---

## 两种交互捕获机制

### 机制1：Chrome Tracing（EventDispatch）

通过 `Tracing.start` 的 `traceCategories` 参数控制。

**记录内容：**
- 事件类型（click、input、keydown）
- 事件时间戳
- **缺点：不记录目标元素信息（无 xpath/selector）**

**适用场景：**
- 性能分析
- 了解交互触发了哪些 JS 函数执行
- 渲染过程分析

### 机制2：页面注入脚本监听（当前使用）

通过 `page.evaluate()` 注入 JavaScript 监听脚本，在捕获阶段（`useCapture=true`）监听交互事件。

**监听事件类型：**
- `click` - 点击
- `input` - 输入
- `keydown` / `keyup` - 键盘
- `change` - 值变化
- `submit` - 表单提交
- `focus` / `blur` - 焦点
- `scroll` - 滚动

**记录内容：**
- 事件类型
- **目标元素信息**：
  - `tagName` - 标签名
  - `xpath` - XPath 定位（简化版）
  - `cssSelector` - CSS 选择器
  - `attributes` - id、class、name、type 等
  - `text` - 文本内容（截断）
- 事件坐标（click 事件）
- 输入值（input/keydown 事件）
- 滚动位置（scroll 事件）
- `stackTrace` - 调用栈信息
- 时间戳

**优点：**
- **完全不阻塞页面执行**（注入脚本在捕获阶段执行，不影响页面原有事件）
- **零冲突**：监听器是"叠加"而不是"覆盖"，页面原有事件照常触发
- **获取完整元素定位信息**（xpath、cssSelector）
- **获取调用栈上下文**

**实现原理：**
```
1. page.evaluate() 注入 JavaScript 脚本
2. 脚本创建命名空间 window['__cdp_trace_capture_']
3. 定义 getXPath() 和 getCssSelector() 函数
4. 定义 captureEvent(e) 回调函数
5. document.addEventListener(eventType, captureEvent, true)  // useCapture=true
   - 捕获阶段执行，事件从 document 向目标元素传递时率先记录
   - 不调用 stopPropagation() 或 preventDefault()
   - 事件正常流转到页面原有处理逻辑
6. 事件触发时，记录信息到 window['__cdp_trace_capture_'].events
7. stop 时，通过 page.evaluate() 获取记录的数据
```

**为什么零冲突：**
- `addEventListener` 允许在同一元素上为同一事件注册多个监听器（叠加）
- 使用捕获阶段（`useCapture=true`），在事件向下传递时执行，早于冒泡阶段
- 不调用 `stopPropagation()` 或 `preventDefault()`，事件正常流转
- 独立命名空间（`__cdp_trace_capture_`），不污染页面变量

---

## traceCategories 参数详解

### 什么是 traceCategories

Chrome Tracing 的 categories 决定记录哪些类型的事件。不同 category 组合适用于不同分析场景。

### Category 分类

#### 1. 基础类别（默认启用）

| Category | 内容 | 示例事件 |
|----------|------|----------|
| `devtools.timeline` | DevTools 时间线 | FunctionCall、EventDispatch、Paint |
| `toplevel` | 顶层任务调度 | ThreadControllerImpl::RunTask |
| `v8` | V8 引擎事件 | v8.callFunction |
| `blink` | Blink 渲染引擎 | Layout、Style |
| `loading` | 页面加载 | ResourceReceiveResponse |
| `netlog` | 网络请求日志 | URL_REQUEST |

#### 2. 渲染/合成相关

| Category | 内容 |
|----------|------|
| `blink.animations` | 动画 |
| `blink.style` | 样式计算 |
| `blink.layout` | 布局计算 |
| `blink.paint` | 绘制 |
| `cc` | 合成器 |
| `gpu` | GPU 事件 |

#### 3. JavaScript/V8 深度

| Category | 内容 |
|----------|------|
| `v8.execute` | JS 执行详情 |
| `disabled-by-default-v8.cpu_profiler` | CPU profiling（需显式启用） |
| `disabled-by-default-v8.runtime_stats` | V8 运行时统计 |

#### 4. 网络详细

| Category | 内容 |
|----------|------|
| `netlog` | 基础网络日志 |
| `disabled-by-default-netlog` | 详细网络日志 |

#### 5. 特殊语法

| 语法 | 含义 |
|------|------|
| `disabled-by-default-*` | 默认禁用，需显式启用 |
| `-*` | 排除某类别 |
| `*` | 匹配所有类别（慎用，数据量巨大） |

### 推荐组合

| 场景 | 推荐 Categories |
|------|-----------------|
| **最小化（仅交互监听）** | 不启用 Tracing 或空 categories |
| **交互 + JS 分析** | `v8,devtools.timeline` |
| **交互 + 渲染分析** | `blink,cc` |
| **交互 + 网络** | `netlog` |
| **完整分析** | `v8,blink,netlog,devtools.timeline` |

---

## 预置 Preset

```python
PRESET_CATEGORIES = {
    'ui-js-network': [
        'devtools.timeline',  # DevTools 时间线（FunctionCall、EventDispatch、Paint）
        'v8',                 # V8 引擎事件（JS 执行）
        'blink',              # Blink 渲染引擎（Layout、Style）
        'loading',            # 页面加载事件
        'netlog',             # 网络请求日志
        # 排除不需要的类别
        '-disabled-by-default-v8.gc',  # 排除 GC 事件
        '-benchmark',                   # 排除性能基准测试事件
        '-toplevel',                    # 排除 Chrome 内部任务调度
    ],
}
```

**使用 `-*` 排除语法，确保不记录无用事件**

---

## 输出文件

成功 stop 后生成：

| 文件 | 内容 | 数据来源 |
|------|------|----------|
| `*.trace.json` | Chrome tracing 原始数据 | Tracing.start |
| `*.network.json` | 请求/响应事件（含 headers、postData） | Playwright page 事件 |
| `*.interactions.json` | **用户交互事件（含 xpath、selector）** | 页面注入脚本 |
| `*.metadata.json` | 元数据（traceId、时间、URL） | Server 状态 |

### interactions.json 结构

```json
[
  {
    "type": "click",
    "timestamp": 1780029547.06,
    "target": {
      "tagName": "BUTTON",
      "xpath": "/html/body/div[3]/div/div[3]/button",
      "cssSelector": "button.el-button",
      "attributes": {
        "class": "el-button",
        "type": "button"
      },
      "text": "继续填写"
    },
    "coordinates": {
      "clientX": 738,
      "clientY": 480
    },
    "stackTrace": [
      "at HTMLDocument.sentryWrapped (http://example.com/sentry/5.5.0/bundle.min.js:2:38765)"
    ]
  },
  {
    "type": "focus",
    "timestamp": 1780029546.956,
    "target": {
      "tagName": "LI",
      "xpath": "/html/body/ul/li",
      "cssSelector": "li.el-dropdown-menu__item",
      "attributes": {
        "class": "el-dropdown-menu__item"
      },
      "text": "发起成果披露流程"
    },
    "stackTrace": [...]
  },
  {
    "type": "input",
    "timestamp": 1780029548.100,
    "target": {
      "tagName": "INPUT",
      "xpath": "//INPUT[@name=\"username\"]",
      "cssSelector": "input[name=\"username\"]"
    },
    "value": "testuser",
    "stackTrace": [...]
  }
]
```

### network.json 结构

```json
[
  {
    "type": "request",
    "timestamp": 1780025937.377,
    "url": "http://example.com/api/data",
    "method": "POST",
    "resourceType": "xhr",
    "headers": {
      "authorization": "Bearer ...",
      "content-type": "application/json"
    },
    "postData": {
      "key": "value"
    }
  },
  {
    "type": "response",
    "timestamp": 1780025937.378,
    "url": "http://example.com/api/data",
    "status": 200,
    "ok": true,
    "headers": {
      "content-type": "application/json"
    }
  }
]
```

---

## 使用方式

### 参数优先原则
本 skill 产出哪些文件，已经由 skill 内部约定；执行时最需要人工显式确认的是**输入参数是否符合任务目录约定**。

尤其要检查：
- `--target-hint`：是否明确指向当前 active page
- `--output-dir`：是否落到 `./platform-core/dev/{时间戳}_trace_{名字}/`
- `--output-basename`：是否与当前页面语义一致，便于后续识别

建议规则：
- `--output-dir` 负责控制**目录层级**
- `--output-basename` 负责控制**目录内文件前缀**
- 不要再默认写到 `outputs/evidence/`，除非任务明确要求兼容旧路径

### 推荐命名示例
如果当前页面是“成果披露列表”，可采用：
- trace 目录：`platform-core/dev/20260529_134500_trace_resultsDisclosureList/`
- basename：`resultsDisclosureList`

这样 stop 后的文件通常会是：
- `resultsDisclosureList.trace.json`
- `resultsDisclosureList.network.json`
- `resultsDisclosureList.interactions.json`
- `resultsDisclosureList.metadata.json`

### 第一步：启动 Server
```bash
python3 skills/cdp-tab-tracing/cdp_tab_trace_server.py \
  --host 127.0.0.1 \
  --port 8765
```

### 第二步：启动 Tracing（按目录约定传参）
```bash
python3 skills/cdp-tab-tracing/cdp_tab_trace_start.py \
  --server http://127.0.0.1:8765 \
  --cdp-port 9222 \
  --target-hint 'resultsDisclosure/list' \
  --output-dir platform-core/dev/20260529_134500_trace_resultsDisclosureList \
  --output-basename resultsDisclosureList
```

### 第三步：人工操作页面
用户在浏览器中进行点击、输入等操作。**页面不会卡顿**。

### 第四步：停止 Tracing
```bash
python3 skills/cdp-tab-tracing/cdp_tab_trace_stop.py \
  --server http://127.0.0.1:8765
```

### 查看结果
```bash
ls platform-core/dev/20260529_134500_trace_resultsDisclosureList/
# resultsDisclosureList.trace.json
# resultsDisclosureList.network.json
# resultsDisclosureList.interactions.json
# resultsDisclosureList.metadata.json
```

---

## 脚本位置
```
skills/cdp-tab-tracing/
├── cdp_tab_trace_server.py  # 常驻后台服务（含页面注入脚本）
├── cdp_tab_trace_start.py   # start 客户端
├── cdp_tab_trace_stop.py    # stop 客户端
├── cdp_tab_trace_status.py  # status 客户端
├── trace_runtime.py         # 公共逻辑模块
└── cdp_tab_tracing.py       # 旧版（文件轮询模式，保留参考）
```

---

## API 端点

### `GET /healthz`
健康检查。

### `GET /status`
查询 server 状态（含活跃 trace 信息）。

### `POST /start`
启动 trace（默认启用交互监听）。

请求体：
```json
{
  "cdpPort": "9222",
  "targetHint": "dashboard",
  "outputDir": "outputs/evidence",
  "outputBasename": "my-trace",
  "tracePreset": "ui-js-network",
  "traceCategories": [],
  "enableInteractionCapture": true,
  "compress": false
}
```

### `POST /stop`
停止 trace。

---

## 当前限制

1. **单 active trace 约束**
2. **xpath 为简化版**（基于 tagName + id/class/name + 层级，复杂场景可能需要增强）
3. **Server 退出风险**（进程崩溃时 trace 可能无法正常收尾）
4. **页面可能感知注入脚本**（但影响很小，标准做法）

---

## 适用场景

| 场景 | 推荐配置 |
|------|----------|
| **UI 交互回放脚本生成** | 默认配置（交互监听启用） |
| **交互 + 性能分析** | `--trace-preset ui-js-network` |
| **仅网络请求记录** | `enableInteractionCapture: false` |

---

## 参考资料

- Chrome Tracing Categories：https://chromium.googlesource.com/chromium/src.git/+/refs/heads/main/base/trace_event/trace_config.h
- addEventListener 与事件流：https://developer.mozilla.org/en-US/docs/Web/API/EventTarget/addEventListener