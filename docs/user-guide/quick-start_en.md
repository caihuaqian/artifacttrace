# Quick Start

## What is ArtifactTrace?

ArtifactTrace (Snail) is a trace-driven AI agent workflow framework. It helps you:

- Create and manage tasks
- Collaborate with AI agents to complete work
- Track every execution process
- Manage output files (Artifacts)

## Basic Concepts

| Concept | Description |
|---------|-------------|
| **Task** | A work goal, such as "analyze data", "write report" |
| **Agent** | An AI assistant that executes tasks, understands instructions, operates files |
| **Run** | An execution process, including agent thoughts, tool calls, outputs |
| **Artifact** | Outputs such as generated files, reports, code |
| **Trace** | Execution trace, recording the complete Run process |

---

## 🚀 Why Choose ArtifactTrace?

### Core Advantage: Output + Provenance = Trustworthy Results

```text
┌─────────────────────────────────────────────────────────┐
│  Only Artifact, no Trace                                │
│  ✅ Can see the result                                   │
│  ❌ But don't know how it was produced                   │
└─────────────────────────────────────────────────────────┘

┌─────────────────────────────────────────────────────────┐
│  Only Trace, no Artifact                                │
│  ✅ Can see the process                                  │
│  ❌ But no truly deliverable, reusable output           │
└─────────────────────────────────────────────────────────┘

┌─────────────────────────────────────────────────────────┐
│  ✅ ArtifactTrace: Output and Provenance together        │
│     • Deliverable output                                 │
│     • Traceable provenance                               │
│     • Trustworthy results, verifiable sources            │
└─────────────────────────────────────────────────────────┘
```

### Key Differences from Other Frameworks

| Dimension | Ordinary Agent Frameworks | ArtifactTrace |
|-----------|--------------------------|---------------|
| **Main Focus** | Executor (who did it) | Output (what was produced) |
| **Trace Records** | Agent behavior logs | Artifact formation chains |
| **Intermediate Outputs** | Process byproducts | First-class citizens, manageable and reusable |
| **Multi-model Collaboration** | Outputs scattered across multiple traces | Collaborate around the same output chain |
| **Persistence** | Disappears when conversation ends | Outputs persist, can be derived and accumulated |

> 💡 **Core Philosophy**: Agents may change, but Artifacts are the persistent objects that truly accumulate.

---

## Starting the System

### 1. Start Backend

Run in terminal:

```bash
cd workspace
./at serve
```

Backend service will start at `127.0.0.1:8080`.

### 2. Open Frontend

Visit `http://localhost:8080` in browser.

![Homepage](images/homepage.png)

## Interface Overview

The system interface has several main areas:

### Left Navigation Bar

![Sidebar](images/sidebar.png)

- **Tasks**: View all task list
- **Artifacts**: View all output files
- **Agents**: Manage agent configurations
- **Docs**: View user guide (this page)
- **Settings**: System configuration

### Task Detail Page

![Task Detail Page](images/task-detail.png)

- **File Area**: Browse and edit task-related files
- **Workspace Chat**: Collaborate with agents through conversation
- **Overview**: View Run execution records and status

## Creating Your First Task

1. Click **Tasks** in left sidebar
2. Click **New** button
3. Enter task name (e.g., "04-14-demo")
4. Click task to enter detail page
5. In workspace chat input, enter message and use `@AgentName` to specify executor

Example:

```
Please create a README.md file with project introduction. @Snail
```

## Next Steps

Read the following documents to learn more:

- [Task Management](tasks) - Create and manage tasks
- [Using Agents](agents) - Collaborate with agents
- [File Operations](files) - Browse and edit files
- [Viewing Traces](trace) - View execution process