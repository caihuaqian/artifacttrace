//! Empty State Component
//!
//! Display when no files are open in editor

import { FileOutlined } from '@ant-design/icons';
import './EmptyState.css';

interface Props {
  onFileSelectHint?: () => void;
}

export default function EmptyState({ onFileSelectHint }: Props) {
  return (
    <div className="editor-empty-state" onClick={onFileSelectHint}>
      <div className="empty-state-box">
        <FileOutlined className="empty-icon" />
        <p className="empty-title">双击左侧文件树中的文件开始编辑</p>
        <p className="empty-subtitle">或从左侧文件树选择文件</p>
      </div>
    </div>
  );
}