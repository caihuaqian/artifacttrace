import { useMemo, useState, useCallback, useEffect, useRef } from 'react';
import {
  ReactFlow,
  Background,
  Controls,
  MiniMap,
  MarkerType,
  useNodesState,
  useEdgesState,
  Position,
  Handle,
} from '@xyflow/react';
import type { Node, Edge, NodeProps } from '@xyflow/react';
import '@xyflow/react/dist/style.css';
import { Typography, Tag, Tooltip, Spin } from 'antd';
import {
  PlayCircleOutlined,
  FileOutlined,
  UserOutlined,
  EyeOutlined,
  EditOutlined,
  PlusOutlined,
  MinusOutlined,
} from '@ant-design/icons';
import type { RunRecord, TraceRelationsResponse, RunRelationsResponse, TraceEvent } from '../services/api';
import { traceGetRunRelations, traceGetRelations, runsHistory } from '../services/api';

const { Text } = Typography;

// ============================================================================
// Constants
// ============================================================================

const RUN_COLUMN_X = 600;
const DATA_COLUMN_X = 50;
const ROW_HEIGHT = 160; // Increased to reduce overlap
const DATA_ITEM_WIDTH = 280;
const RUN_CARD_WIDTH = 240;
const RUN_CARD_HEIGHT = 100; // Increased for expanded content
const ANIMATION_DURATION = 300; // ms for smooth position transitions

// Edge colors
const EDGE_COLORS = {
  write: '#fa8c16',   // orange - for write/modify
  read: '#1677ff',    // blue - for read
  rw: '#722ed1',      // purple - for read+write
};

// Helper function to get edge markers based on relation type
// Edge direction is always: DATA -> RUN
// - Write: arrow at DATA side (source, markerStart)
// - Read: arrow at RUN side (target, markerEnd)
// - RW: arrows on both sides
function getEdgeMarkers(relationType: string): {
  markerStart?: { type: MarkerType; color: string };
  markerEnd?: { type: MarkerType; color: string };
  color: string;
  strokeDasharray?: string;
} {
  const color = relationType === 'rw' ? EDGE_COLORS.rw :
                relationType === 'read' ? EDGE_COLORS.read : EDGE_COLORS.write;

  if (relationType === 'rw') {
    // Both sides have arrows
    return {
      markerStart: { type: MarkerType.ArrowClosed, color },
      markerEnd: { type: MarkerType.ArrowClosed, color },
      color,
    };
  } else if (relationType === 'read') {
    // Arrow at RUN side (target)
    return {
      markerEnd: { type: MarkerType.ArrowClosed, color },
      color,
      strokeDasharray: '5,5',
    };
  } else {
    // Write/modify: arrow at DATA side (source)
    return {
      markerStart: { type: MarkerType.ArrowClosed, color },
      color,
    };
  }
}

// ============================================================================
// Types
// ============================================================================

// Node status for tracking state, relations, and connections
interface NodeStatus {
  // Node identification
  id: string;
  nodeType: 'run' | 'data';
  // Core data
  runRecord?: RunRecord;
  dataInfo?: {
    data_id: string;
    data_type: string;
    relation_type?: string;
    task_id?: string;
  };
  // For run nodes: user_message content (extracted from trace events)
  userMessage?: string;
  // Trace events (loaded when expanded)
  traceEvents?: TraceEvent[];
  // Expansion state
  expanded: boolean;
  // Loading state
  isLoading: boolean;
  // Is center data (never hidden)
  isCenter: boolean;
  // Relations from API calls
  runRelations?: RunRelationsResponse;  // For run nodes
  dataRelations?: TraceRelationsResponse;  // For data nodes
  // Connected node IDs (populated during render)
  connectedNodeIds: Set<string>;
}

// Node data for rendering
type TraceNodeData = {
  label: string;
  nodeType: 'run' | 'data';
  status: NodeStatus;
  // Computed for rendering
  visibleEdgeCount: number;
};

// ============================================================================
// Node Components
// ============================================================================

// Run Card Node
function RunCardNode({ data }: NodeProps<Node<TraceNodeData>>) {
  const nodeData = data as TraceNodeData;
  const status = nodeData.status;
  const runRecord = status.runRecord;

  return (
    <div
      style={{
        padding: '12px 16px',
        borderRadius: '8px',
        background: '#fff',
        border: `2px solid ${runRecord?.status === 'completed' ? '#52c41a' : runRecord?.status === 'failed' ? '#ff4d4f' : '#1677ff'}`,
        minWidth: RUN_CARD_WIDTH,
        maxWidth: RUN_CARD_WIDTH,
        cursor: 'pointer',
        boxShadow: status.expanded ? '0 2px 8px rgba(22,119,255,0.3)' : '0 1px 4px rgba(0,0,0,0.1)',
      }}
    >
      <Handle type="target" position={Position.Left} id="left" />
      <Handle type="source" position={Position.Right} id="right" />
      <div style={{ display: 'flex', alignItems: 'center', justifyContent: 'space-between', marginBottom: 8 }}>
        <div style={{ display: 'flex', alignItems: 'center', gap: 4 }}>
          {status.expanded ? <MinusOutlined style={{ color: '#1677ff' }} /> : <PlusOutlined style={{ color: '#999' }} />}
          <PlayCircleOutlined style={{ color: '#1677ff', fontSize: 16 }} />
        </div>
        <Text strong style={{ fontSize: 12 }}>{nodeData.label}</Text>
        {status.isLoading && <Spin size="small" />}
      </div>
      <div style={{ display: 'flex', gap: 4, marginBottom: 4 }}>
        {runRecord?.agent_id && <Tag color="purple" style={{ fontSize: 10 }}>{runRecord.agent_id}</Tag>}
        <Tag color={runRecord?.status === 'completed' ? 'green' : runRecord?.status === 'failed' ? 'red' : 'orange'} style={{ fontSize: 10 }}>
          {runRecord?.status}
        </Tag>
        {status.isCenter && <Tag color="blue" style={{ fontSize: 10 }}>Center</Tag>}
      </div>
      {runRecord?.started_at && (
        <Text type="secondary" style={{ fontSize: 10 }}>
          {new Date(runRecord.started_at).toLocaleString()}
        </Text>
      )}
      {/* User message preview - only show when expanded */}
      {status.expanded && status.userMessage && (
        <div style={{
          marginTop: 8,
          padding: '6px 8px',
          background: '#fffbe6',
          borderRadius: '4px',
          borderLeft: '3px solid #faad14',
        }}>
          <div style={{ display: 'flex', alignItems: 'center', gap: 4 }}>
            <UserOutlined style={{ color: '#faad14', fontSize: 10 }} />
            <Text style={{ fontSize: 10, color: '#666' }}>User:</Text>
          </div>
          <Text style={{ fontSize: 11, display: 'block', marginTop: 2, wordBreak: 'break-all' }}>
            {status.userMessage.length > 80 ? status.userMessage.slice(0, 80) + '...' : status.userMessage}
          </Text>
        </div>
      )}
    </div>
  );
}

// Data Item Node (only file type)
function DataItemNode({ data }: NodeProps<Node<TraceNodeData>>) {
  const nodeData = data as TraceNodeData;
  const status = nodeData.status;
  const dataInfo = status.dataInfo;

  const relationColor: Record<string, string> = {
    read: '#1677ff',
    write: '#fa8c16',
    modify: '#fa8c16',
    rw: '#722ed1',
  };

  return (
    <div
      style={{
        padding: '8px 12px',
        borderRadius: '6px',
        background: status.isCenter ? '#e6f7ff' : '#f6ffed',
        border: `2px solid ${status.isCenter ? '#1677ff' : '#52c41a'}`,
        minWidth: DATA_ITEM_WIDTH,
        maxWidth: DATA_ITEM_WIDTH,
        cursor: 'pointer',
        boxShadow: status.expanded ? '0 2px 8px rgba(22,119,255,0.3)' : '0 1px 2px rgba(0,0,0,0.1)',
      }}
    >
      <Handle type="source" position={Position.Right} id="right" />
      <Handle type="target" position={Position.Left} id="left" />
      <div style={{ display: 'flex', alignItems: 'center', gap: 4 }}>
        <div style={{ display: 'flex', alignItems: 'center', gap: 2 }}>
          {status.expanded ? <MinusOutlined style={{ color: '#1677ff', fontSize: 10 }} /> : <PlusOutlined style={{ color: '#999', fontSize: 10 }} />}
        </div>
        <FileOutlined />
        <Tooltip title={dataInfo?.data_id}>
          <Text style={{ fontSize: 11 }} ellipsis>
            {nodeData.label}
          </Text>
        </Tooltip>
        {status.isCenter && <Tag color="blue" style={{ fontSize: 9 }}>Center</Tag>}
      </div>
      {dataInfo?.relation_type && (
        <div style={{ marginTop: 4 }}>
          <Tag
            color={relationColor[dataInfo.relation_type] || '#999'}
            style={{ fontSize: 9 }}
            icon={dataInfo.relation_type === 'read' ? <EyeOutlined /> : <EditOutlined />}
          >
            {dataInfo.relation_type}
          </Tag>
        </div>
      )}
    </div>
  );
}

const nodeTypes = {
  run: RunCardNode,
  data: DataItemNode,
};

// ============================================================================
// TraceGraph Component
// ============================================================================

interface TraceGraphProps {
  data: TraceRelationsResponse;
  onNodeClick: (type: 'run' | 'data', record: RunRecord | null, dataId?: string) => void;
}

export default function TraceGraph({ data, onNodeClick }: TraceGraphProps) {
  // Global nodes status map
  const [nodesStatus, setNodesStatus] = useState<Map<string, NodeStatus>>(new Map());

  // Initialize nodes status from initial data
  useEffect(() => {
    const initialStatus = new Map<string, NodeStatus>();

    // Add runs from initial data
    data.runs.forEach(run => {
      initialStatus.set(`run_${run.run_id}`, {
        id: `run_${run.run_id}`,
        nodeType: 'run',
        runRecord: run,
        expanded: false,
        isLoading: false,
        isCenter: false,
        connectedNodeIds: new Set(),
      });
    });

    // Add data from produced_by (only file type)
    data.produced_by.forEach(r => {
      if (r.data_type !== 'file') return;

      const taskId = r.task_id || data.runs.find(run => run.run_id === r.run_id)?.task_id || 'unknown';
      const nodeId = `data_${taskId}_${r.data_id}`;

      if (!initialStatus.has(nodeId)) {
        initialStatus.set(nodeId, {
          id: nodeId,
          nodeType: 'data',
          dataInfo: {
            data_id: r.data_id,
            data_type: r.data_type,
            relation_type: r.relation_type,
            task_id: taskId,
          },
          expanded: false,
          isLoading: false,
          isCenter: r.data_id === data.data_id,
          connectedNodeIds: new Set(),
        });
      }
    });

    // Add data from used_by (only file type)
    data.used_by.forEach(r => {
      // Skip non-file types (user_input is fetched from trace events)
      if (r.data_type !== 'file') return;

      const taskId = r.task_id || data.runs.find(run => run.run_id === r.run_id)?.task_id || 'unknown';
      const nodeId = `data_${taskId}_${r.data_id}`;

      if (!initialStatus.has(nodeId)) {
        initialStatus.set(nodeId, {
          id: nodeId,
          nodeType: 'data',
          dataInfo: {
            data_id: r.data_id,
            data_type: r.data_type,
            relation_type: r.relation_type,
            task_id: taskId,
          },
          expanded: false,
          isLoading: false,
          isCenter: r.data_id === data.data_id,
          connectedNodeIds: new Set(),
        });
      }
    });

    // Center data should be expanded by default
    const centerDataId = data.data_id;
    initialStatus.forEach((status, _nodeId) => {
      if (status.nodeType === 'data' && status.dataInfo?.data_id === centerDataId) {
        status.expanded = true;
        status.isLoading = true; // Mark as loading to trigger API call
      }
    });

    setNodesStatus(initialStatus);
  }, [data]);

  // Track nodes that have been processed to prevent duplicate API calls
  const processedNodesRef = useRef<Set<string>>(new Set());

  // Load relations for nodes that are expanded but don't have relations loaded yet
  // This handles the center data node that starts expanded
  useEffect(() => {
    // Find all nodes that need loading
    const nodesToLoad: { nodeId: string; status: NodeStatus }[] = [];

    nodesStatus.forEach((status, nodeId) => {
      // Skip if not expanded, not loading, already has relations, or already processed
      if (!status.expanded || !status.isLoading) return;
      if (processedNodesRef.current.has(nodeId)) return;

      if (status.nodeType === 'data' && status.dataInfo?.data_type === 'file' && !status.dataRelations) {
        nodesToLoad.push({ nodeId, status });
      }
    });

    // Process each node (non-blocking forEach pattern)
    nodesToLoad.forEach(({ nodeId, status }) => {
      // Mark as processed immediately to prevent duplicate calls
      processedNodesRef.current.add(nodeId);

      const dataId = status.dataInfo!.data_id;
      traceGetRelations(dataId)
        .then(result => {
          setNodesStatus(prev => {
            const next = new Map(prev);

            // Update the data node
            const dataStatus = next.get(nodeId);
            if (dataStatus) {
              dataStatus.isLoading = false;
              dataStatus.dataRelations = result;
            }

            // Add new run nodes from relations
            result.runs.forEach(run => {
              const runNodeId = `run_${run.run_id}`;
              if (!next.has(runNodeId)) {
                next.set(runNodeId, {
                  id: runNodeId,
                  nodeType: 'run',
                  runRecord: run,
                  expanded: false,
                  isLoading: false,
                  isCenter: false,
                  connectedNodeIds: new Set(),
                });
              }
            });

            return next;
          });
        })
        .catch(err => {
          console.error('Failed to load data relations for center node:', err);
          setNodesStatus(prev => {
            const next = new Map(prev);
            const nodeStatus = next.get(nodeId);
            if (nodeStatus) nodeStatus.isLoading = false;
            return next;
          });
        });
    });
  }, [nodesStatus]);

  // Toggle node expansion
  const toggleNodeExpansion = useCallback(async (nodeId: string) => {
    const status = nodesStatus.get(nodeId);
    if (!status) return;

    // Toggle expanded state
    const newExpanded = !status.expanded;

    setNodesStatus(prev => {
      const next = new Map(prev);
      const nodeStatus = next.get(nodeId);
      if (nodeStatus) {
        nodeStatus.expanded = newExpanded;
      }
      return next;
    });

    // If expanding and no relations loaded yet, fetch them
    if (newExpanded && !status.isLoading) {
      if (status.nodeType === 'run') {
        // Load run relations and trace events
        setNodesStatus(prev => {
          const next = new Map(prev);
          const nodeStatus = next.get(nodeId);
          if (nodeStatus) nodeStatus.isLoading = true;
          return next;
        });

        try {
          const runId = nodeId.replace('run_', '');
          const taskId = status.runRecord?.task_id;

          // Fetch run relations and trace events in parallel
          const [runRelationsResult, historyResult] = await Promise.all([
            status.runRelations ? Promise.resolve(status.runRelations) : traceGetRunRelations(runId),
            status.traceEvents && taskId
              ? Promise.resolve({ runs: [{ id: runId, events: status.traceEvents }] })
              : taskId ? runsHistory({ task_id: taskId, count: 100 }) : Promise.resolve({ runs: [] })
          ]);

          setNodesStatus(prev => {
            const next = new Map(prev);

            // Update the run node
            const runStatus = next.get(nodeId);
            if (runStatus) {
              runStatus.isLoading = false;
              runStatus.runRelations = runRelationsResult;

              // Extract user message from trace events
              if (!runStatus.userMessage && historyResult.runs) {
                const runHistory = historyResult.runs.find(r => r.id === runId);
                if (runHistory?.events) {
                  runStatus.traceEvents = runHistory.events;
                  // Find user message from first model_call_started event
                  for (const event of runHistory.events) {
                    if (event.event_type === 'model_call_started') {
                      const inputs = event.tail?.inputs;
                      if (inputs && Array.isArray(inputs)) {
                        const userInput = inputs.find(
                          (inp) => inp.data_type === 'user_input' && inp.content
                        );
                        if (userInput?.content) {
                          runStatus.userMessage = userInput.content;
                          break;
                        }
                      }
                    }
                  }
                }
              }
            }

            // Add new data nodes from relations (only file type)
            const task_id = runStatus?.runRecord?.task_id || 'unknown';

            runRelationsResult.produced.forEach(r => {
              if (r.data_type !== 'file') return;

              const dataNodeId = `data_${task_id}_${r.data_id}`;

              if (!next.has(dataNodeId)) {
                next.set(dataNodeId, {
                  id: dataNodeId,
                  nodeType: 'data',
                  dataInfo: {
                    data_id: r.data_id,
                    data_type: r.data_type,
                    relation_type: r.relation_type,
                    task_id: task_id,
                  },
                  expanded: false,
                  isLoading: false,
                  isCenter: false,
                  connectedNodeIds: new Set(),
                });
              }
            });

            runRelationsResult.used.forEach(r => {
              // Skip user_input - it's shown in Run node
              if (r.data_type !== 'file') return;

              const dataNodeId = `data_${taskId}_${r.data_id}`;

              if (!next.has(dataNodeId)) {
                next.set(dataNodeId, {
                  id: dataNodeId,
                  nodeType: 'data',
                  dataInfo: {
                    data_id: r.data_id,
                    data_type: r.data_type,
                    relation_type: r.relation_type,
                    task_id: taskId,
                  },
                  expanded: false,
                  isLoading: false,
                  isCenter: false,
                  connectedNodeIds: new Set(),
                });
              }
            });

            return next;
          });
        } catch (err) {
          console.error('Failed to load run relations:', err);
          setNodesStatus(prev => {
            const next = new Map(prev);
            const nodeStatus = next.get(nodeId);
            if (nodeStatus) nodeStatus.isLoading = false;
            return next;
          });
        }
      } else if (status.nodeType === 'data' && status.dataInfo?.data_type === 'file' && !status.dataRelations) {
        // Load data relations (only for file type)
        setNodesStatus(prev => {
          const next = new Map(prev);
          const nodeStatus = next.get(nodeId);
          if (nodeStatus) nodeStatus.isLoading = true;
          return next;
        });

        try {
          const dataId = status.dataInfo!.data_id;
          const result = await traceGetRelations(dataId);

          setNodesStatus(prev => {
            const next = new Map(prev);

            // Update the data node
            const dataStatus = next.get(nodeId);
            if (dataStatus) {
              dataStatus.isLoading = false;
              dataStatus.dataRelations = result;
            }

            // Add new run nodes from relations
            result.runs.forEach(run => {
              const runNodeId = `run_${run.run_id}`;
              if (!next.has(runNodeId)) {
                next.set(runNodeId, {
                  id: runNodeId,
                  nodeType: 'run',
                  runRecord: run,
                  expanded: false,
                  isLoading: false,
                  isCenter: false,
                  connectedNodeIds: new Set(),
                });
              }
            });

            return next;
          });
        } catch (err) {
          console.error('Failed to load data relations:', err);
          setNodesStatus(prev => {
            const next = new Map(prev);
            const nodeStatus = next.get(nodeId);
            if (nodeStatus) nodeStatus.isLoading = false;
            return next;
          });
        }
      }
    }

    // Notify parent
    if (status.nodeType === 'run') {
      onNodeClick('run', status.runRecord || null);
    } else if (status.nodeType === 'data') {
      onNodeClick('data', null, status.dataInfo?.data_id);
    }
  }, [nodesStatus, onNodeClick]);

  // Compute visible nodes and edges
  const { nodes: computedNodes, edges: computedEdges } = useMemo(() => {
    const nodes: Node<TraceNodeData>[] = [];
    const edges: Edge[] = [];
    const visibleNodeIds = new Set<string>();
    const addedEdgeIds = new Set<string>(); // Track added edges to prevent duplicates

    // First pass: determine which nodes have visible connections
    const edgeCountMap = new Map<string, number>();

    // Helper to add edge if not already added
    const addEdge = (edgeId: string, edge: Edge) => {
      if (addedEdgeIds.has(edgeId)) return false;
      addedEdgeIds.add(edgeId);
      edges.push(edge);
      return true;
    };

    // Build edges based on expanded nodes
    nodesStatus.forEach((status, nodeId) => {
      if (status.nodeType === 'run' && status.expanded && status.runRelations) {
        const taskId = status.runRecord?.task_id || 'unknown';

        // Merge produced and used to get final relation types (only file type)
        const dataRelations = new Map<string, string>();
        status.runRelations.produced.forEach(r => {
          if (r.data_type !== 'file') return;
          const dataNodeId = `data_${taskId}_${r.data_id}`;
          dataRelations.set(dataNodeId, r.relation_type); // write or modify
        });
        status.runRelations.used.forEach(r => {
          // Skip non-file types
          if (r.data_type !== 'file') return;
          const dataNodeId = `data_${taskId}_${r.data_id}`;
          if (dataRelations.has(dataNodeId)) {
            dataRelations.set(dataNodeId, 'rw'); // both read and write
          } else {
            dataRelations.set(dataNodeId, 'read');
          }
        });

        // Add edges with proper arrow direction
        dataRelations.forEach((relationType, dataNodeId) => {
          if (!nodesStatus.has(dataNodeId)) return;

          const edgeId = `${dataNodeId}-${nodeId}`;
          const markers = getEdgeMarkers(relationType);
          const added = addEdge(edgeId, {
            id: edgeId,
            source: dataNodeId,
            target: nodeId,
            sourceHandle: 'right',
            targetHandle: 'left',
            style: { stroke: markers.color, strokeWidth: 1, strokeDasharray: markers.strokeDasharray },
            markerStart: markers.markerStart,
            markerEnd: markers.markerEnd,
          });

          if (added) {
            edgeCountMap.set(nodeId, (edgeCountMap.get(nodeId) || 0) + 1);
            edgeCountMap.set(dataNodeId, (edgeCountMap.get(dataNodeId) || 0) + 1);
          }
        });
      }

      if (status.nodeType === 'data' && status.expanded && status.dataRelations) {
        // Only file type can expand to show related runs
        // Merge produced_by and used_by to get final relation types
        const runRelations = new Map<string, string>();
        status.dataRelations.produced_by.forEach(r => {
          if (r.data_type !== 'file') return;
          const runNodeId = `run_${r.run_id}`;
          runRelations.set(runNodeId, r.relation_type); // write or modify
        });
        status.dataRelations.used_by.forEach(r => {
          if (r.data_type !== 'file') return;
          const runNodeId = `run_${r.run_id}`;
          if (runRelations.has(runNodeId)) {
            runRelations.set(runNodeId, 'rw'); // both read and write
          } else {
            runRelations.set(runNodeId, 'read');
          }
        });

        // Add edges with proper arrow direction
        runRelations.forEach((relationType, runNodeId) => {
          if (!nodesStatus.has(runNodeId)) return;

          const edgeId = `${nodeId}-${runNodeId}`;
          const markers = getEdgeMarkers(relationType);
          const added = addEdge(edgeId, {
            id: edgeId,
            source: nodeId,
            target: runNodeId,
            sourceHandle: 'right',
            targetHandle: 'left',
            style: { stroke: markers.color, strokeWidth: 1, strokeDasharray: markers.strokeDasharray },
            markerStart: markers.markerStart,
            markerEnd: markers.markerEnd,
          });

          if (added) {
            edgeCountMap.set(nodeId, (edgeCountMap.get(nodeId) || 0) + 1);
            edgeCountMap.set(runNodeId, (edgeCountMap.get(runNodeId) || 0) + 1);
          }
        });
      }
    });

    // Add edges from initial data (only if both nodes are not expanded)
    // Initial data provides default edges, but expanded nodes override them
    // First, merge produced_by and used_by to determine final relation types
    const initialRelations = new Map<string, string>();
    data.produced_by.forEach(r => {
      if (r.data_type !== 'file') return;
      const runNodeId = `run_${r.run_id}`;
      const taskId = r.task_id || 'unknown';
      const dataNodeId = `data_${taskId}_${r.data_id}`;
      const key = `${dataNodeId}-${runNodeId}`;
      initialRelations.set(key, r.relation_type); // write or modify
    });
    data.used_by.forEach(r => {
      // user_input is handled in RunCardNode, not as a data node
      if (r.data_type !== 'file') return;
      const runNodeId = `run_${r.run_id}`;
      const taskId = r.task_id || 'unknown';
      const dataNodeId = `data_${taskId}_${r.data_id}`;
      const key = `${dataNodeId}-${runNodeId}`;
      if (initialRelations.has(key)) {
        initialRelations.set(key, 'rw'); // both read and write
      } else {
        initialRelations.set(key, 'read');
      }
    });

    // Add edges from merged initial relations (only if not already added by expanded nodes)
    initialRelations.forEach((relationType, edgeId) => {
      // edgeId format: "data_{taskId}_{dataId}-run_{runId}"
      // Find the last occurrence of "-run_" to split correctly
      const runIndex = edgeId.lastIndexOf('-run_');
      if (runIndex === -1) return;

      const dataNodeId = edgeId.substring(0, runIndex);
      const runNodeId = edgeId.substring(runIndex + 1); // skip the "-"

      if (nodesStatus.has(runNodeId) && nodesStatus.has(dataNodeId)) {
        const runStatus = nodesStatus.get(runNodeId);
        const dataStatus = nodesStatus.get(dataNodeId);
        // Only add edge if BOTH run and data are not expanded (expanded nodes already added their edges)
        if (!runStatus?.expanded && !dataStatus?.expanded && !addedEdgeIds.has(edgeId)) {
          const markers = getEdgeMarkers(relationType);
          addEdge(edgeId, {
            id: edgeId,
            source: dataNodeId,
            target: runNodeId,
            sourceHandle: 'right',
            targetHandle: 'left',
            style: { stroke: markers.color, strokeWidth: 1, strokeDasharray: markers.strokeDasharray },
            markerStart: markers.markerStart,
            markerEnd: markers.markerEnd,
          });

          edgeCountMap.set(runNodeId, (edgeCountMap.get(runNodeId) || 0) + 1);
          edgeCountMap.set(dataNodeId, (edgeCountMap.get(dataNodeId) || 0) + 1);
        }
      }
    });

    // Determine visible nodes: must have at least one edge, or be center data
    nodesStatus.forEach((status, nodeId) => {
      const edgeCount = edgeCountMap.get(nodeId) || 0;
      if (edgeCount > 0 || status.isCenter) {
        visibleNodeIds.add(nodeId);
      }
    });

    // Layout: sort runs by time, position data near their runs with spacing to avoid overlap
    const runNodes = Array.from(nodesStatus.values())
      .filter(s => s.nodeType === 'run' && visibleNodeIds.has(s.id))
      .sort((a, b) => (a.runRecord?.started_at || 0) - (b.runRecord?.started_at || 0));

    const runRowIndexMap = new Map<string, number>();
    runNodes.forEach((status, index) => {
      runRowIndexMap.set(status.id, index);
    });

    // Create run nodes with proper spacing
    runNodes.forEach((status, rowIndex) => {
      const edgeCount = edgeCountMap.get(status.id) || 0;
      nodes.push({
        id: status.id,
        type: 'run',
        position: { x: RUN_COLUMN_X, y: rowIndex * ROW_HEIGHT + 50 },
        data: {
          label: status.id.replace('run_', '').slice(0, 20),
          nodeType: 'run',
          status,
          visibleEdgeCount: edgeCount,
        },
      });
    });

    // Create data nodes (only file type) with spacing to avoid overlap
    const dataNodes = Array.from(nodesStatus.values())
      .filter(s => s.nodeType === 'data' && visibleNodeIds.has(s.id));

    // Track Y positions used to avoid overlap
    const usedYPositions: number[] = [];

    dataNodes.forEach(status => {
      const edgeCount = edgeCountMap.get(status.id) || 0;
      const dataInfo = status.dataInfo!;

      // Calculate base Y position from connected runs
      const connectedRuns = edges
        .filter(e => e.source === status.id || e.target === status.id)
        .map(e => e.source === status.id ? e.target : e.source);

      let baseY = 100; // default
      if (connectedRuns.length > 0) {
        const avgIndex = connectedRuns.reduce((sum, runId) => {
          return sum + (runRowIndexMap.get(runId) || 0);
        }, 0) / connectedRuns.length;
        baseY = avgIndex * ROW_HEIGHT + 50 + RUN_CARD_HEIGHT / 2;
      }

      // Adjust Y to avoid overlap with existing data nodes
      let finalY = baseY;
      const minSpacing = 80; // Minimum vertical spacing between data nodes
      for (const usedY of usedYPositions) {
        if (Math.abs(finalY - usedY) < minSpacing) {
          // Move down if too close
          finalY = usedY + minSpacing;
        }
      }

      // Check again after adjustment
      for (const usedY of usedYPositions) {
        if (Math.abs(finalY - usedY) < minSpacing) {
          finalY = usedY + minSpacing;
        }
      }

      usedYPositions.push(finalY);

      nodes.push({
        id: status.id,
        type: 'data',
        position: { x: DATA_COLUMN_X, y: finalY },
        data: {
          label: dataInfo.data_id.length > 30 ? dataInfo.data_id.slice(0, 30) + '...' : dataInfo.data_id,
          nodeType: 'data',
          status,
          visibleEdgeCount: edgeCount,
        },
      });
    });

    return { nodes, edges };
  }, [nodesStatus, data]);

  const [nodes, setNodes, onNodesChange] = useNodesState(computedNodes);
  const [edges, setEdges, onEdgesChange] = useEdgesState(computedEdges);

  // Sync computed nodes/edges to state when they change
  useEffect(() => {
    setNodes(computedNodes);
    setEdges(computedEdges);
  }, [computedNodes, computedEdges, setNodes, setEdges]);

  return (
    <div style={{ width: '100%', height: '100%' }}>
      {/* Custom CSS for smooth node and edge animations */}
      <style>{`
        .react-flow__node {
          transition: transform ${ANIMATION_DURATION}ms ease-out;
        }
        .react-flow__edge-path {
          transition: d ${ANIMATION_DURATION}ms ease-out;
        }
      `}</style>
      <ReactFlow
        nodes={nodes}
        edges={edges}
        onNodesChange={onNodesChange}
        onEdgesChange={onEdgesChange}
        onNodeClick={(_event, node) => toggleNodeExpansion(node.id)}
        nodeTypes={nodeTypes}
        fitView
        fitViewOptions={{ padding: 0.2, minZoom: 0.1, maxZoom: 1 }}
        minZoom={0.1}
        maxZoom={2}
        proOptions={{ hideAttribution: true }}
      >
        <Background color="#f0f0f0" gap={16} />
        <Controls />
        <MiniMap
          nodeColor={(node) => {
            if (node.type === 'run') return '#1677ff';
            if (node.type === 'data') return '#52c41a';
            return '#999';
          }}
          style={{ background: '#fafafa' }}
        />
      </ReactFlow>
    </div>
  );
}