/**
 * Trace Node Components
 * Shared node components for both bipartite and layered trace graphs
 */

import { Position, Handle } from '@xyflow/react';
import type { Node, NodeProps } from '@xyflow/react';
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
import { RUN_CARD_WIDTH, DATA_ITEM_WIDTH } from './TraceEdgeStyles';

const { Text } = Typography;

// ============================================================================
// Types
// ============================================================================

// Node status for tracking state, relations, and connections
export interface NodeStatus {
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
  // Is indirect run (only connected via History, not data flow)
  isIndirect?: boolean;
  // First layer index where this node appears (for layered graph)
  firstLayerIndex?: number;
  // Is duplicate (already shown in another layer)
  isDuplicate?: boolean;
  // Relations from API calls
  runRelations?: RunRelationsResponse;  // For run nodes
  dataRelations?: TraceRelationsResponse;  // For data nodes
  // Connected node IDs (populated during render)
  connectedNodeIds: Set<string>;
}

// Node data for rendering
export type TraceNodeData = {
  label: string;
  nodeType: 'run' | 'data';
  status: NodeStatus;
  // Original ID (before layer suffix added for duplicates)
  originalId?: string;
  // Computed for rendering
  visibleEdgeCount: number;
};

// ============================================================================
// Run Card Node
// ============================================================================

export function RunCardNode({ data }: NodeProps<Node<TraceNodeData>>) {
  const nodeData = data as TraceNodeData;
  const status = nodeData.status;
  const runRecord = status.runRecord;
  const isIndirect = status.isIndirect;
  const isDuplicate = status.isDuplicate;

  // Determine border color and style based on status
  let borderColor = '#1677ff';
  let borderStyle = 'solid';
  let background = '#fff';
  let opacity = 1;

  if (isDuplicate) {
    borderColor = '#d9d9d9';
    borderStyle = 'solid';
    background = '#f5f5f5';
    opacity = 0.6;
  } else if (isIndirect) {
    borderColor = '#95de64';  // Light green for History-related runs
    borderStyle = 'dashed';
    background = '#f6ffed';   // Light green background
    opacity = 1;
  } else if (runRecord?.status === 'completed') {
    borderColor = '#52c41a';
  } else if (runRecord?.status === 'failed') {
    borderColor = '#ff4d4f';
  }

  return (
    <div
      style={{
        padding: '12px 16px',
        borderRadius: '8px',
        background,
        border: `2px solid ${borderColor}`,
        borderStyle,
        minWidth: RUN_CARD_WIDTH,
        maxWidth: RUN_CARD_WIDTH,
        cursor: isDuplicate ? 'default' : 'pointer',
        boxShadow: status.expanded ? '0 2px 8px rgba(22,119,255,0.3)' : '0 1px 4px rgba(0,0,0,0.1)',
        opacity,
      }}
    >
      {/* Data flow handles */}
      <Handle type="target" position={Position.Left} id="left" />
      <Handle type="source" position={Position.Right} id="right" />
      {/* History inheritance handles: Top receives, Bottom sends */}
      <Handle type="target" position={Position.Top} id="top" style={{ top: -5, opacity: 0.5 }} />
      <Handle type="source" position={Position.Bottom} id="bottom" style={{ bottom: -5, opacity: 0.5 }} />

      <div style={{ display: 'flex', alignItems: 'center', justifyContent: 'space-between', marginBottom: 8 }}>
        <div style={{ display: 'flex', alignItems: 'center', gap: 4 }}>
          {!isDuplicate && (status.expanded ? <MinusOutlined style={{ color: '#1677ff' }} /> : <PlusOutlined style={{ color: '#999' }} />)}
          <PlayCircleOutlined style={{ color: isIndirect ? '#95de64' : (isDuplicate ? '#999' : '#1677ff'), fontSize: 16 }} />
        </div>
        <Text strong style={{ fontSize: 12, color: isDuplicate ? '#999' : 'inherit' }}>{nodeData.label}</Text>
        {status.isLoading && <Spin size="small" />}
      </div>

      <div style={{ display: 'flex', gap: 4, marginBottom: 4 }}>
        {runRecord?.agent_id && (
          <Tag color={isDuplicate ? 'default' : (isIndirect ? 'green' : 'purple')} style={{ fontSize: 10 }}>
            {runRecord.agent_id}
          </Tag>
        )}
        <Tag
          color={isDuplicate ? 'default' : (isIndirect ? 'green' : (runRecord?.status === 'completed' ? 'green' : runRecord?.status === 'failed' ? 'red' : 'orange'))}
          style={{ fontSize: 10 }}
        >
          {runRecord?.status}
        </Tag>
        {status.isCenter && <Tag color="blue" style={{ fontSize: 10 }}>Center</Tag>}
        {isIndirect && !isDuplicate && <Tag color="green" style={{ fontSize: 10 }}>History</Tag>}
        {isDuplicate && <Tag color="default" style={{ fontSize: 10 }}>Shown</Tag>}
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

// ============================================================================
// Data Item Node
// ============================================================================

export function DataItemNode({ data }: NodeProps<Node<TraceNodeData>>) {
  const nodeData = data as TraceNodeData;
  const status = nodeData.status;
  const dataInfo = status.dataInfo;
  const isDuplicate = status.isDuplicate;

  const relationColor: Record<string, string> = {
    read: '#1677ff',
    write: '#fa8c16',
    modify: '#fa8c16',
    rw: '#722ed1',
  };

  const borderColor = status.isCenter ? '#1677ff' : '#52c41a';
  const background = status.isCenter ? '#e6f7ff' : (isDuplicate ? '#f5f5f5' : '#f6ffed');
  const opacity = isDuplicate ? 0.6 : 1;

  return (
    <div
      style={{
        padding: '8px 12px',
        borderRadius: '6px',
        background,
        border: `2px solid ${borderColor}`,
        borderStyle: isDuplicate ? 'dashed' : 'solid',
        minWidth: DATA_ITEM_WIDTH,
        maxWidth: DATA_ITEM_WIDTH,
        cursor: isDuplicate ? 'default' : 'pointer',
        boxShadow: status.expanded ? '0 2px 8px rgba(22,119,255,0.3)' : '0 1px 2px rgba(0,0,0,0.1)',
        opacity,
      }}
    >
      {/* Data flow handles */}
      <Handle type="source" position={Position.Right} id="right" />
      <Handle type="target" position={Position.Left} id="left" />
      {/* Layer expansion handles (for layered graph) */}
      <Handle type="source" position={Position.Bottom} id="bottom" style={{ bottom: -5, opacity: 0.5 }} />
      <Handle type="target" position={Position.Top} id="top" style={{ top: -5, opacity: 0.5 }} />

      <div style={{ display: 'flex', alignItems: 'center', gap: 4 }}>
        <div style={{ display: 'flex', alignItems: 'center', gap: 2 }}>
          {!isDuplicate && (status.expanded ? <MinusOutlined style={{ color: '#1677ff', fontSize: 10 }} /> : <PlusOutlined style={{ color: '#999', fontSize: 10 }} />)}
        </div>
        <FileOutlined style={{ color: isDuplicate ? '#999' : '#52c41a' }} />
        <Tooltip title={dataInfo?.data_id}>
          <Text style={{ fontSize: 11, color: isDuplicate ? '#999' : 'inherit' }} ellipsis>
            {nodeData.label}
          </Text>
        </Tooltip>
        {status.isCenter && <Tag color="blue" style={{ fontSize: 9 }}>Center</Tag>}
        {isDuplicate && <Tag color="default" style={{ fontSize: 9 }}>Shown</Tag>}
      </div>

      {dataInfo?.relation_type && !isDuplicate && (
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

// Node types map for ReactFlow
export const traceNodeTypes = {
  run: RunCardNode,
  data: DataItemNode,
};