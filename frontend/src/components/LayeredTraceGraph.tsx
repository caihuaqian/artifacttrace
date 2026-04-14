/**
 * Layered Trace Graph (Phase 2)
 * Top-to-bottom layered expansion layout
 *
 * New data structure design:
 * - Each layer records its own nodes' expansion state
 * - Layer i's expansions determine Layer i+1's nodes
 * - One for loop can recompute all layers
 */

import { useState, useCallback, useEffect, useMemo, useRef } from 'react';
import {
  ReactFlow,
  Background,
  Controls,
  MiniMap,
  useNodesState,
  useEdgesState,
} from '@xyflow/react';
import '@xyflow/react/dist/style.css';

import type { RunRecord, TraceRelationsResponse } from '../services/api';
import { traceGetRunRelations, traceGetRelations } from '../services/api';
import { traceNodeTypes } from './TraceNodeComponents';
import type { NodeStatus } from './TraceNodeComponents';
import { renderLayeredGraph, type Layer } from './LayeredGraphRenderer';

// ============================================================================
// LayeredTraceGraph Component
// ============================================================================

interface LayeredTraceGraphProps {
  data: TraceRelationsResponse;
  onNodeClick: (type: 'run' | 'data', record: RunRecord | null, dataId?: string) => void;
}

export default function LayeredTraceGraph({ data, onNodeClick }: LayeredTraceGraphProps) {
  // Layers state - each layer records its own expansions
  const [layers, setLayers] = useState<Layer[]>([]);

  // All known nodes status
  const [nodesStatus, setNodesStatus] = useState<Map<string, NodeStatus>>(new Map());

  // Cache for expansion results: nodeId -> children nodeIds
  const expansionCacheRef = useRef(new Map<string, Set<string>>());

  // ============================================================================
  // Initialization
  // ============================================================================

  useEffect(() => {
    console.log('[LayeredTraceGraph] Initializing with data:', {
      runs: data.runs.length,
      indirect_runs: data.indirect_runs?.length,
      data_id: data.data_id
    });

    const allNodes = new Map<string, NodeStatus>();

    // Layer 0: Center file
    const centerNodeId = `data_${data.data_id}`;
    allNodes.set(centerNodeId, {
      id: centerNodeId,
      nodeType: 'data',
      dataInfo: {
        data_id: data.data_id,
        data_type: 'file',
        task_id: data.runs[0]?.task_id || 'unknown',
      },
      expanded: true,  // Center data is always expanded initially
      isLoading: false,
      isCenter: true,
      firstLayerIndex: 0,
      connectedNodeIds: new Set(),
    });

    // Add runs (including indirect runs from History)
    const allRuns = [...data.runs, ...(data.indirect_runs || [])];
    allRuns.sort((a, b) => (a.started_at || 0) - (b.started_at || 0));

    const runChildren = new Set<string>();
    allRuns.forEach(run => {
      const runNodeId = run.run_id;
      const isDirect = data.runs.some(r => r.run_id === run.run_id);
      allNodes.set(runNodeId, {
        id: runNodeId,
        nodeType: 'run',
        runRecord: run,
        expanded: false,
        isLoading: false,
        isCenter: false,
        isIndirect: !isDirect,
        firstLayerIndex: 1,
        connectedNodeIds: new Set(),
      });
      runChildren.add(runNodeId);
    });

    // Add data nodes from relations (for future expansion)
    data.produced_by.forEach(r => {
      if (r.data_type !== 'file') return;
      const nodeId = `data_${r.data_id}`;
      if (!allNodes.has(nodeId)) {
        allNodes.set(nodeId, {
          id: nodeId,
          nodeType: 'data',
          dataInfo: {
            data_id: r.data_id,
            data_type: r.data_type,
            relation_type: r.relation_type,
            task_id: r.task_id,
          },
          expanded: false,
          isLoading: false,
          isCenter: r.data_id === data.data_id,
          connectedNodeIds: new Set(),
        });
      }
    });

    data.used_by.forEach(r => {
      if (r.data_type !== 'file') return;
      const nodeId = `data_${r.data_id}`;
      if (!allNodes.has(nodeId)) {
        allNodes.set(nodeId, {
          id: nodeId,
          nodeType: 'data',
          dataInfo: {
            data_id: r.data_id,
            data_type: r.data_type,
            relation_type: r.relation_type,
            task_id: r.task_id,
          },
          expanded: false,
          isLoading: false,
          isCenter: r.data_id === data.data_id,
          connectedNodeIds: new Set(),
        });
      }
    });

    setNodesStatus(allNodes);

    // Cache center data expansion
    expansionCacheRef.current.set(centerNodeId, runChildren);

    // Build initial layers
    // Layer 0: center data + its expansion record
    // Layer 1: runs (computed from Layer 0's expansion)
    const centerNode = allNodes.get(centerNodeId)!;
    const runNodes = allRuns.map(run => allNodes.get(run.run_id)!).filter(Boolean);

    setLayers([
      {
        nodes: [centerNode],
        expansions: [{ nodeId: centerNodeId, children: runChildren }],
      },
      {
        nodes: runNodes,
        expansions: [],  // No runs expanded yet
      },
    ]);
  }, [data]);

  // ============================================================================
  // Recompute All Layers (core algorithm)
  // ============================================================================

  /**
   * Recompute all layers from top to bottom
   * Layer i+1.nodes = union of all Layer i.expansions.children
   * Uses one for loop to rebuild entire graph
   */
  const recomputeAllLayers = useCallback((startFromLayer: number, currentLayers: Layer[], currentNodesStatus: Map<string, NodeStatus>): Layer[] => {
    const newLayers = [...currentLayers];

    // For each layer from startFromLayer to the end
    for (let i = startFromLayer; i < newLayers.length; i++) {
      const layer = newLayers[i];

      // Compute next layer's nodes from this layer's expansions
      const nextLayerNodes = new Set<string>();
      layer.expansions.forEach(exp => {
        exp.children.forEach(childId => nextLayerNodes.add(childId));
      });

      // If there's a next layer, update its nodes
      if (i + 1 < newLayers.length) {
        const nextLayer = newLayers[i + 1];
        const existingNodeIds = new Set(nextLayer.nodes.map(n => n.id));

        // Remove nodes that are no longer needed
        const nodesToKeep = nextLayer.nodes.filter(n => nextLayerNodes.has(n.id));

        // Add new nodes
        nextLayerNodes.forEach(nodeId => {
          if (!existingNodeIds.has(nodeId)) {
            const ns = currentNodesStatus.get(nodeId);
            if (ns) {
              nodesToKeep.push(ns);
              // Update firstLayerIndex if needed
              if (ns.firstLayerIndex === undefined || ns.firstLayerIndex > i + 1) {
                ns.firstLayerIndex = i + 1;
              }
            }
          }
        });

        nextLayer.nodes = nodesToKeep;

        // Remove nodes that are expanded but no longer in this layer
        // (they should have been collapsed by cascade)
        nextLayer.expansions = nextLayer.expansions.filter(exp =>
          nextLayer.nodes.some(n => n.id === exp.nodeId)
        );

        // If next layer is empty, remove it and all subsequent layers
        if (nextLayer.nodes.length === 0) {
          newLayers.splice(i + 1);
          break;
        }
      } else if (nextLayerNodes.size > 0) {
        // Create new layer if there are children but no next layer exists
        const newNodes: NodeStatus[] = [];
        nextLayerNodes.forEach(nodeId => {
          const ns = currentNodesStatus.get(nodeId);
          if (ns) {
            newNodes.push(ns);
            if (ns.firstLayerIndex === undefined) {
              ns.firstLayerIndex = i + 1;
            }
          }
        });
        newLayers.push({ nodes: newNodes, expansions: [] });
      }
    }

    return newLayers;
  }, []);

  // ============================================================================
  // Expansion / Collapse Logic
  // ============================================================================

  const handleNodeClick = useCallback(async (nodeId: string) => {
    const status = nodesStatus.get(nodeId);
    if (!status) return;

    // Find which layer this node is in
    const layerIndex = layers.findIndex(l => l.nodes.some(n => n.id === nodeId));
    if (layerIndex === -1) return;

    console.log('[LayeredTraceGraph] Click:', nodeId, {
      nodeType: status.nodeType,
      layerIndex,
      expanded: status.expanded,
    });

    const newExpanded = !status.expanded;

    // Update nodesStatus
    setNodesStatus(prev => {
      const next = new Map(prev);
      const ns = next.get(nodeId);
      if (ns) {
        ns.expanded = newExpanded;
        if (newExpanded) ns.isLoading = true;
      }
      return next;
    });

    if (newExpanded) {
      // === EXPAND ===
      try {
        let children: Set<string>;

        // Check cache first
        if (expansionCacheRef.current.has(nodeId)) {
          children = expansionCacheRef.current.get(nodeId)!;
          console.log('[LayeredTraceGraph] Using cached children:', Array.from(children));

          // Reset isLoading when using cache
          setNodesStatus(prev => {
            const next = new Map(prev);
            const ns = next.get(nodeId);
            if (ns) ns.isLoading = false;
            return next;
          });
        } else {
          // Fetch from API
          if (status.nodeType === 'run') {
            const runRelations = await traceGetRunRelations(nodeId);
            console.log('[LayeredTraceGraph] Expand run:', nodeId, {
              produced: runRelations.produced?.length,
              used: runRelations.used?.length
            });

            children = new Set<string>();

            // Process produced data
            runRelations.produced.forEach(r => {
              if (r.data_type !== 'file') return;
              const dataNodeId = `data_${r.data_id}`;
              children.add(dataNodeId);
            });

            // Process used data
            runRelations.used.forEach(r => {
              if (r.data_type !== 'file') return;
              const dataNodeId = `data_${r.data_id}`;
              children.add(dataNodeId);
            });

            // Add new nodes to nodesStatus
            setNodesStatus(prev => {
              const next = new Map(prev);
              const runStatus = next.get(nodeId);
              if (runStatus) {
                runStatus.isLoading = false;
                runStatus.runRelations = runRelations;
              }

              runRelations.produced.forEach(r => {
                if (r.data_type !== 'file') return;
                const dataNodeId = `data_${r.data_id}`;
                if (!next.has(dataNodeId)) {
                  next.set(dataNodeId, {
                    id: dataNodeId,
                    nodeType: 'data',
                    dataInfo: { data_id: r.data_id, data_type: r.data_type, relation_type: r.relation_type, task_id: r.task_id },
                    expanded: false,
                    isLoading: false,
                    isCenter: false,
                    connectedNodeIds: new Set(),
                  });
                }
              });

              runRelations.used.forEach(r => {
                if (r.data_type !== 'file') return;
                const dataNodeId = `data_${r.data_id}`;
                if (!next.has(dataNodeId)) {
                  next.set(dataNodeId, {
                    id: dataNodeId,
                    nodeType: 'data',
                    dataInfo: { data_id: r.data_id, data_type: r.data_type, relation_type: 'read', task_id: r.task_id },
                    expanded: false,
                    isLoading: false,
                    isCenter: false,
                    connectedNodeIds: new Set(),
                  });
                }
              });

              return next;
            });
          } else if (status.nodeType === 'data' && status.dataInfo?.data_type === 'file') {
            const dataRelations = await traceGetRelations(status.dataInfo!.data_id);
            console.log('[LayeredTraceGraph] Expand data:', nodeId, {
              runs: dataRelations.runs?.length,
              indirect_runs: dataRelations.indirect_runs?.length
            });

            children = new Set<string>();

            // Include both direct runs and indirect runs (History-related)
            const allRuns = [...dataRelations.runs, ...(dataRelations.indirect_runs || [])];
            allRuns.forEach(run => {
              children.add(run.run_id);
            });

            // Add new nodes to nodesStatus
            setNodesStatus(prev => {
              const next = new Map(prev);
              const dataStatus = next.get(nodeId);
              if (dataStatus) {
                dataStatus.isLoading = false;
                dataStatus.dataRelations = dataRelations;
              }

              allRuns.forEach(run => {
                const runNodeId = run.run_id;
                const isDirect = dataRelations.runs.some(r => r.run_id === run.run_id);
                if (!next.has(runNodeId)) {
                  next.set(runNodeId, {
                    id: runNodeId,
                    nodeType: 'run',
                    runRecord: run,
                    expanded: false,
                    isLoading: false,
                    isCenter: false,
                    isIndirect: !isDirect,
                    connectedNodeIds: new Set(),
                  });
                }
              });

              return next;
            });
          } else {
            children = new Set();
          }

          // Cache the result
          expansionCacheRef.current.set(nodeId, children);
        }

        // Add expansion to current layer
        setLayers(prev => {
          const newLayers = [...prev];
          const layer = newLayers[layerIndex];

          // Check if expansion already exists
          const existingExp = layer.expansions.find(e => e.nodeId === nodeId);
          if (existingExp) {
            // Update existing expansion
            children.forEach(c => existingExp.children.add(c));
          } else {
            // Add new expansion
            layer.expansions.push({ nodeId, children });
          }

          // Recompute all layers from this layer
          return recomputeAllLayers(layerIndex, newLayers, nodesStatus);
        });

      } catch (err) {
        console.error('[LayeredTraceGraph] Expand failed:', err);
        setNodesStatus(prev => {
          const next = new Map(prev);
          const ns = next.get(nodeId);
          if (ns) ns.isLoading = false;
          return next;
        });
      }
    } else {
      // === COLLAPSE ===
      // Remove expansion from current layer
      setLayers(prev => {
        const newLayers = [...prev];
        const layer = newLayers[layerIndex];

        // Remove this node's expansion
        layer.expansions = layer.expansions.filter(e => e.nodeId !== nodeId);

        // Cascade collapse: also collapse any nodes in children that were expanded
        const expansionToRemove = prev[layerIndex].expansions.find(e => e.nodeId === nodeId);
        if (expansionToRemove) {
          expansionToRemove.children.forEach(childId => {
            // Find and collapse any expansions in subsequent layers for this child
            for (let j = layerIndex + 1; j < newLayers.length; j++) {
              newLayers[j].expansions = newLayers[j].expansions.filter(e => e.nodeId !== childId);
              // Also update nodesStatus to mark these children as not expanded
              setNodesStatus(prevStatus => {
                const nextStatus = new Map(prevStatus);
                const childNs = nextStatus.get(childId);
                if (childNs) childNs.expanded = false;
                return nextStatus;
              });
            }
          });
        }

        // Recompute all layers from this layer
        return recomputeAllLayers(layerIndex, newLayers, nodesStatus);
      });

      // Update nodesStatus
      setNodesStatus(prev => {
        const next = new Map(prev);
        const ns = next.get(nodeId);
        if (ns) ns.expanded = false;
        return next;
      });
    }

    // Notify parent
    if (status.nodeType === 'run') {
      onNodeClick('run', status.runRecord || null);
    } else if (status.nodeType === 'data') {
      onNodeClick('data', null, status.dataInfo?.data_id);
    }
  }, [layers, nodesStatus, onNodeClick, recomputeAllLayers]);

  // ============================================================================
  // Rendering (using LayeredGraphRenderer)
  // ============================================================================

  const { nodes: computedNodes, edges: computedEdges } = useMemo(
    () => renderLayeredGraph(layers, nodesStatus, data),
    [layers, nodesStatus, data]
  );

  const [nodes, setNodes, onNodesChange] = useNodesState(computedNodes);
  const [edges, setEdges, onEdgesChange] = useEdgesState(computedEdges);

  // Sync computed to state
  useEffect(() => {
    setNodes(computedNodes);
    setEdges(computedEdges);
  }, [computedNodes, computedEdges, setNodes, setEdges]);

  // Debug: log layer state after render
  useEffect(() => {
    console.log('[LayeredTraceGraph] Current layers:', layers.map((l, i) => ({
      index: i,
      nodes: l.nodes.map(n => n.id),
      expansions: l.expansions.map(e => ({ nodeId: e.nodeId, children: Array.from(e.children) })),
    })));
  }, [layers]);

  // ============================================================================
  // Render
  // ============================================================================

  return (
    <div style={{ width: '100%', height: '100%' }}>
      <ReactFlow
        nodes={nodes}
        edges={edges}
        onNodesChange={onNodesChange}
        onEdgesChange={onEdgesChange}
        onNodeClick={(_, node) => handleNodeClick(node.id)}
        nodeTypes={traceNodeTypes}
        fitView
        fitViewOptions={{ padding: 0.2 }}
        minZoom={0.1}
        maxZoom={2}
      >
        <Background />
        <Controls />
        <MiniMap />
      </ReactFlow>
    </div>
  );
}