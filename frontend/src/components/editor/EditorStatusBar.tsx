//! Editor Status Bar Component
//!
//! Display file info and status at bottom of editor

import { useEditorStore, FileType } from '../../store/editorStore';
import './EditorStatusBar.css';

interface Props {
  onSave?: (fileId: string) => Promise<void>;
}

export default function EditorStatusBar({ onSave }: Props) {
  const { tabs, activeTabId, contents } = useEditorStore();
  const activeTab = tabs.find(t => t.fileId === activeTabId);

  if (!activeTab) {
    return null;
  }

  //! Format file type
  const formatFileType = (type: FileType): string => {
    const typeNames: Record<FileType, string> = {
      [FileType.Markdown]: 'Markdown',
      [FileType.Yaml]: 'YAML',
      [FileType.Json]: 'JSON',
      [FileType.Code]: 'Code',
      [FileType.Text]: 'Text',
      [FileType.Binary]: 'Binary',
    };
    return typeNames[type] || 'Text';
  };

  //! Format saved status
  const formatSavedStatus = (): string => {
    if (activeTab.isExternallyModified) {
      return '外部已修改';
    }
    if (activeTab.isUnsaved) {
      return '未保存';
    }
    return '已保存';
  };

  //! Get content stats
  const content = contents[activeTab.fileId] || '';
  const lines = content.split('\n').length;
  const chars = content.length;

  //! Handle save click
  const handleSaveClick = () => {
    if (activeTabId && onSave && activeTab.isUnsaved) {
      onSave(activeTabId);
    }
  };

  return (
    <div className="editor-status-bar">
      <div className="status-left">
        <span className="status-file-name">{activeTab.fileName}</span>
        <span className="status-separator">|</span>
        <span className="status-file-type">{formatFileType(activeTab.fileType)}</span>
        <span className="status-separator">|</span>
        <span className="status-lines">{lines} 行</span>
        <span className="status-separator">|</span>
        <span className="status-chars">{chars} 字符</span>
      </div>
      <div className="status-right">
        {activeTab.isExternallyModified && (
          <span className="status-modified">⚠ 外部已修改</span>
        )}
        <span
          className={`status-saved ${activeTab.isUnsaved ? 'unsaved' : ''}`}
          onClick={handleSaveClick}
          style={{ cursor: activeTab.isUnsaved ? 'pointer' : 'default' }}
        >
          {formatSavedStatus()}
        </span>
      </div>
    </div>
  );
}