//! Editor Area Component
//!
//! Router component that delegates to:
//! - EditorCore: regular file editing
//! - ImagePreviewTab: image preview (png, jpg, jpeg, gif, svg, webp, bmp, ico)
//! - DocumentPreviewTab: document preview (pdf)
//! - DocxPreviewTab: Word document preview (docx)
//! - PptxPreviewTab: PowerPoint preview (pptx)
//! - SpreadsheetPreviewTab: spreadsheet preview (xls, xlsx, csv)
//! - VersionHistoryTab: version history viewing
//! - DiffEditorTab: diff viewing between two versions
//! - BackgroundToolTab: BackgroundTool output viewing

import { useEffect, useRef } from 'react';
import { Spin } from 'antd';
import { useEditorStore } from '../../store/editorStore';
import EditorCore from './EditorCore';
import ImagePreviewTab from './ImagePreviewTab';
import DocumentPreviewTab from './DocumentPreviewTab';
import DocxPreviewTab from './DocxPreviewTab';
import PptxPreviewTab from './PptxPreviewTab';
import SpreadsheetPreviewTab from './SpreadsheetPreviewTab';
import VersionHistoryTab from './VersionHistoryTab';
import DiffEditorTab from './DiffEditorTab';
import BackgroundToolTab from './BackgroundToolTab';

interface Props {
  onSave?: (fileId: string) => Promise<void>;
  onLoad?: (fileId: string) => Promise<void>;
  onSelectionChange?: (selection: {
    text: string;
    startLine: number;
    endLine: number;
    byteOffset: number;
    byteCount: number;
  } | null) => void;
  //! Task ID for BackgroundToolTab (cancel API)
  taskId?: string;
}

export default function EditorArea({ onSave, onLoad, onSelectionChange, taskId }: Props) {
  const { tabs, activeTabId, contents, isLoading } = useEditorStore();
  const prevActiveTabIdRef = useRef<string | null>(null);

  //! Get active tab
  const activeTab = tabs.find(t => t.fileId === activeTabId);

  //! Track previous activeTabId for reference
  useEffect(() => {
    prevActiveTabIdRef.current = activeTabId;
  }, [activeTabId]);

  //! Load content when tab opened but content not loaded
  //! Only load for regular file tabs (not terminal/backgroundTool/diff/versionHistory/image/document/spreadsheet)
  useEffect(() => {
    if (activeTab && activeTab.loadedAt === 0 && onLoad) {
      // Skip loading for special tab types or tabs without valid filePath
      // Also skip for image/document/spreadsheet types (previewed directly, no text content needed)
      if (activeTab.isTerminalTab ||
          activeTab.isBackgroundToolTab ||
          activeTab.isDiffTab ||
          activeTab.isVersionHistoryTab ||
          activeTab.fileType === 'binary' ||
          activeTab.fileType === 'image' ||
          activeTab.fileType === 'document' ||
          activeTab.fileType === 'spreadsheet' ||
          !activeTab.filePath) {  // Skip if filePath is empty (e.g. virtual tabs)
        return;
      }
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

  //! Image preview
  if (activeTab.fileType === 'image' && taskId) {
    return (
      <ImagePreviewTab
        fileId={activeTab.fileId}
        filePath={activeTab.filePath}
        taskId={taskId}
      />
    );
  }

  //! Document preview (PDF / DOCX)
  if (activeTab.fileType === 'document' && taskId) {
    // Check if it's a DOCX file
    const ext = activeTab.fileName.split('.').pop()?.toLowerCase();
    if (ext === 'docx') {
      return (
        <DocxPreviewTab
          fileId={activeTab.fileId}
          filePath={activeTab.filePath}
          fileName={activeTab.fileName}
          taskId={taskId}
        />
      );
    }
    // PDF and other documents
    return (
      <DocumentPreviewTab
        fileId={activeTab.fileId}
        filePath={activeTab.filePath}
        fileName={activeTab.fileName}
        taskId={taskId}
      />
    );
  }

  //! Spreadsheet preview (xls, xlsx, csv)
  if (activeTab.fileType === 'spreadsheet' && taskId) {
    return (
      <SpreadsheetPreviewTab
        fileId={activeTab.fileId}
        filePath={activeTab.filePath}
        fileName={activeTab.fileName}
        taskId={taskId}
      />
    );
  }

  //! Presentation preview (pptx)
  if (activeTab.fileType === 'presentation' && taskId) {
    return (
      <PptxPreviewTab
        fileId={activeTab.fileId}
        filePath={activeTab.filePath}
        fileName={activeTab.fileName}
        taskId={taskId}
      />
    );
  }

  //! Binary file handling
  if (activeTab.fileType === 'binary') {
    return (
      <div style={{ display: 'flex', justifyContent: 'center', alignItems: 'center', height: '100%', color: '#999' }}>
        <p>此文件类型不支持编辑</p>
      </div>
    );
  }

  //! Version History Tab
  if (activeTab.isVersionHistoryTab) {
    return (
      <VersionHistoryTab
        fileId={activeTab.fileId}
        filePath={activeTab.filePath}
        fileName={activeTab.fileName}
        fileType={activeTab.fileType}
        contents={contents}
      />
    );
  }

  //! Diff Tab
  if (activeTab.isDiffTab && activeTab.diffInfo) {
    return (
      <DiffEditorTab
        fileId={activeTab.fileId}
        filePath={activeTab.filePath}
        fileName={activeTab.fileName}
        fileType={activeTab.fileType}
        diffInfo={activeTab.diffInfo}
        contents={contents}
      />
    );
  }

  //! BackgroundTool Output Tab
  if (activeTab.isBackgroundToolTab && activeTab.toolContextInfo && taskId) {
    return (
      <BackgroundToolTab
        tab={activeTab}
        taskId={taskId}
      />
    );
  }

  //! Regular Editor
  return (
    <EditorCore
      onSave={onSave}
      onLoad={onLoad}
      onSelectionChange={onSelectionChange}
    />
  );
}