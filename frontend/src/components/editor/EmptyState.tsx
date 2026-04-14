//! Empty State Component
//!
//! Display when no files are open in editor

import { useTranslation } from 'react-i18next';
import { FileOutlined } from '@ant-design/icons';
import './EmptyState.css';

interface Props {
  onFileSelectHint?: () => void;
}

export default function EmptyState({ onFileSelectHint }: Props) {
  const { t } = useTranslation();

  return (
    <div className="editor-empty-state" onClick={onFileSelectHint}>
      <div className="empty-state-box">
        <FileOutlined className="empty-icon" />
        <p className="empty-title">{t('editor.emptyTitle')}</p>
        <p className="empty-subtitle">{t('editor.emptySubtitle')}</p>
      </div>
    </div>
  );
}