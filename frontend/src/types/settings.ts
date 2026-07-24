//! Settings 类型定义
//!
//! 与后端 Rust 结构体保持一致

// ============================================================================
// Settings (settings.json)
// ============================================================================

export interface Settings {
  token: string;
  workspacePath: string;
  defaultModel?: string;
  api: ApiConfig;
  modelProviders: Record<string, ModelProvider>;
  mcpServers?: McpServerConfig[];
  trace?: TraceConfig;
  /** File-memory changes take effect after the service restarts. */
  fileMemory?: FileMemoryConfig;
  // History Compact 配置
  compactKeepRecent?: number;
  autoCompact?: AutoCompactConfig;
  // 多智能体调度配置
  maxAgentDepth?: number;
  maxCallagentPerRun?: number;
  runTimeoutSeconds?: number;
}

export interface AutoCompactConfig {
  enabled: boolean;
  thresholdTokens: number;
  minRunsToCompact: number;
  maxRetries: number;
}

export interface ApiConfig {
  host: string;
  port: number;
}

export interface ModelProvider {
  baseUrl: string;
  apiKey: string;
  api: string;
  models: ModelDefinition[];
}

export interface ModelDefinition {
  id: string;
  name: string;
  api: string;
  reasoning?: boolean;
  input?: string[];
  cost: ModelCost;
  contextWindow: number;
  maxTokens: number;
}

export interface ModelCost {
  input: number;
  output: number;
  cacheRead?: number;
  cacheWrite?: number;
}

export interface McpServerConfig {
  name: string;
  transport: McpTransportConfig;
  enabled: boolean;
}

export type McpTransportConfig =
  | { type: 'http'; url: string }
  | { type: 'stdio'; command: string; args?: string[]; env?: Record<string, string> };

export interface TraceConfig {
  textTrunc: number;
  toolTrunc: number;
}

export type FileMemoryProfile = 'code' | 'literature';

export interface FileMemoryConfig {
  enabled: boolean;
  facets: boolean;
  /** Explicit content profile; never inferred from a file name or extension. */
  profile: FileMemoryProfile;
  /** Model key in provider/modelId format. Required when enabled. */
  model: string;
  maxFacets: number;
  maxRecent: number;
}

// ============================================================================
// Agent (agent.json)
// ============================================================================

export interface Agent {
  id: string;
  name: string;
  description?: string;
  avatar?: string;
  defaultModel?: string;
  toolPermissions: ToolPermissions;
  metadata: AgentMetadata;
}

export interface ToolPermissions {
  mode: 'all' | 'whitelist' | 'blacklist';
  allowed: string[];
  denied: string[];
}

export interface AgentMetadata {
  version: string;
  createdAt?: string;
  createdBy?: string;
}

// ============================================================================
// API Types
// ============================================================================

export interface SettingsGetResponse {
  settings: Settings;
  mcp_status?: Record<string, 'connected' | 'disconnected' | 'error'>;
  /** Updating fileMemory requires restarting the service. */
  fileMemoryRestartRequiredOnUpdate?: boolean;
}

export interface SettingsUpdateParams {
  defaultModel?: string;
  api?: Partial<ApiConfig>;
  modelProviders?: Record<string, ModelProvider>;
  mcpServers?: McpServerConfig[];
  trace?: Partial<TraceConfig>;
  fileMemory?: Partial<FileMemoryConfig>;
  compactKeepRecent?: number;
  autoCompact?: Partial<AutoCompactConfig>;
  // 多智能体调度配置
  maxAgentDepth?: number;
  maxCallagentPerRun?: number;
  runTimeoutSeconds?: number;
}

export interface SettingsUpdateResponse {
  settings: Settings;
  success: boolean;
  /** True when fileMemory was included; restart before relying on the new values. */
  restartRequired?: boolean;
}

export interface AgentUpdateParams {
  agent_id: string;
  name?: string;
  description?: string;
  avatar?: string;
  default_model?: string;
  tool_permissions?: ToolPermissions;
}

export interface AgentUpdateResponse {
  agent: Agent;
}