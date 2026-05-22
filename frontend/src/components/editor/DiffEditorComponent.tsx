//! Diff Editor Component
//!
//! Monaco DiffEditor wrapper for side-by-side file comparison

import { useMemo, useRef, useEffect } from 'react';
import { DiffEditor } from '@monaco-editor/react';
import { Spin } from 'antd';
import { getMonacoLanguage, FileType } from '../../store/editorStore';
import './DiffEditor.css';

interface Props {
  //! Original content (left side)
  originalContent: string;
  //! Modified content (right side)
  modifiedContent: string;
  //! Original label (displayed above left editor)
  originalLabel?: string;
  //! Modified label (displayed above right editor)
  modifiedLabel?: string;
  //! File type for language detection
  fileType: FileType;
  //! File name for language detection
  fileName: string;
  //! Callback when diff panel closed (optional)
  onClose?: () => void;
  //! Hide header (useful when parent provides its own header)
  hideHeader?: boolean;
}

export default function DiffEditorComponent({
  originalContent,
  modifiedContent,
  originalLabel = '原始版本',
  modifiedLabel = '修改版本',
  fileType,
  fileName,
  onClose,
  hideHeader = false,
}: Props) {
  //! DiffEditor ref
  const diffEditorRef = useRef<any>(null);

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

  //! Handle diff editor mount
  const handleDiffEditorMount = (editor: any) => {
    diffEditorRef.current = editor;

    //! Get individual editors
    const originalEditor = editor.getOriginalEditor();
    const modifiedEditor = editor.getModifiedEditor();

    //! Apply wordWrap to ensure both editors wrap properly
    const applyWordWrap = () => {
      if (originalEditor) {
        originalEditor.updateOptions({
          wordWrap: 'on',
          readOnly: false,
        });
      }
      if (modifiedEditor) {
        modifiedEditor.updateOptions({
          wordWrap: 'on',
        });
      }
    };

    //! Apply with delays (layout may not be ready immediately)
    applyWordWrap();
    setTimeout(applyWordWrap, 50);
  };

  //! Re-apply wordWrap when content changes
  useEffect(() => {
    if (diffEditorRef.current) {
      const applyWordWrap = () => {
        const originalEditor = diffEditorRef.current.getOriginalEditor();
        const modifiedEditor = diffEditorRef.current.getModifiedEditor();

        if (originalEditor) {
          originalEditor.updateOptions({ wordWrap: 'on' });
        }
        if (modifiedEditor) {
          modifiedEditor.updateOptions({ wordWrap: 'on' });
        }
      };

      applyWordWrap();
    }
  }, [originalContent, modifiedContent]);

  return (
    <div className="diff-editor-wrapper">
      {/* Header with labels and stats (only show if not hidden) */}
      {!hideHeader && (onClose || originalLabel || modifiedLabel) && (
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
          {onClose && (
            <button className="diff-close-btn" onClick={onClose}>
              ✕
            </button>
          )}
        </div>
      )}

      {/* Monaco DiffEditor */}
      <div className="diff-editor-content">
        <DiffEditor
          height="100%"
          language={language}
          original={originalContent}
          modified={modifiedContent}
          onMount={handleDiffEditorMount}
          options={{
            readOnly: false,
            renderSideBySide: true,
            useInlineViewWhenSpaceIsLimited: false,  //! Force side-by-side even when space is limited
            minimap: { enabled: false },
            scrollBeyondLastLine: false,
            fontFamily: 'Menlo, Monaco, Consolas, "SF Mono", "JetBrains Mono", "Courier New", monospace',
            fontSize: 14,
            lineNumbers: 'on',
            wordWrap: 'on',
            wrappingIndent: 'indent',
            automaticLayout: true,
            folding: true,
            renderOverviewRuler: true,
            diffWordWrap: 'on',
            originalEditable: true,
          }}
          theme="vs-light"
          loading={<Spin size="large" />}
        />
      </div>
    </div>
  );
}