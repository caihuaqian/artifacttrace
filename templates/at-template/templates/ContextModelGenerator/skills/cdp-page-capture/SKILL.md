# Skill: 通过给定 CDP 端口抓取已打开网页的截图、HTML 与 Accessibility Snapshot

## 目的
给定一个已开启的 Chrome/Chromium DevTools Protocol（CDP）端口，连接到当前浏览器中的某个已打开页面，并一次性产出三类页面证据：
- 页面截图
- 页面 HTML
- Playwright Accessibility Snapshot（无障碍快照）

## 适用场景
- 浏览器已由外部启动，并开启了 `--remote-debugging-port`
- 已知 CDP 端口，例如 `9222`
- 需要复用现有浏览器会话，而不是重新启动新浏览器
- 需要保留某个当前页面的多模态证据，而不只是截图
- 需要为页面状态采集、页面结构分析、上下文建模提供原始材料

## 输入参数说明
当前脚本通过环境变量传参。

### 核心参数
- `CDP_PORT`
  - 含义：要连接的 Chrome / Chromium CDP 端口
  - 默认值：`9222`
  - 示例：`9222`

- `TARGET_HINT`
  - 含义：目标页面识别提示
  - 匹配方式：按“页面标题包含”或“页面 URL 包含”进行匹��
  - 默认值：空字符串
  - 说明：不传时默认选择第一个已打开页面
  - 示例：`dashboard`、`成果披露草稿`

- `OUTPUT_DIR`
  - 含义：输出目录
  - 默认值：`outputs/evidence`
  - 说明：脚本会在该目录下生成三类文件
  - 示例：`outputs/evidence`

- `OUTPUT_BASENAME`
  - 含义：输出文件基础名，不带扩展名
  - 默认值：`cdp-page-capture`
  - 说明：脚本会基于这个基础名生成：
    - `${OUTPUT_DIR}/${OUTPUT_BASENAME}.png`
    - `${OUTPUT_DIR}/${OUTPUT_BASENAME}.html`
    - `${OUTPUT_DIR}/${OUTPUT_BASENAME}.accessibility.json`
  - 示例：`ipms-dashboard-capture`

- `FULL_PAGE`
  - 含义：截图是否使用全页模式
  - 默认值：`true`
  - 可选值：`true` / `false`

## 输出
脚本会生成三类文件：
- `${OUTPUT_DIR}/${OUTPUT_BASENAME}.png`：页面截图
- `${OUTPUT_DIR}/${OUTPUT_BASENAME}.html`：页面当前 HTML
- `${OUTPUT_DIR}/${OUTPUT_BASENAME}.accessibility.json`：无障碍快照

同时输出标准输出 JSON，包含：
- `ok`
- `cdpPort`
- `title`
- `url`
- `outputs`
- `matchedCandidates`

## 前置条件
1. 本机已有 Chrome/Chromium 进程，且使用了类似参数启动：
   - `--remote-debugging-port=9222`
2. 目标页面已经在该浏览器中打开
3. 本地 Python 环境可使用 Playwright

## 执行步骤
### 方式 A：用 Python Playwright 连接 CDP 并抓取三类证据
脚本位置：`cdp_page_capture.py`

推荐最小命令：
```bash
mkdir -p outputs/evidence
CDP_PORT=9222 \
TARGET_HINT='dashboard' \
OUTPUT_DIR='outputs/evidence' \
OUTPUT_BASENAME='ipms-dashboard-capture' \
FULL_PAGE=true \
python3 skills/cdp-page-capture/cdp_page_capture.py
```

## 参数组合示例
### 示例 1：抓取 dashboard 页面
```bash
CDP_PORT=9222 \
TARGET_HINT='dashboard' \
OUTPUT_DIR='outputs/evidence' \
OUTPUT_BASENAME='ipms-dashboard-capture' \
FULL_PAGE=true \
python3 skills/cdp-page-capture/cdp_page_capture.py
```

输出文件：
- `outputs/evidence/ipms-dashboard-capture.png`
- `outputs/evidence/ipms-dashboard-capture.html`
- `outputs/evidence/ipms-dashboard-capture.accessibility.json`

### 示例 2：抓取“成果披露草稿”页面
```bash
CDP_PORT=9222 \
TARGET_HINT='成果披露草稿' \
OUTPUT_DIR='outputs/evidence' \
OUTPUT_BASENAME='disclosure-draft-capture' \
FULL_PAGE=true \
python3 skills/cdp-page-capture/cdp_page_capture.py
```

输出文件：
- `outputs/evidence/disclosure-draft-capture.png`
- `outputs/evidence/disclosure-draft-capture.html`
- `outputs/evidence/disclosure-draft-capture.accessibility.json`

### 示例 3：不传 `TARGET_HINT`，默认抓取第一个已打开页面
```bash
CDP_PORT=9222 \
OUTPUT_DIR='outputs/evidence' \
OUTPUT_BASENAME='first-open-page' \
FULL_PAGE=false \
python3 skills/cdp-page-capture/cdp_page_capture.py
```

输出文件：
- `outputs/evidence/first-open-page.png`
- `outputs/evidence/first-open-page.html`
- `outputs/evidence/first-open-page.accessibility.json`

## 页面选择规则
- 若提供 `TARGET_HINT`，优先匹配标题或 URL 中包含该片段的页面
- 若有多个匹配，默认取第一个匹配页
- 若未提供 `TARGET_HINT`，默认取第一个已打开页

## 产物说明
### 1. 截图
- 用于保留页面视觉状态
- 默认全页截图

### 2. HTML
- 使用 `page.content()` 获取当前页面 HTML
- 适合后续 DOM 结构分析、文本抽取、页面状态复查

### 3. Accessibility Snapshot
- 使用 `page.accessibility.snapshot()` 获取
- 反映 Playwright 视角下的可访问性树结构
- 适合后续做语义结构、可见内容摘要、交互组件层次分析

## 验证要点
- `http://127.0.0.1:<port>/json/version` 可访问
- Python Playwright 可成功 `connect_over_cdp`
- 三个输出文件都存在
- 输出文件可正常读取

## 常见问题
### 1. 连接失败
检查：
- 浏览器是否用正确的 `--remote-debugging-port` 启动
- 端口是否被占用或不可访问
- 是否误连到非 Chromium 内核浏览器

### 2. 找不到目标页
检查：
- 目标页面是否真的已打开
- `TARGET_HINT` 是否过于严格
- 页面是否在其他浏览器实例中

### 3. HTML 或 Accessibility Snapshot 与视觉状态不完全一致
可能原因：
- 页面存在异步加载
- 页面包含动态渲染或前端状态延迟提交
- 截图、DOM、可访问性树本身就是不同层面的观察结果

可尝试：
- 截取前手动确认页面稳定
- 必要时在脚本中加入等待逻辑

## 结果记录建议
建议将以下信息一并保存到执行记录：
- 使用的端口
- 目标页匹配规则
- 实际命中的页面标题与 URL
- 三类输出文件路径
- 失败时的错误信息
