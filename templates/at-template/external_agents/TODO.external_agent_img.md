# TODO: 外部智能体图片自动保存设计

> **创建时间**: 2026-05-16
> **状态**: Draft（待讨论）

---

## 问题背景

外部智能体（如 ChatGPT、Kimi）可能生成图片（DALL-E 等），目前 runner.sh 无法自动保存这些图片到 task 目录。

---

## 设计方案讨论

### 方案 1: DOM 检测 + URL 提取

**原理：** 检测回复中的 `<img>` 元素，提取 src URL，下载保存。

```bash
# 检测图片元素
pw_cli eval "() => {
  const assistantMsg = document.querySelectorAll('[data-testid=\"assistant-message\"]');
  const lastMsg = assistantMsg[assistantMsg.length - 1];
  const images = lastMsg.querySelectorAll('img');
  return images.map(img => img.src).join(';');
}"

# 下载图片
curl -o "$TASK_DIR/artifacts/image_001.png" "$img_url"
```

**优点：**
- 直接、简单
- 可在 runner.sh 中实现

**缺点：**
- 图片 URL 可能是临时的（CDN）
- 可能需要处理认证/cookie
- 不同平台 DOM 结构不同

---

### 方案 2: Playwright 截图

**原理：** 对图片元素截图保存。

```bash
pw_cli screenshot "img[src*='dalle']" "$TASK_DIR/artifacts/dalle_001.png"
```

**优点：**
- 不需要处理 URL
- 直接获取视觉内容

**缺点：**
- 可能丢失原始分辨率
- 依赖元素选择器准确性

---

### 方案 3: 网络请求拦截

**原理：** 在 CDP 层拦截图片请求，记录 URL 或直接下载。

```javascript
// CDP 网络监控
page.on('response', async (response) => {
  if (response.url().includes('dalle') || response.headers()['content-type']?.startsWith('image/')) {
    const buffer = await response.body();
    // 保存到文件
  }
});
```

**优点：**
- 可获取原始图片数据
- 不依赖 DOM 结构

**缺点：**
- 需要在框架层实现（非 runner.sh）
- 实现复杂度高

---

### 方案 4: 特殊产物标记

**原理：** 在 return.json 或 trace.jsonl 中标记图片存在，由框架统一处理。

```json
{
  "status": "completed",
  "artifacts": [
    {
      "type": "image",
      "url": "https://...",  // 或本地路径
      "format": "png",
      "description": "DALL-E 生成的图片"
    }
  ]
}
```

**优点：**
- runner.sh 只负责标记，框架统一处理下载
- 可扩展到其他产物（视频、文件等）
- 前端可实时展示

**缺点：**
- 需要框架配合
- 图片 URL 有效期问题

---

## 推荐方案

**混合方案：方案 1 + 方案 4**

1. **runner.sh 层：**
   - 检测图片元素存在
   - 提取图片 URL
   - 尝试下载到 `$OUTPUT_DIR/artifacts/`
   - 在 return.json 中标记图片产物

2. **框架层：**
   - 读取 return.json 的 artifacts
   - 复制到 `$TASK_DIR/artifacts/`
   - 前端展示图片预览

---

## 实现细节

### runner.sh 图片检测

```bash
# 检测回复中的图片
detect_images() {
  pw_cli eval "() => {
    const assistantMsgs = document.querySelectorAll('[data-testid=\"assistant-message\"]');
    if (assistantMsgs.length === 0) return '';
    const lastMsg = assistantMsgs[assistantMsgs.length - 1];
    const images = lastMsg.querySelectorAll('img');
    const imgData = [];
    for (const img of images) {
      imgData.push({
        src: img.src,
        alt: img.alt || '',
        width: img.naturalWidth,
        height: img.naturalHeight
      });
    }
    return JSON.stringify(imgData);
  }" 2>&1 | sed -n '/^### Result/,/^### Ran/p' | sed '1d;$d' | tr -d '"'
}

# 下载图片
download_images() {
  local img_data="$1"
  python3 << PYEOF
import json
import os
import urllib.request

images = json.loads('$img_data')
output_dir = os.environ.get("OUTPUT_DIR", "") + "/artifacts"
os.makedirs(output_dir, exist_ok=True)

for i, img in enumerate(images):
    url = img.get('src', '')
    if not url.startswith('http'):
        continue
    filename = f"image_{i+1:03d}.png"
    filepath = os.path.join(output_dir, filename)
    try:
        urllib.request.urlretrieve(url, filepath)
        print(f"Downloaded: {filepath}")
        img['local_path'] = filepath
    except Exception as e:
        print(f"Failed to download {url}: {e}")

print(json.dumps(images))
PYEOF
}
```

### return.json 扩展

```json
{
  "runId": "run_...",
  "status": "completed",
  "replyContent": "...",
  "artifacts": [
    {
      "type": "image",
      "url": "https://...",
      "localPath": "$OUTPUT_DIR/artifacts/image_001.png",
      "format": "png",
      "width": 1024,
      "height": 1024,
      "description": "DALL-E 生成的图片"
    }
  ]
}
```

---

## 待讨论问题

1. **图片命名规则：** 如何生成唯一、有意义的文件名？
2. **图片有效期：** ChatGPT 生成的图片 URL 是否有时间限制？
3. **多平台适配：** Kimi、Qwen 等其他智能体是否也有图片生成？
4. **存储位置：** `$TASK_DIR/artifacts/` vs `$TASK_DIR/images/` vs `$TASK_DIR/assets/`？
5. **前端展示：** 如何在对话框架中实时展示图片？

---

## 下一步

1. 调研 ChatGPT 图片 URL 有效期
2. 测试 DOM 选择器准确性
3. 设计 artifacts 目录结构
4. 实现 runner.sh 图片检测函数
5. 框架层 artifacts 处理逻辑