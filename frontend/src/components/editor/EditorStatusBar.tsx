//! Editor Status Bar Component
//!
//! Display file info and status at bottom of editor

import { useTranslation } from 'react-i18next';
import { useEditorStore, FileType } from '../../store/editorStore';
import './EditorStatusBar.css';

interface Props {
  onSave?: (fileId: string) => Promise<void>;
}

export default function EditorStatusBar({ onSave }: Props) {
  const { t } = useTranslation();
  const { tabs, activeTabId, contents } = useEditorStore();
  const activeTab = tabs.find(t => t.fileId === activeTabId);

  if (!activeTab) {
    return null;
  }

  //! Format file type
  const formatFileType = (type: FileType): string => {
    const typeNames: Record<FileType, string> = {
      [FileType.Markdown]: 'Markdown',
      [FileType.Html]: 'HTML',
      [FileType.Yaml]: 'YAML',
      [FileType.Json]: 'JSON',
      [FileType.Code]: 'Code',
      [FileType.Text]: 'Text',
      [FileType.Binary]: 'Binary',
      [FileType.Image]: 'Image',
      [FileType.Document]: 'Document',
      [FileType.Spreadsheet]: 'Spreadsheet',
      [FileType.Presentation]: 'Presentation',
      [FileType.Audio]: 'Audio',
      [FileType.Video]: 'Video',
    };
    return typeNames[type] || 'Text';
  };

  //! Format saved status
  const formatSavedStatus = (): string => {
    if (activeTab.isExternallyModified) {
      return t('editor.externallyModified');
    }
    if (activeTab.isUnsaved) {
      return t('editor.unsaved');
    }
    return t('editor.saved');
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
        <span className="status-lines">{t('editor.lines', { count: lines })}</span>
        <span className="status-separator">|</span>
        <span className="status-chars">{t('editor.chars', { count: chars })}</span>
      </div>
      <div className="status-right">
        {activeTab.isExternallyModified && (
          <span className="status-modified">⚠ {t('editor.externallyModified')}</span>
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