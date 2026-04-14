/**
 * Trace Graph Edge Styles
 * Shared edge colors and markers for both bipartite and layered trace graphs
 */

import { MarkerType } from '@xyflow/react';

// Edge colors for different relation types
export const EDGE_COLORS = {
  write: '#fa8c16',      // Orange - solid
  read: '#1677ff',       // Blue - dashed
  modify: '#fa8c16',     // Orange - solid (same as write)
  rw: '#722ed1',         // Purple - solid (bidirectional)
  history: '#999',       // Gray - dashed
};

// Edge style helpers
export const getEdgeStyle = (relationType: string) => {
  const color = EDGE_COLORS[relationType as keyof typeof EDGE_COLORS] || '#999';
  const isDashed = relationType === 'read' || relationType === 'history';

  return {
    stroke: color,
    strokeWidth: isDashed ? 1 : 1.5,
    strokeDasharray: isDashed ? '5,5' : undefined,
  };
};

// Arrow markers for edges
export const getEdgeMarkers = (relationType: string) => {
  switch (relationType) {
    case 'write':
    case 'modify':
      // Arrow at source (Data side) - indicating Data was written by Run
      return {
        markerStart: { type: MarkerType.ArrowClosed, color: EDGE_COLORS.write },
        markerEnd: undefined,
      };
    case 'read':
      // Arrow at target (Run side) - indicating Run read from Data
      return {
        markerStart: undefined,
        markerEnd: { type: MarkerType.ArrowClosed, color: EDGE_COLORS.read },
      };
    case 'rw':
      // Bidirectional arrows
      return {
        markerStart: { type: MarkerType.ArrowClosed, color: EDGE_COLORS.rw },
        markerEnd: { type: MarkerType.ArrowClosed, color: EDGE_COLORS.rw },
      };
    case 'history':
      // Arrow pointing to successor
      return {
        markerStart: undefined,
        markerEnd: { type: MarkerType.ArrowClosed, color: EDGE_COLORS.history },
      };
    default:
      return {
        markerStart: undefined,
        markerEnd: { type: MarkerType.ArrowClosed, color: '#999' },
      };
  }
};

// Run node constants
export const RUN_CARD_WIDTH = 240;
export const DATA_ITEM_WIDTH = 200;
export const ROW_HEIGHT = 180;  // Increased to show History edges between Runs

// History edge label
export const HISTORY_EDGE_LABEL = 'H';