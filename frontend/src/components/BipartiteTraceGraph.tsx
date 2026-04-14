/**
 * Bipartite Trace Graph (Phase 1)
 * Left-right bipartite graph layout: Data nodes on left, Run nodes on right
 * History edges connect Runs vertically
 */

import { useMemo, useState, useCallback, useEffect, useRef } from 'react';
import {
  ReactFlow,
  Background,
  Controls,
  MiniMap,
  MarkerType,
  useNodesState,
  useEdgesState,
} from '@xyflow/react';
import type { Node, Edge } from '@xyflow/react';
import '@xyflow/react/dist/style.css';

import type { RunRecord, TraceRelationsResponse } from '../services/api';
import { traceGetRunRelations, traceGetRelations, runsHistory } from '../services/api';
import { traceNodeTypes } from './TraceNodeComponents';
import type { NodeStatus, TraceNodeData } from './TraceNodeComponents';
import { EDGE_COLORS, ROW_HEIGHT, HISTORY_EDGE_LABEL } from './TraceEdgeStyles';

// Layout constants
const RUN_COLUMN_X = 600;
const DATA_COLUMN_X = 50;
const RUN_CARD_HEIGHT = 100;
const ANIMATION_DURATION = 300;

// ============================================================================
// Helper: Edge markers based on relation type
// ============================================================================

function getEdgeMarkers(relationType: string): {
  markerStart?: { type: MarkerType; color: string };
  markerEnd?: { type: MarkerType; color: string };
  color: string;
  strokeDasharray?: string;
} {
  const color = relationType === 'rw' ? EDGE_COLORS.rw :
                relationType === 'read' ? EDGE_COLORS.read : EDGE_COLORS.write;

  if (relationType === 'rw') {
    return {
      markerStart: { type: MarkerType.ArrowClosed, color },
      markerEnd: { type: MarkerType.ArrowClosed, color },
      color,
    };
  } else if (relationType === 'read') {
    return {
      markerEnd: { type: MarkerType.ArrowClosed, color },
      color,
      strokeDasharray: '5,5',
    };
  } else {
    return {
      markerStart: { type: MarkerType.ArrowClosed, color },
      color,
    };
  }
}

// ============================================================================
// BipartiteTraceGraph Component
// ============================================================================

interface BipartiteTraceGraphProps {
  data: TraceRelationsResponse;
  onNodeClick: (type: 'run' | 'data', record: RunRecord | null, dataId?: string) => void;
}

export default function BipartiteTraceGraph({ data, onNodeClick }: BipartiteTraceGraphProps) {
  // Global nodes status map
  const [nodesStatus, setNodesStatus] = useState<Map<string, NodeStatus>>(new Map());

  // Initialize nodes status from initial data
  useEffect(() => {
    console.log('[BipartiteTraceGraph] Initializing with data:', {
      runs: data.runs.length,
      indirect_runs: data.indirect_runs?.length,
      history_relations: data.history_relations
    });

    const initialStatus = new Map<string, NodeStatus>();

    // Add runs from initial data
    data.runs.forEach(run => {
      initialStatus.set(run.run_id, {
        id: run.run_id,  // run_id already contains 'run_' prefix
        nodeType: 'run',
        runRecord: run,
        expanded: false,
        isLoading: false,
        isCenter: false,
        isIndirect: false,
        connectedNodeIds: new Set(),
      });
    });

    // Add indirect runs (only connected via History, not data flow)
    if (data.indirect_runs) {
      data.indirect_runs.forEach(run => {
        initialStatus.set(run.run_id, {
          id: run.run_id,  // run_id already contains 'run_' prefix
          nodeType: 'run',
          runRecord: run,
          expanded: false,
          isLoading: false,
          isCenter: false,
          isIndirect: true,
          connectedNodeIds: new Set(),
        });
      });
    }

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
        status.isLoading = true;
      }
    });

    setNodesStatus(initialStatus);
  }, [data]);

  // Track nodes that have been processed
  const processedNodesRef = useRef<Set<string>>(new Set());

  // Load relations for expanded nodes
  useEffect(() => {
    const nodesToLoad: { nodeId: string; status: NodeStatus }[] = [];

    nodesStatus.forEach((status, nodeId) => {
      if (!status.expanded || !status.isLoading) return;
      if (processedNodesRef.current.has(nodeId)) return;

      if (status.nodeType === 'data' && status.dataInfo?.data_type === 'file' && !status.dataRelations) {
        nodesToLoad.push({ nodeId, status });
      }
    });

    nodesToLoad.forEach(({ nodeId, status }) => {
      processedNodesRef.current.add(nodeId);

      const dataId = status.dataInfo!.data_id;
      traceGetRelations(dataId)
        .then(result => {
          setNodesStatus(prev => {
            const next = new Map(prev);

            const dataStatus = next.get(nodeId);
            if (dataStatus) {
              dataStatus.isLoading = false;
              dataStatus.dataRelations = result;
            }

            result.runs.forEach(run => {
              const runNodeId = run.run_id;  // run_id already contains 'run_' prefix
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
          console.error('Failed to load data relations:', err);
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

    const newExpanded = !status.expanded;

    setNodesStatus(prev => {
      const next = new Map(prev);
      const nodeStatus = next.get(nodeId);
      if (nodeStatus) {
        nodeStatus.expanded = newExpanded;
      }
      return next;
    });

    if (newExpanded && !status.isLoading) {
      if (status.nodeType === 'run') {
        setNodesStatus(prev => {
          const next = new Map(prev);
          const nodeStatus = next.get(nodeId);
          if (nodeStatus) nodeStatus.isLoading = true;
          return next;
        });

        try {
          const runId = nodeId;  // nodeId already is the run_id (with 'run_' prefix)
          const taskId = status.runRecord?.task_id;

          const [runRelationsResult, historyResult] = await Promise.all([
            status.runRelations ? Promise.resolve(status.runRelations) : traceGetRunRelations(runId),
            status.traceEvents && taskId
              ? Promise.resolve({ runs: [{ id: runId, events: status.traceEvents }] })
              : taskId ? runsHistory({ task_id: taskId, count: 100 }) : Promise.resolve({ runs: [] })
          ]);

          setNodesStatus(prev => {
            const next = new Map(prev);

            const runStatus = next.get(nodeId);
            if (runStatus) {
              runStatus.isLoading = false;
              runStatus.runRelations = runRelationsResult;

              if (!runStatus.userMessage && historyResult.runs) {
                const runHistory = historyResult.runs.find(r => r.id === runId);
                if (runHistory?.events) {
                  runStatus.traceEvents = runHistory.events;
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

            const dataStatus = next.get(nodeId);
            if (dataStatus) {
              dataStatus.isLoading = false;
              dataStatus.dataRelations = result;
            }

            result.runs.forEach(run => {
              const runNodeId = run.run_id;  // run_id already contains 'run_' prefix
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
    const addedEdgeIds = new Set<string>();

    const edgeCountMap = new Map<string, number>();

    const addEdge = (edgeId: string, edge: Edge) => {
      if (addedEdgeIds.has(edgeId)) return false;
      addedEdgeIds.add(edgeId);
      edges.push(edge);
      return true;
    };

    // Build edges from expanded nodes
    nodesStatus.forEach((status, nodeId) => {
      if (status.nodeType === 'run' && status.expanded && status.runRelations) {
        const taskId = status.runRecord?.task_id || 'unknown';

        const dataRelations = new Map<string, string>();
        status.runRelations.produced.forEach(r => {
          if (r.data_type !== 'file') return;
          const dataNodeId = `data_${taskId}_${r.data_id}`;
          dataRelations.set(dataNodeId, r.relation_type);
        });
        status.runRelations.used.forEach(r => {
          if (r.data_type !== 'file') return;
          const dataNodeId = `data_${taskId}_${r.data_id}`;
          if (dataRelations.has(dataNodeId)) {
            dataRelations.set(dataNodeId, 'rw');
          } else {
            dataRelations.set(dataNodeId, 'read');
          }
        });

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
        const runRelations = new Map<string, string>();
        status.dataRelations.produced_by.forEach(r => {
          if (r.data_type !== 'file') return;
          const runNodeId = r.run_id;  // run_id already contains 'run_' prefix
          runRelations.set(runNodeId, r.relation_type);
        });
        status.dataRelations.used_by.forEach(r => {
          if (r.data_type !== 'file') return;
          const runNodeId = r.run_id;  // run_id already contains 'run_' prefix
          if (runRelations.has(runNodeId)) {
            runRelations.set(runNodeId, 'rw');
          } else {
            runRelations.set(runNodeId, 'read');
          }
        });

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

    // Build edges from initial data (if nodes not expanded)
    const initialRelations = new Map<string, string>();
    data.produced_by.forEach(r => {
      if (r.data_type !== 'file') return;
      const runNodeId = r.run_id;  // run_id already contains 'run_' prefix
      const taskId = r.task_id || 'unknown';
      const dataNodeId = `data_${taskId}_${r.data_id}`;
      const key = `${dataNodeId}-${runNodeId}`;
      initialRelations.set(key, r.relation_type);
    });
    data.used_by.forEach(r => {
      if (r.data_type !== 'file') return;
      const runNodeId = r.run_id;  // run_id already contains 'run_' prefix
      const taskId = r.task_id || 'unknown';
      const dataNodeId = `data_${taskId}_${r.data_id}`;
      const key = `${dataNodeId}-${runNodeId}`;
      if (initialRelations.has(key)) {
        initialRelations.set(key, 'rw');
      } else {
        initialRelations.set(key, 'read');
      }
    });

    initialRelations.forEach((relationType, edgeId) => {
      const runIndex = edgeId.lastIndexOf('-run_');
      if (runIndex === -1) return;

      const dataNodeId = edgeId.substring(0, runIndex);
      const runNodeId = edgeId.substring(runIndex + 1);

      if (nodesStatus.has(runNodeId) && nodesStatus.has(dataNodeId)) {
        const runStatus = nodesStatus.get(runNodeId);
        const dataStatus = nodesStatus.get(dataNodeId);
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

    // Determine visible nodes before History edges
    nodesStatus.forEach((status, nodeId) => {
      const edgeCount = edgeCountMap.get(nodeId) || 0;
      if (edgeCount > 0 || status.isCenter || status.isIndirect) {
        visibleNodeIds.add(nodeId);
      }
    });

    // Add History edges
    if (data.history_relations) {
      data.history_relations.predecessors.forEach((rel) => {
        const sourceNodeId = rel.from_run;  // from_run already contains 'run_' prefix
        const targetNodeId = rel.to_run;  // to_run already contains 'run_' prefix

        if (visibleNodeIds.has(sourceNodeId) && visibleNodeIds.has(targetNodeId)) {
          const historyEdgeId = `history-pred-${rel.from_run}-${rel.to_run}`;
          addEdge(historyEdgeId, {
            id: historyEdgeId,
            source: sourceNodeId,
            sourceHandle: 'bottom',
            target: targetNodeId,
            targetHandle: 'top',
            style: { stroke: EDGE_COLORS.history, strokeWidth: 1.5, strokeDasharray: '5,5' },
            markerEnd: { type: MarkerType.ArrowClosed, color: EDGE_COLORS.history },
            label: HISTORY_EDGE_LABEL,
            labelStyle: { fill: EDGE_COLORS.history, fontSize: 10 },
            labelBgStyle: { fill: '#fff', fillOpacity: 0.8 },
          });
        }
      });

      data.history_relations.successors.forEach((rel) => {
        const sourceNodeId = rel.from_run;  // from_run already contains 'run_' prefix
        const targetNodeId = rel.to_run;  // to_run already contains 'run_' prefix

        if (visibleNodeIds.has(sourceNodeId) && visibleNodeIds.has(targetNodeId)) {
          const historyEdgeId = `history-succ-${rel.from_run}-${rel.to_run}`;
          addEdge(historyEdgeId, {
            id: historyEdgeId,
            source: sourceNodeId,
            sourceHandle: 'bottom',
            target: targetNodeId,
            targetHandle: 'top',
            style: { stroke: EDGE_COLORS.history, strokeWidth: 1.5, strokeDasharray: '5,5' },
            markerEnd: { type: MarkerType.ArrowClosed, color: EDGE_COLORS.history },
            label: HISTORY_EDGE_LABEL,
            labelStyle: { fill: EDGE_COLORS.history, fontSize: 10 },
            labelBgStyle: { fill: '#fff', fillOpacity: 0.8 },
          });
        }
      });
    }

    // Layout: sort runs by time
    const runNodes = Array.from(nodesStatus.values())
      .filter(s => s.nodeType === 'run' && visibleNodeIds.has(s.id))
      .sort((a, b) => (a.runRecord?.started_at || 0) - (b.runRecord?.started_at || 0));

    const runRowIndexMap = new Map<string, number>();
    runNodes.forEach((status, index) => {
      runRowIndexMap.set(status.id, index);
    });

    // Create run nodes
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

    // Create data nodes with spacing
    const dataNodes = Array.from(nodesStatus.values())
      .filter(s => s.nodeType === 'data' && visibleNodeIds.has(s.id));

    const usedYPositions: number[] = [];

    dataNodes.forEach(status => {
      const edgeCount = edgeCountMap.get(status.id) || 0;
      const dataInfo = status.dataInfo!;

      const connectedRuns = edges
        .filter(e => e.source === status.id || e.target === status.id)
        .map(e => e.source === status.id ? e.target : e.source);

      let baseY = 100;
      if (connectedRuns.length > 0) {
        const avgIndex = connectedRuns.reduce((sum, runId) => {
          return sum + (runRowIndexMap.get(runId) || 0);
        }, 0) / connectedRuns.length;
        baseY = avgIndex * ROW_HEIGHT + 50 + RUN_CARD_HEIGHT / 2;
      }

      let finalY = baseY;
      const minSpacing = 80;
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

  useEffect(() => {
    setNodes(computedNodes);
    setEdges(computedEdges);
  }, [computedNodes, computedEdges, setNodes, setEdges]);

  return (
    <div style={{ width: '100%', height: '100%' }}>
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
        nodeTypes={traceNodeTypes}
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