//! Task channel store - redirect to modular structure
//!
//! This file re-exports from store/taskChannel/ for backward compatibility.
//! New imports should use: import { ... } from '../store/taskChannel';

export {
  useTaskChannelStore,
  createUserMessage,
  type RunState,
  type AgentQueueState,
  type TaskRunsState,
  type PendingQueueItem,
  type TaskChannelStore,
} from './taskChannel/index';