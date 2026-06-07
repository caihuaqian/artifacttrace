//! 页面脚本。
//!
//! 这里集中存放注入 Qwen 页面的 JavaScript。
//! 如果后面 Qwen 改 DOM，优先改这个文件。

/// 检查 Qwen 是否登录。
pub const CHECK_LOGIN_STATE: &str = r#"
() => {
  const text = document.body?.innerText || "";
  const controls = Array.from(document.querySelectorAll("button,a,[role='button']"));
  const loginButtonCount = controls.filter((el) => {
    const label = [
      el.innerText || "",
      el.getAttribute("aria-label") || "",
      el.getAttribute("title") || ""
    ].join(" ");
    return /(登录|登陆|Login|Sign in)/i.test(label) &&
      !/(退出登录|注销|Log out|Logout)/i.test(label);
  }).length;

  const hasChatInput = !!document.querySelector(
    "[contenteditable='true'][role='textbox'], textarea, [role='textbox']"
  );

  const loginRequired = loginButtonCount > 0 && !hasChatInput;

  return JSON.stringify({
    url: window.location.href,
    has_chat_input: hasChatInput,
    login_required: loginRequired,
    text_sample: text.slice(0, 500)
  });
}
"#;

/// 检查左侧历史列表中当前可见的候选数量。
///
/// Qwen 用 div[draggable="true"] 渲染历史对话。
pub const INSPECT_HISTORY_LIST: &str = r#"
() => {
  const list = document.querySelector('[role="list"]');
  if (!list) return JSON.stringify({ item_count: 0 });

  const items = Array.from(list.querySelectorAll('div[draggable="true"]'));

  return JSON.stringify({ item_count: items.length });
}
"#;

/// 向下滚动左侧历史列表。
pub const SCROLL_HISTORY_LIST: &str = r#"
() => {
  const list = document.querySelector('[role="list"]');
  if (!list) return JSON.stringify({
    ok: false,
    moved: false,
    at_bottom: true,
    error: "no list"
  });

  function scrollContainerOf(element) {
    let current = element;
    while (current) {
      if (current.scrollHeight > current.clientHeight + 8) {
        return current;
      }
      current = current.parentElement;
    }
    return document.scrollingElement || document.documentElement;
  }

  const container = scrollContainerOf(list);
  const before = container.scrollTop;
  const step = Math.max(container.clientHeight * 0.85, 420);
  container.scrollTop = Math.min(
    container.scrollTop + step,
    container.scrollHeight - container.clientHeight
  );
  const after = container.scrollTop;
  const moved = Math.abs(after - before) > 2;
  const atBottom = after + container.clientHeight >= container.scrollHeight - 4;

  return JSON.stringify({
    ok: true,
    moved,
    at_bottom: atBottom,
    error: null
  });
}
"#;

/// 从当前打开的对话页面中提取消息。
///
/// Rust 代码先点击左侧对话条目，等页面加载后执行这个脚本。
///
/// Qwen 的对话页面按 `.chat-round` 容器组织每一轮对话，
/// 每个容器内包含 question（用户消息）和 answer（助手回复）。
/// 使用 `[class*="..."]` 模糊匹配以兼容 class 名中的 hash 后缀。
pub const EXTRACT_CONVERSATION: &str = r#"
() => {
  function cleanText(value) {
    return (value || "")
      .replace(/\u00a0/g, " ")
      .replace(/[ \t]+\n/g, "\n")
      .replace(/\n{3,}/g, "\n\n")
      .trim() || null;
  }

  const urlMatch = window.location.pathname.match(/\/chat\/([^/?#]+)/);
  const conversationId = urlMatch ? urlMatch[1] : "";

  const allRounds = document.querySelectorAll('.chat-round');
  const rounds = [];

  for (const round of allRounds) {
    const questionEl = round.querySelector('[class*="message-select-wrapper-question"]');
    const answerEl = round.querySelector('[class*="message-select-wrapper-answer"]');

    const user = questionEl ? (cleanText(questionEl.innerText) || '[图片]') : null;
    const assistant = answerEl ? (cleanText(answerEl.innerText) || '[图片]') : null;

    if (user || assistant) {
      rounds.push({ user, assistant });
    }
  }

  return JSON.stringify({ conversation_id: conversationId, title: null, rounds });
}
"#;
