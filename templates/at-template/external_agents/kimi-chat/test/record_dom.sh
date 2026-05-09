#!/bin/bash
# 测试脚本：记录 Kimi 回复过程中的 DOM 状态变化

OUTPUT_DIR="/Users/huaqiancai/BDWare/03-27-artificaltrace/artifacttrace/templates/at-template/external_agents/kimi-chat/test"
SESSION_NAME="kimi_session"

mkdir -p "$OUTPUT_DIR"

# 记录 DOM 状态的函数
record_dom_state() {
  local round="$1"
  local output_file="$OUTPUT_DIR/state_${round}.json"

  playwright-cli -s=$SESSION_NAME eval "() => {
    // 检查各种可能的状态元素
    const allDivs = document.querySelectorAll('div');
    const allButtons = document.querySelectorAll('button');

    // 检查是否有停止生成按钮
    let stopBtn = null;
    allButtons.forEach(btn => {
      const class = btn.className || '';
      const text = btn.textContent || '';
      if (class.includes('stop') || class.includes('abort') || text.includes('停止') || text.includes('中断')) {
        stopBtn = { className: class, text: text.trim().substring(0, 30) };
      }
    });

    // 检查是否有 loading/spinner
    let loadingEl = null;
    allDivs.forEach(d => {
      const class = d.className || '';
      if (class.includes('loading') || class.includes('spinner') || class.includes('typing') || class.includes('generating')) {
        loadingEl = { className: class };
      }
    });

    // 检查 body 文本长度
    const bodyText = document.body.innerText;
    const textLen = bodyText.length;

    // 检查 '思考已完成' 数量
    const thinkingMatches = bodyText.match(/思考已完成/g);
    const thinkingCount = thinkingMatches ? thinkingMatches.length : 0;

    // 检查是否有 '问点难的' 按钮（完成标志）
    let hasAskHarderBtn = bodyText.includes('问点难的');

    // 检查最后一段有意义的内容
    const lines = bodyText.split('\\n').filter(l => l.length > 5);
    const lastLine = lines[lines.length - 1] || '';

    // 检查是否有 data-testid 或其他属性
    const testIds = [];
    document.querySelectorAll('[data-testid]').forEach(el => {
      testIds.push({
        testid: el.getAttribute('data-testid'),
        tag: el.tagName,
        class: el.className
      });
    });

    return {
      round: $round,
      hasStopBtn: !!stopBtn,
      stopBtn: stopBtn,
      hasLoading: !!loadingEl,
      loadingEl: loadingEl,
      textLen: textLen,
      thinkingCount: thinkingCount,
      hasAskHarderBtn: hasAskHarderBtn,
      lastLinePreview: lastLine.substring(0, 50),
      testIds: testIds.slice(0, 10),  // 只取前10个
      timestamp: Date.now()
    };
  }" 2>&1 | sed -n '/^### Result/,/^### Ran/p' | sed '1d;$d' > "$output_file"

  echo "Round $round: saved to $output_file"
}

# 循环记录 10 次
for i in {1..10}; do
  record_dom_state $i
  sleep 2
done

echo "All states recorded. Check $OUTPUT_DIR for results."