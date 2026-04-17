//! Diff Editor Component
//!
//! Monaco DiffEditor wrapper for side-by-side file comparison

import { useMemo } from 'react';
import { DiffEditor } from '@monaco-editor/react';
import { Spin } from 'antd';
import { getMonacoLanguage, FileType } from '../../store/editorStore';

interface Props {
  //! Original content (left side)
  originalContent: string;
  //! Modified content (right side)
  modifiedContent: string;
  //! Original label (displayed above left editor)
  originalLabel: string;
  //! Modified label (displayed above right editor)
  modifiedLabel: string;
  //! File type for language detection
  fileType: FileType;
  //! File name for language detection
  fileName: string;
  //! Callback when diff panel closed
  onClose: () => void;
}

export default function DiffEditorComponent({
  originalContent,
  modifiedContent,
  originalLabel,
  modifiedLabel,
  fileType,
  fileName,
  onClose,
}: Props) {
  //! Get Monaco language
  const language = useMemo(() => getMonacoLanguage(fileType, fileName), [fileType, fileName]);

  //! Count diff stats
  const stats = useMemo(() => {
    const originalLines = originalContent.split('\n').length;
    const modifiedLines = modifiedContent.split('\n').length;
    const additions = Math.max(0, modifiedLines - originalLines);
    const deletions = Math.max(0, originalLines - modifiedLines);
    return { additions, deletions, originalLines, modifiedLines };
  }, [originalContent, modifiedContent]);

  return (
    <div className="diff-editor-wrapper">
      {/* Header with labels and stats */}
      <div className="diff-header">
        <div className="diff-header-left">
          <span className="diff-label">{originalLabel}</span>
        </div>
        <div className="diff-header-right">
          <span className="diff-label">{modifiedLabel}</span>
          <span className="diff-stats">
            {stats.additions > 0 && <span className="stat-add">+{stats.additions}</span>}
            {stats.deletions > 0 && <span className="stat-del">-{stats.deletions}</span>}
          </span>
        </div>
        <button className="diff-close-btn" onClick={onClose}>
          ✕
        </button>
      </div>

      {/* Monaco DiffEditor */}
      <div className="diff-editor-content">
        <DiffEditor
          height="100%"
          language={language}
          original={originalContent}
          modified={modifiedContent}
          options={{
            readOnly: true,
            renderSideBySide: true,
            minimap: { enabled: false },
            scrollBeyondLastLine: false,
            fontSize: 14,
            lineNumbers: 'on',
            wordWrap: 'on',
            automaticLayout: true,
            folding: true,
            // Custom diff rendering
            renderOverviewRuler: true,
            diffWordWrap: 'on',
            // Hide original/modified labels (we show our own)
            originalEditable: false,
          }}
          theme="vs-light"
          loading={<Spin size="large" />}
        />
      </div>
    </div>
  );
}