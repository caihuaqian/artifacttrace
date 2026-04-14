/**
 * Layered Graph Renderer
 * Pure rendering logic for LayeredTraceGraph
 * Computes nodes and edges from layers and nodesStatus
 */

import { MarkerType } from '@xyflow/react';
import type { Node, Edge } from '@xyflow/react';
import { EDGE_COLORS, HISTORY_EDGE_LABEL } from './TraceEdgeStyles';
import type { NodeStatus, TraceNodeData } from './TraceNodeComponents';
import type { TraceRelationsResponse } from '../services/api';

// Layout constants
export const LAYER_HEIGHT = 200;  // Vertical spacing between layers
export const NODE_SPACING = 300;  // Horizontal spacing between nodes in same layer

// Layer structure for rendering
// Each layer records its own nodes' expansion state
// Layer i's expansions determine Layer i+1's nodes
export interface Layer {
  nodes: NodeStatus[];
  // 记录本层节点的展开状态：哪个节点展开了，展开了哪些子节点
  expansions: Array<{
    nodeId: string;           // 本层哪个节点展开了
    children: Set<string>;    // 它展开了哪些子节点（在下一层）
  }>;
}

/**
 * Compute nodes and edges for layered graph
 */
export function renderLayeredGraph(
  layers: Layer[],
  nodesStatus: Map<string, NodeStatus>,
  data: TraceRelationsResponse
): { nodes: Node<TraceNodeData>[]; edges: Edge[] } {
  const nodes: Node<TraceNodeData>[] = [];
  const edges: Edge[] = [];
  const addedEdgeIds = new Set<string>();

  const addEdge = (edgeId: string, edge: Edge) => {
    if (addedEdgeIds.has(edgeId)) return false;
    addedEdgeIds.add(edgeId);
    edges.push(edge);
    return true;
  };

  // === Build ID maps ===

  // Map: nodeId -> all layer indices where it appears
  const nodeLayerMap = new Map<string, number[]>();
  layers.forEach((layer, layerIndex) => {
    layer.nodes.forEach(status => {
      const layerIndices = nodeLayerMap.get(status.id) || [];
      layerIndices.push(layerIndex);
      nodeLayerMap.set(status.id, layerIndices);
    });
  });

  // Map: originalId -> first layer index (for duplicate detection)
  const nodeFirstLayerMap = new Map<string, number>();
  nodeLayerMap.forEach((layerIndices, originalId) => {
    nodeFirstLayerMap.set(originalId, Math.min(...layerIndices));
  });

  // Map: (originalId, layerIndex) -> unique rendered nodeId
  const renderIdMap = new Map<string, string>();
  nodeLayerMap.forEach((layerIndices, originalId) => {
    layerIndices.forEach(layerIndex => {
      const key = `${originalId}_${layerIndex}`;
      if (layerIndices.length === 1) {
        renderIdMap.set(key, originalId);
      } else {
        renderIdMap.set(key, `${originalId}_layer${layerIndex}`);
      }
    });
  });

  // Helper: get render ID for a node in a specific layer
  const getRenderId = (originalId: string, layerIdx: number): string => {
    return renderIdMap.get(`${originalId}_${layerIdx}`) || originalId;
  };

  // === Render nodes ===

  layers.forEach((layer, layerIndex) => {
    const layerY = layerIndex * LAYER_HEIGHT + 50;

    // Sort nodes: runs by started_at (oldest first, on left), data nodes keep original order
    const sortedNodes = [...layer.nodes].sort((a, b) => {
      if (a.nodeType === 'run' && b.nodeType === 'run') {
        return (a.runRecord?.started_at || 0) - (b.runRecord?.started_at || 0);
      }
      // Keep original order for mixed types or data nodes
      return 0;
    });

    sortedNodes.forEach((status, nodeIndex) => {
      const centerX = (sortedNodes.length - 1) * NODE_SPACING / 2;
      const x = nodeIndex * NODE_SPACING - centerX;

      const label = status.nodeType === 'run'
        ? status.runRecord?.run_id?.replace('run_', '').slice(0, 20) || ''
        : status.dataInfo?.data_id?.slice(0, 30) || '';

      const firstLayer = nodeFirstLayerMap.get(status.id) ?? layerIndex;
      const isDuplicate = layerIndex > firstLayer;

      const renderId = getRenderId(status.id, layerIndex);
      const renderStatus = { ...status, isDuplicate };

      nodes.push({
        id: renderId,
        type: status.nodeType,
        position: { x, y: layerY },
        data: {
          label: label.length > 25 ? label.slice(0, 25) + '...' : label,
          nodeType: status.nodeType,
          status: renderStatus,
          originalId: status.id,
          visibleEdgeCount: 0,
        },
      });
    });
  });

  // === Render edges ===

  // Helper: get edge markers based on relation type
  const getEdgeMarkers = (relationType: string): {
    markerStart?: { type: MarkerType; color: string };
    markerEnd?: { type: MarkerType; color: string };
    color: string;
    strokeDasharray?: string;
  } => {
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
  };

  // Layer 2 edges: from center data to runs
  layers.forEach((layer, layerIndex) => {
    if (layerIndex === 0) return;

    // Get the previous layer's expansions to determine edges
    const prevLayer = layers[layerIndex - 1];
    if (!prevLayer || prevLayer.expansions.length === 0) return;

    // Check if this layer was triggered by center data
    const centerDataId = `data_${data.data_id}`;
    const triggeredByCenter = prevLayer.expansions.some(e => e.nodeId === centerDataId);

    if (layerIndex === 1 && triggeredByCenter) {
      // Layer 2: Center data -> Runs
      const relationMap = new Map<string, string>();

      data.produced_by.forEach(r => {
        if (r.data_type !== 'file') return;
        relationMap.set(r.run_id, r.relation_type);
      });

      data.used_by.forEach(r => {
        if (r.data_type !== 'file') return;
        const runNodeId = r.run_id;
        if (relationMap.has(runNodeId)) {
          relationMap.set(runNodeId, 'rw');
        } else {
          relationMap.set(runNodeId, 'read');
        }
      });

      const centerRenderId = getRenderId(centerDataId, 0);

      layer.nodes.forEach((nodeStatus) => {
        if (nodeStatus.nodeType !== 'run') return;
        const relationType = relationMap.get(nodeStatus.id);
        if (!relationType) return;

        const targetRenderId = getRenderId(nodeStatus.id, layerIndex);
        const markers = getEdgeMarkers(relationType);

        if (relationType === 'read') {
          addEdge(`edge-${centerDataId}-${nodeStatus.id}`, {
            id: `edge-${centerDataId}-${nodeStatus.id}`,
            source: centerRenderId,
            target: targetRenderId,
            sourceHandle: 'bottom',
            targetHandle: 'top',
            style: { stroke: markers.color, strokeWidth: 1, strokeDasharray: markers.strokeDasharray },
            ...(markers.markerEnd ? { markerEnd: markers.markerEnd } : {}),
          });
        } else {
          addEdge(`edge-${centerDataId}-${nodeStatus.id}`, {
            id: `edge-${centerDataId}-${nodeStatus.id}`,
            source: centerRenderId,
            target: targetRenderId,
            sourceHandle: 'bottom',
            targetHandle: 'top',
            style: { stroke: markers.color, strokeWidth: 1 },
            ...(markers.markerStart ? { markerStart: markers.markerStart } : {}),
          });
        }
      });
      return;
    }

    // Layer 3+: Expanded node edges
    const layerNodeIds = new Set(layer.nodes.map(n => n.id));

    // Edges from expanded runs
    nodesStatus.forEach((status, nodeId) => {
      if (!status.expanded || status.nodeType !== 'run' || !status.runRelations) return;

      const runLayerIndex = nodeFirstLayerMap.get(nodeId) ?? (layerIndex - 1);
      const runRenderId = getRenderId(nodeId, runLayerIndex);

      status.runRelations.produced.forEach(r => {
        if (r.data_type !== 'file') return;
        const dataNodeId = `data_${r.data_id}`;
        if (!layerNodeIds.has(dataNodeId)) return;

        const dataRenderId = getRenderId(dataNodeId, layerIndex);
        const markers = getEdgeMarkers(r.relation_type);

        addEdge(`edge-${nodeId}-${dataNodeId}`, {
          id: `edge-${nodeId}-${dataNodeId}`,
          source: runRenderId,
          target: dataRenderId,
          sourceHandle: 'bottom',
          targetHandle: 'top',
          style: { stroke: markers.color, strokeWidth: 1 },
          ...(markers.markerStart ? { markerStart: markers.markerStart } : {}),
        });
      });

      status.runRelations.used.forEach(r => {
        if (r.data_type !== 'file') return;
        const dataNodeId = `data_${r.data_id}`;
        if (!layerNodeIds.has(dataNodeId)) return;

        const dataRenderId = getRenderId(dataNodeId, layerIndex);
        const markers = getEdgeMarkers('read');

        addEdge(`edge-used-${nodeId}-${dataNodeId}`, {
          id: `edge-used-${nodeId}-${dataNodeId}`,
          source: runRenderId,
          target: dataRenderId,
          sourceHandle: 'bottom',
          targetHandle: 'top',
          style: { stroke: markers.color, strokeWidth: 1, strokeDasharray: markers.strokeDasharray },
          ...(markers.markerEnd ? { markerEnd: markers.markerEnd } : {}),
        });
      });
    });

    // Edges from expanded data
    nodesStatus.forEach((status, nodeId) => {
      if (!status.expanded || status.nodeType !== 'data' || !status.dataRelations) return;

      const dataLayerIndex = nodeFirstLayerMap.get(nodeId) ?? (layerIndex - 1);
      const dataRenderId = getRenderId(nodeId, dataLayerIndex);

      status.dataRelations.produced_by.forEach(r => {
        if (r.data_type !== 'file') return;
        const runNodeId = r.run_id;
        if (!layerNodeIds.has(runNodeId)) return;

        const runRenderId = getRenderId(runNodeId, layerIndex);
        const markers = getEdgeMarkers(r.relation_type);

        addEdge(`edge-${nodeId}-${runNodeId}`, {
          id: `edge-${nodeId}-${runNodeId}`,
          source: dataRenderId,
          target: runRenderId,
          sourceHandle: 'bottom',
          targetHandle: 'top',
          style: { stroke: markers.color, strokeWidth: 1 },
          ...(markers.markerStart ? { markerStart: markers.markerStart } : {}),
        });
      });

      status.dataRelations.used_by.forEach(r => {
        if (r.data_type !== 'file') return;
        const runNodeId = r.run_id;
        if (!layerNodeIds.has(runNodeId)) return;

        const runRenderId = getRenderId(runNodeId, layerIndex);
        const markers = getEdgeMarkers('read');

        addEdge(`edge-used-${nodeId}-${runNodeId}`, {
          id: `edge-used-${nodeId}-${runNodeId}`,
          source: dataRenderId,
          target: runRenderId,
          sourceHandle: 'bottom',
          targetHandle: 'top',
          style: { stroke: markers.color, strokeWidth: 1, strokeDasharray: markers.strokeDasharray },
          ...(markers.markerEnd ? { markerEnd: markers.markerEnd } : {}),
        });
      });
    });
  });

  // === History edges (horizontal in each run layer) ===

  // Collect all history_relations from:
  // 1. Initial data (passed as parameter)
  // 2. Expanded data nodes (from nodesStatus.dataRelations)
  const allHistoryRelations: {
    predecessors: Array<{ from_run: string; to_run: string }>;
    successors: Array<{ from_run: string; to_run: string }>;
  } = {
    predecessors: [],
    successors: [],
  };

  // Add from initial data
  if (data.history_relations) {
    allHistoryRelations.predecessors.push(...data.history_relations.predecessors);
    allHistoryRelations.successors.push(...data.history_relations.successors);
  }

  // Add from expanded data nodes
  nodesStatus.forEach((status) => {
    if (status.nodeType === 'data' && status.expanded && status.dataRelations?.history_relations) {
      allHistoryRelations.predecessors.push(...status.dataRelations.history_relations.predecessors);
      allHistoryRelations.successors.push(...status.dataRelations.history_relations.successors);
    }
  });

  // Render History edges for each run layer (layer 1 and beyond)
  layers.forEach((layer, layerIndex) => {
    if (layerIndex === 0) return; // Skip data layer

    const layerRuns = layer.nodes.filter(n => n.nodeType === 'run');
    if (layerRuns.length < 2) return; // Need at least 2 runs for History edge

    const sortedRuns = [...layerRuns].sort((a, b) =>
      (a.runRecord?.started_at || 0) - (b.runRecord?.started_at || 0)
    );

    console.log('[LayeredGraphRenderer] History relations for layer', layerIndex, ':', {
      layerRuns: sortedRuns.map(r => r.id),
      predecessors: allHistoryRelations.predecessors,
      successors: allHistoryRelations.successors,
    });

    // Process predecessors
    allHistoryRelations.predecessors.forEach((rel) => {
      const sourceNodeId = rel.from_run;
      const targetNodeId = rel.to_run;
      console.log('[LayeredGraphRenderer] History pred:', sourceNodeId, '->', targetNodeId,
        'sourceIn:', sortedRuns.some(r => r.id === sourceNodeId),
        'targetIn:', sortedRuns.some(r => r.id === targetNodeId));

      if (sortedRuns.some(r => r.id === sourceNodeId) && sortedRuns.some(r => r.id === targetNodeId)) {
        const sourceRenderId = getRenderId(sourceNodeId, layerIndex);
        const targetRenderId = getRenderId(targetNodeId, layerIndex);

        addEdge(`history-pred-${rel.from_run}-${rel.to_run}-layer${layerIndex}`, {
          id: `history-pred-${rel.from_run}-${rel.to_run}-layer${layerIndex}`,
          source: sourceRenderId,
          target: targetRenderId,
          sourceHandle: 'right',
          targetHandle: 'left',
          style: { stroke: EDGE_COLORS.history, strokeWidth: 1.5, strokeDasharray: '5,5' },
          markerEnd: { type: MarkerType.ArrowClosed, color: EDGE_COLORS.history },
          label: HISTORY_EDGE_LABEL,
          labelStyle: { fill: EDGE_COLORS.history, fontSize: 10 },
          labelBgStyle: { fill: '#fff', fillOpacity: 0.8 },
        });
      }
    });

    // Process successors
    allHistoryRelations.successors.forEach((rel) => {
      const sourceNodeId = rel.from_run;
      const targetNodeId = rel.to_run;

      if (sortedRuns.some(r => r.id === sourceNodeId) && sortedRuns.some(r => r.id === targetNodeId)) {
        const sourceRenderId = getRenderId(sourceNodeId, layerIndex);
        const targetRenderId = getRenderId(targetNodeId, layerIndex);

        addEdge(`history-succ-${rel.from_run}-${rel.to_run}-layer${layerIndex}`, {
          id: `history-succ-${rel.from_run}-${rel.to_run}-layer${layerIndex}`,
          source: sourceRenderId,
          target: targetRenderId,
          sourceHandle: 'right',
          targetHandle: 'left',
          style: { stroke: EDGE_COLORS.history, strokeWidth: 1.5, strokeDasharray: '5,5' },
          markerEnd: { type: MarkerType.ArrowClosed, color: EDGE_COLORS.history },
          label: HISTORY_EDGE_LABEL,
          labelStyle: { fill: EDGE_COLORS.history, fontSize: 10 },
          labelBgStyle: { fill: '#fff', fillOpacity: 0.8 },
        });
      }
    });
  });

  // Debug log
  console.log('[LayeredGraphRenderer] === Render Complete ===');
  console.log('[LayeredGraphRenderer] Layers:', layers.map((l, i) => ({
    index: i,
    nodes: l.nodes.map(n => n.id),
    expansions: l.expansions.map(e => ({ nodeId: e.nodeId, children: Array.from(e.children) })),
  })));
  console.log('[LayeredGraphRenderer] nodeLayerMap (which layers each node appears):');
  nodeLayerMap.forEach((layerIndices, id) => {
    console.log(`  ${id}: layers ${layerIndices.join(',')} firstLayer=${nodeFirstLayerMap.get(id)}`);
  });
  console.log('[LayeredGraphRenderer] Rendered:', nodes.length, 'nodes,', edges.length, 'edges');
  console.log('[LayeredGraphRenderer] ==========================');

  return { nodes, edges };
}