# Configuration

## Chrome Browser Management

If agent needs to operate browser, need to configure Chrome:

![Chrome Settings](images/chrome-settings.png)

### Configuration Items

- **Chrome Path**: Chrome executable file path
- **Debug Port**: Chrome debug port (default 9222)
- **User Data Directory**: Chrome user data storage location

### Starting Chrome

1. Click **Detect** to auto-find Chrome path
2. Click **Start Chrome** to start debug mode

After start, status shows **Running**.

### Stopping Chrome

Click **Stop** button to terminate Chrome process.

## MCP Servers

MCP (Model Context Protocol) servers provide additional tools:

![MCP Settings](images/mcp-settings.png)

### Adding Server

1. Click **Add Server**
2. Fill configuration:
   - **Name**: Server identifier
   - **Type**: Stdio (local process) or HTTP (remote service)
   - **Command/URL**: Startup command or service address
3. Click save

### Managing Servers

- **Edit**: Modify server configuration
- **Delete**: Remove server
- **Restart**: Restart Stdio type server (reload tools)

## Model Configuration

### Default Model

Set global default AI model:

![Model Settings](images/model-settings.png)

Format: `provider/modelId`

Examples:
- `anthropic/claude-sonnet-4-5`
- `openai/gpt-4o`

### Model Providers

Configure multiple model providers:

1. Click **Add Provider**
2. Fill API Key and configuration
3. Save and can use in agent settings

## Trace Configuration

Control detail level of trace records:

| Configuration | Description |
|--------------|-------------|
| **Text Truncation** | Max characters for text content in trace |
| **Tool Truncation** | Max characters for tool calls in trace |
| **Keep Recent Runs** | Number of recent Runs to keep when compacting history |

## API Configuration

Backend service connection configuration:

- **Host**: Backend service address
- **Port**: Backend service port

Default: `127.0.0.1:8080`

---

Return to [Quick Start](quick-start) to start again.