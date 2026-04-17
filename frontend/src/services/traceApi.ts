//! Trace API endpoints

import { getWsClient } from './ws';
import type { WsMessage } from './ws';
import type { RunRecord } from './artifactApi';

//! Run-File relation record
export interface RunFileRelation {
  run_id: string;
  step_id?: string;
  task_id: string;
  data_id: string;
  data_type: string;
  relation_type: 'read' | 'write' | 'modify';
  created_at: number;
}

//! Trace relations response (query by data_id)
export interface TraceRelationsResponse {
  data_id: string;
  produced_by: Array<{
    run_id: string;
    step_id?: string;
    task_id: string;
    data_id: string;
    data_type: string;
    relation_type: string;
  }>;
  used_by: Array<{
    run_id: string;
    step_id?: string;
    task_id: string;
    data_id: string;
    data_type: string;
    relation_type: string;
  }>;
  runs: RunRecord[];
  indirect_runs?: RunRecord[];
  history_relations?: {
    predecessors: Array<{ from_run: string; to_run: string }>;
    successors: Array<{ from_run: string; to_run: string }>;
  };
}

//! Run relations response (query by run_id)
export interface RunRelationsResponse {
  run_id: string;
  produced: Array<{
    run_id: string;
    step_id?: string;
    task_id: string;
    data_id: string;
    data_type: string;
    relation_type: string;
  }>;
  used: Array<{
    run_id: string;
    step_id?: string;
    task_id: string;
    data_id: string;
    data_type: string;
    relation_type: string;
  }>;
  run?: RunRecord;
  history_context?: {
    predecessor?: RunRecord;
    successors: RunRecord[];
    position: number;
    total_runs: number;
  };
}

export async function traceGetRelations(dataId: string, taskId?: string): Promise<TraceRelationsResponse> {
  const params = taskId ? { data_id: dataId, task_id: taskId } : { data_id: dataId };
  const response: WsMessage = await getWsClient().send('trace.get_relations', params);
  if (response.payload && typeof response.payload === 'object') {
    return response.payload as TraceRelationsResponse;
  }
  throw new Error('Invalid response');
}

export async function traceGetRunRelations(runId: string): Promise<RunRelationsResponse> {
  const response: WsMessage = await getWsClient().send('trace.get_relations', { run_id: runId });
  if (response.payload && typeof response.payload === 'object') {
    return response.payload as RunRelationsResponse;
  }
  throw new Error('Invalid response');
}