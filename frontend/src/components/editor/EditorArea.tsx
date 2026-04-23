//! Editor Area Component
//!
//! Router component that delegates to:
//! - EditorCore: regular file editing
//! - VersionHistoryTab: version history viewing
//! - DiffEditorTab: diff viewing between two versions
//! - BackgroundToolTab: BackgroundTool output viewing

import { useEffect, useRef } from 'react';
import { Spin } from 'antd';
import { useEditorStore } from '../../store/editorStore';
import EditorCore from './EditorCore';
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
  if (activeTab.isBackgroundToolTab && activeTab.backgroundToolInfo && taskId) {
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