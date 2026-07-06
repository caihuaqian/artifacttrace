//! API 接口定义 - 主入口
//!
//! 所有 API 函数从子模块重新导出，便于外部使用

// Task API
export {
  tasksList,
  tasksCreate,
  tasksGet,
  tasksUpdate,
  tasksBrowse,
  tasksSubscribe,
  type Task,
  type BrowseItem,
  type BrowseResult,
  type TasksUpdateParams,
  type TasksUpdateResult,
  type TasksSubscribeResult,
  type QueueItem,
} from './taskApi';

// Run API
export {
  runsStart,
  runsList,
  subscribeRunEvents,
  runsStop,
  runsDelete,
  runsGetQueue,
  runsCancelQueued,
  runsClearQueue,
  runsTokenStats,
  agentsSubscribe,
  agentsUnsubscribe,
  toolsCancel,
  toolsSwitchAsync,
  toolsListRunning,
  type Run,
  type RunStartContext,
  type RunDetail,
  type RunsListParams,
  type RunsListResponse,
  type TraceEvent,
  type TraceEventType,
  type ToolCallInfo,
  type DpmlTail,
  type DpmlHead,
  type DpmlDataRef,
  type BackgroundToolStatusInfo,
  type ToolsListRunningFilter,
  type ToolsSwitchAsyncResult,
  type AlgorithmRef,
  type SideEffect,
  type ExecutionStatus,
  type TraceSubscribeResult,
  type RunsTokenStatsResult,
} from './runApi';

// File API
export {
  fileRead,
  fileWrite,
  fileWriteWithProgress,
  fileDelete,
  fileInfo,
  fileCheckExternal,
  fileMove,
  fileCopyToClipboard,
  fileOpenInFileManager,
  filePasteFromClipboard,
} from './fileApi';

// Version API
export {
  fileVersionsList,
  fileVersionGet,
  fileVersionRestore,
  fileVersionDelete,
  type FileVersion,
  type FileVersionContent,
} from './versionApi';

// Agent API
export {
  agentsList,
  agentsGet,
  agentsCreate,
  agentsHistory,
  agentsHistoryMessages,
  agentsUpdate,
  agentsDelete,
  type Agent,
  type ToolPermissions,
  type AgentMetadata,
  type AgentHistoryRun,
  type AgentHistoryMessage,
  type AgentsCreateParams,
} from './agentApi';

// Artifact API
export {
  artifactsList,
  artifactsMark,
  artifactsUnmark,
  artifactsGlobalList,
  artifactsSearch,
  artifactsGet,
  artifactsTrace,
  artifactsReindex,
  artifactsFilters,
  artifactsInitIndex,
  artifactsIndexStatus,
  type ArtifactRecord,
  type RunRecord,
  type ArtifactsGlobalListParams,
  type ArtifactsGlobalListResponse,
  type ArtifactsTraceResponse,
  type ArtifactsReindexResponse,
  type ArtifactsFiltersResponse,
  type ArtifactsInitIndexResponse,
  type ArtifactsIndexStatusResponse,
} from './artifactApi';

// Settings API
export {
  settingsGet,
  settingsUpdate,
} from './settingsApi';

// Template API
export {
  templatesList,
  templatesGet,
  templatesCreate,
  templatesUpdate,
  templatesDelete,
  skillsList,
  skillsGet,
  skillsInfer,
  type TaskTemplateSummary,
  type TaskTemplate,
  type SkillSummary,
  type Skill,
  type InferredSkill,
} from './templateApi';

// History API
export {
  estimateTokens,
  runsEstimate,
  compactHistory,
  type TokenEstimateResponse,
  type CompactResultResponse,
  type EstimateResponse,
  type InjectionPlan,
  type InjectionItem,
  type ExcludedItem,
  type InjectMode,
  type ExcerptStrategy,
} from './historyApi';

// Trace API
export {
  traceGetRelations,
  traceGetRunRelations,
  type RunFileRelation,
  type TraceRelationsResponse,
  type RunRelationsResponse,
} from './traceApi';

// Docs API
export {
  docsUserGuideGet,
  docsUserGuideImageUrl,
} from './docsApi';

// Tools API
export {
  toolsList,
  type ToolInfo,
  type ToolsListResponse,
} from './toolsApi';

// Memory Import API
export {
  createImportRun,
  type ImportBatchResult,
  type MemoryIngestResult,
  type ImportSourceRequest,
  type ImportSourceResult,
  type CreateImportRunResponse,
  type TencentDbSeedResponse,
  listMemoryMarkdownFiles,
  getMemoryMarkdownFile,
  updateMemoryMarkdownFile,
  type MemoryMarkdownView,
  type MemoryMarkdownFileInfo,
  type ListMemoryMarkdownFilesResponse,
  type MemoryMarkdownFileDetail,
  type UpdateMemoryMarkdownFileRequest,
} from './memoryApi';

// Knowledge API
export {
  knowledgeStatus,
  knowledgeList,
  knowledgeSync,
  knowledgeRefreshToken,
  type KnowledgeStatusResponse,
  type KnowledgeListResponse,
  type KnowledgeInfo,
  type KnowledgeSyncRequest,
  type KnowledgeSyncResponse,
  type ArtifactSyncStatus,
  type SyncedFile,
  type FailedFile,
  type RefreshTokenResponse,
} from './knowledgeApi';

// Persistent Services API
export {
  listPersistentServices,
  getPersistentService,
  addPersistentService,
  updatePersistentService,
  deletePersistentService,
  startPersistentService,
  stopPersistentService,
  type PersistentServiceType,
  type ServiceStatus,
  type PersistentServiceConfig,
  type ServiceStatusResponse,
  type StartServiceResponse,
} from './persistentServicesApi';

//! Export prompt context (from runApi context)
export { tasksExportPrompt, type ExportPromptParams, type ExportPromptResult } from './exportApi';

// Legacy RunEvent type (deprecated, use TraceEvent)
export interface RunEvent {
  type: string;
  run_id?: string;
  agent_id?: string;
  task_id?: string;
  status?: string;
  content?: string;
  tool_name?: string;
  arguments?: unknown;
  result?: string;
  error?: string;
}