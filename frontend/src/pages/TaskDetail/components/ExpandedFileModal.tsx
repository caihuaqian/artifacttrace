//! ExpandedFileModal component - modal for expanded file view

import { TaskDetailView } from '../../../components/TaskDetailView';
import type { Task } from '../../../services/api';

interface ExpandedFileModalProps {
  expandedFile: string | null;
  task: Task;
  onClose: () => void;
  onSelectionChange: (selection: { text: string; startLine: number; endLine: number; byteOffset: number; byteCount: number } | null) => void;
  isArtifact: (path: string) => boolean;
  onOpenTrace: (path: string) => void;
  onTabClose: (closedFilePath: string, newActiveFilePath: string | null) => void;
}

export function ExpandedFileModal({
  expandedFile,
  task,
  onClose,
  onSelectionChange,
  isArtifact,
  onOpenTrace,
  onTabClose,
}: ExpandedFileModalProps) {
  if (!expandedFile) return null;

  return (
    <div
      onClick={onClose}
      style={{
        position: 'fixed',
        top: 0,
        left: 0,
        right: 0,
        bottom: 0,
        background: 'rgba(0, 0, 0, 0.5)',
        display: 'flex',
        alignItems: 'center',
        justifyContent: 'center',
        zIndex: 1000,
      }}
    >
      <div
        onClick={(e) => e.stopPropagation()}
        style={{
          width: '90vw',
          height: '90vh',
          background: 'var(--bg)',
          borderRadius: 'var(--radius-md)',
          boxShadow: '0 4px 20px rgba(0,0,0,0.3)',
          display: 'flex',
          flexDirection: 'column',
          overflow: 'hidden',
        }}
      >
        <TaskDetailView
          taskId={task.id}
          selectedFilePath={expandedFile}
          onSelectionChange={onSelectionChange}
          isArtifact={isArtifact(expandedFile)}
          onOpenTrace={onOpenTrace}
          onTabClose={onTabClose}
        />
      </div>
    </div>
  );
}