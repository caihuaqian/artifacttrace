# Using Agents

## What is an Agent?

An Agent is an AI assistant that executes tasks. Each agent has:

- **Name**: Used to mention in conversation (e.g., `@Snail`)
- **Description**: Explains agent's purpose
- **Model Configuration**: Which AI model to use
- **Tool Permissions**: Which tools can be used

## Agent List

Click **Agents** in left navigation bar to see all available agents.

![Agent List](images/agent-list.png)

## Conversing with Agents

### Workspace Chat Mode

In task detail page, use **Workspace Chat** to collaborate with agents:

![Workspace Chat](images/workspace-chat.png)

In input box:
- Enter message content
- Use `@AgentName` to specify executor
- Press Enter to send

Example:

```
Please analyze the TODO.md file and summarize main tasks. @Snail
```

### Multi-Agent Collaboration

You can send messages to multiple agents simultaneously:

```
Please each analyze files in design/ directory. @Snail @Analyzer
```

Agents will execute independently, results shown in workspace chat.

### Selected Text Operations (Advanced Feature)

**After selecting a piece of text**, you can:

- **Edit and modify** — Let the agent directly modify the selected content
- **Expand and improve** — Let the agent expand or optimize the selected paragraph
- **Explain and clarify** — Ask about the specific meaning of the selected content

How to operate:
1. Use mouse to select the text you want to operate on
2. Right-click or use shortcut to bring up the operation menu
3. Enter instruction, such as "Help me optimize this expression" or "Explain what this means"

The agent will precisely operate based on your selection, avoiding ambiguity.

---

## 📂 Agent's File Awareness Capability

**Agents can view the currently open file**

When you click and open a file in the task detail page's left file tree:

- ✅ Agent can see the complete content of that file
- ✅ Agent knows which line you're viewing (through cursor position)
- ❌ But can only see **the currently open 1 file**

> 💡 **Tip**: If you need the agent to process multiple files, please specify the file name explicitly in the message or use `@file` to mention it.

### File Awareness Example

If you opened `README.md` and selected a piece of text:

```
Please help me make this paragraph more professional. @Snail
```

The agent will:
1. Know the currently open file is `README.md`
2. Identify the specific text you selected
3. Provide precise modification suggestions based on context

---

## Viewing Execution Status

Above workspace chat shows:

- **Running**: Agent is executing
- **Queued**: Agent busy, message waiting
- **Completed**: Execution finished, view results

## Agent Mode vs Task Mode

| Mode | Description | Use Case |
|------|-------------|----------|
| **Task Mode** | Chat in workspace chat of task detail page, can access task files | **Daily work** — Handle specific tasks, operate files |
| **Agent Mode** | Chat separately in agent page, not associated with specific task | **Configuration testing** — Debug agents, verify tool permissions |

### ⚠️ Important Note: Purpose of Agent Mode

**Agent Mode is NOT for daily work**! Its main purposes are:

1. **Chat with agent** — Quickly test agent response
2. **Configure personality** — Adjust agent behavior by modifying `AGENTS.md`
3. **Set tool preferences** — Customize tool usage rules by modifying `TOOLS.md`

### Two Ways to Configure Agents

#### Method 1: UI Interface Configuration
- Click **Settings** in left sidebar → Select agent → Edit configuration

#### Method 2: Direct File Editing (Recommended for developers)
Find the agent's configuration files in the workspace:

```bash
./agents/{agentId}/AGENTS.md    # Personality, role, instructions
./agents/{agentId}/TOOLS.md     # Tool usage preferences
```

Edit these `.md` files directly, changes take effect without restarting service.

---

**Best Practices**:
- ✅ Use **Task Mode** for daily work (has file context)
- ✅ Use **Agent Mode** to debug and configure agents (no task association)
- ❌ Avoid executing actual work tasks in Agent Mode (cannot access task files)

## Configuring Agents

Click **Settings** in left sidebar, select agent to configure:

### Basic Info

- **Name**: Agent identifier
- **Description**: Purpose description
- **Avatar**: Display icon (emoji)

### Model Configuration

- **Default Model**: Specify AI model to use

### Tool Permissions

Control which tools agent can use:

- **Allow All**: Allow all tools
- **Whitelist**: Only allow specified tools
- **Blacklist**: Disable specified tools

## Creating Agents

1. Click **Create New Agent**
2. Enter name and description
3. Configure model and permissions
4. Click **Save**

New agent automatically creates config file (AGENTS.md), can edit later.

## Next Steps

- [Task Management](tasks) - Learn how to create and manage tasks
- [Viewing Traces](trace) - Learn how to view execution process