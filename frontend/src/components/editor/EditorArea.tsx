//! Editor Area Component
//!
//! Monaco Editor wrapper with content management

import { useEffect, useRef, useCallback } from 'react';
import Editor from '@monaco-editor/react';
import type { OnMount } from '@monaco-editor/react';
import { Spin } from 'antd';
import { useEditorStore, getMonacoLanguage } from '../../store/editorStore';

interface Props {
  onSave?: (fileId: string) => Promise<void>;
  onLoad?: (fileId: string) => Promise<void>;
  onSelectionChange?: (selection: { text: string; startLine: number; endLine: number; byteOffset: number; byteCount: number } | null) => void;
}

export default function EditorArea({ onSave, onLoad, onSelectionChange }: Props) {
  const { tabs, activeTabId, contents, isLoading, updateContent } = useEditorStore();
  const editorRef = useRef<any>(null);
  const monacoRef = useRef<any>(null);

  //! Get active tab
  const activeTab = tabs.find(t => t.fileId === activeTabId);

  //! Handle editor mount
  const handleEditorMount: OnMount = (editor, monaco) => {
    editorRef.current = editor;
    monacoRef.current = monaco;

    //! Register save shortcut
    editor.addCommand(monaco.KeyMod.CtrlCmd | monaco.KeyCode.KeyS, () => {
      if (activeTabId && onSave) {
        onSave(activeTabId);
      }
    });

    //! Listen for selection changes
    editor.onDidChangeCursorSelection(() => {
      if (!onSelectionChange) return;

      const selection = editor.getSelection();
      const model = editor.getModel();

      if (selection && model) {
        const text = model.getValueInRange(selection);

        if (text) {
          // Calculate byte offset and count using Monaco API
          // Note: Monaco uses UTF-16 positions, we need to convert to UTF-8 byte offsets
          const startPosition = selection.getStartPosition();
          const endPosition = selection.getEndPosition();

          // Get offset at start position (Monaco returns UTF-16 code unit offset)
          // For ASCII text, UTF-16 offset = UTF-8 byte offset
          // For non-ASCII, we need to calculate actual UTF-8 byte offset
          const startOffset = model.getOffsetAt(startPosition);
          const endOffset = model.getOffsetAt(endPosition);

          // Calculate UTF-8 byte count from the selected text
          const byteCount = new TextEncoder().encode(text).length;

          onSelectionChange({
            text,
            startLine: selection.startLineNumber,
            endLine: selection.endLineNumber,
            byteOffset: startOffset,
            byteCount: byteCount,
          });
        } else {
          onSelectionChange(null);
        }
      } else {
        onSelectionChange(null);
      }
    });
  };

  //! Handle content change
  const handleContentChange = useCallback((value: string | undefined) => {
    if (activeTabId && value !== undefined) {
      updateContent(activeTabId, value);
    }
  }, [activeTabId, updateContent]);

  //! Sync editor content when tab changes
  useEffect(() => {
    if (editorRef.current && activeTabId) {
      const content = contents[activeTabId] ?? '';
      const currentContent = editorRef.current.getValue();
      if (content !== currentContent) {
        editorRef.current.setValue(content);
      }
    }
  }, [activeTabId, contents]);

  //! Load content when tab opened but content not loaded
  // Only load if loadedAt is 0 (never loaded) - this prevents loading for newly created empty files
  useEffect(() => {
    if (activeTab && activeTab.loadedAt === 0 && onLoad) {
      onLoad(activeTab.fileId);
    }
  }, [activeTab, onLoad]);

  //! Loading state
  if (isLoading) {
    return (
      <div style={{ display: 'flex', justifyContent: 'center', alignItems: 'center', height: '100%' }}>
        <Spin size="large" />
      </div>
    );
  }

  //! Empty state
  if (!activeTab) {
    return null;
  }

  //! Binary file handling
  if (activeTab.fileType === 'binary') {
    return (
      <div style={{ display: 'flex', justifyContent: 'center', alignItems: 'center', height: '100%', color: '#999' }}>
        <p>此文件类型不支持编辑</p>
      </div>
    );
  }

  //! Get Monaco language
  const language = getMonacoLanguage(activeTab.fileType, activeTab.fileName);

  //! Get content
  const content = contents[activeTab.fileId] || '';

  return (
    <div style={{ height: '100%', width: '100%' }}>
      <Editor
        height="100%"
        language={language}
        value={content}
        onChange={handleContentChange}
        onMount={handleEditorMount}
        theme="vs-light"
        options={{
          fontSize: 14,
          lineNumbers: 'on',
          minimap: { enabled: false },
          wordWrap: 'on',
          automaticLayout: true,
          scrollBeyondLastLine: false,
          readOnly: false,
          tabSize: 2,
          renderWhitespace: 'selection',
          folding: true,
          bracketPairColorization: { enabled: true },
          // Disable hover tooltips
          hover: { enabled: false },
        }}
        loading={<Spin />}
      />
    </div>
  );
}