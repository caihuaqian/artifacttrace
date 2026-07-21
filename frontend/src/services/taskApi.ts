//! Task API endpoints

import { getWsClient } from './ws';
import type { WsMessage } from './ws';

export interface Task {
  id: string;
  title: string;
  status: string;
  created_at: string;
  updated_at: string;
  total_input_tokens?: number;
  total_output_tokens?: number;
  marked_status?: 'completed' | 'in_progress';
}

export interface BrowseItem {
  name: string;
  type: 'folder' | 'file';
  path: string;
  ext?: string;
  size?: number;
  is_artifact?: boolean;
  mtime?: number;
}

export interface BrowseResult {
  task_id: string;
  path: string | null;
  folders: BrowseItem[];
  files: BrowseItem[];
}

export async function tasksList(): Promise<Task[]> {
  const response: WsMessage = await getWsClient().send('tasks.list', {});
  if (response.payload && typeof response.payload === 'object') {
    const payload = response.payload as { tasks: Task[] };
    return payload.tasks || [];
  }
  return [];
}

export async function tasksCreate(title: string, templateId?: string, description?: string): Promise<Task> {
  const payload = templateId || description
    ? { title, template_id: templateId, description }
    : { title };
  const response: WsMessage = await getWsClient().send('tasks.create', payload);
  if (response.payload && typeof response.payload === 'object') {
    const payload = response.payload as { task: Task };
    return payload.task;
  }
  throw new Error('Invalid response');
}

export async function tasksGet(taskId: string): Promise<Task> {
  const response: WsMessage = await getWsClient().send('tasks.get', { task_id: taskId });
  if (response.payload && typeof response.payload === 'object') {
    const payload = response.payload as { task: Task };
    return payload.task;
  }
  throw new Error('Invalid response');
}

export interface TasksUpdateParams {
  task_id: string;
  marked_status?: 'completed' | 'in_progress' | null;
  title?: string;
}

export interface TasksUpdateResult {
  task_id: string;
  marked_status?: string;
  marked_at?: string;
  updated?: boolean;
}

export async function tasksUpdate(params: TasksUpdateParams): Promise<TasksUpdateResult> {
  const response: WsMessage = await getWsClient().send('tasks.update', params);
  if (response.payload && typeof response.payload === 'object') {
    return response.payload as TasksUpdateResult;
  }
  throw new Error('Invalid response');
}

export async function tasksBrowse(taskId: string, path?: string): Promise<BrowseResult> {
  const payload = path ? { task_id: taskId, path } : { task_id: taskId };
  const response: WsMessage = await getWsClient().send('tasks.browse', payload);
  if (response.payload && typeof response.payload === 'object') {
    return response.payload as BrowseResult;
  }
  throw new Error('Invalid response');
}

export interface TasksSubscribeResult {
  subscribed: boolean;
  running_count: number;
  history_count?: number;
  queue_count?: number;
  agent_queues?: Record<string, QueueItem[]>;
  message?: string;
}

export async function tasksSubscribe(taskId: string): Promise<TasksSubscribeResult> {
  const response: WsMessage = await getWsClient().send('tasks.subscribe', { task_id: taskId });
  if (response.payload && typeof response.payload === 'object') {
    return response.payload as TasksSubscribeResult;
  }
  throw new Error('Invalid response');
}

//! Queue item info (shared with runApi)
export interface QueueItem {
  queue_id: string;
  task_id: string;
  agent_id: string;
  enqueued_at: number;
  prompt_summary: string;
  call_from?: string;
  depth: number;
}