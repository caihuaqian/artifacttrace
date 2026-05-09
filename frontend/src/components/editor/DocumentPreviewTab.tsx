//! Document Preview Tab Component
//!
//! Preview document files: pdf (P0)
//! Uses iframe for PDF display

import { useState } from 'react';
import { useTranslation } from 'react-i18next';
import { Spin } from 'antd';

interface Props {
  //! File ID (used as unique key)
  fileId: string;
  //! File path relative to task
  filePath: string;
  //! File name for display
  fileName: string;
  //! Task ID for API URL
  taskId: string;
}

export default function DocumentPreviewTab({ fileId, filePath, fileName, taskId }: Props) {
  const { t } = useTranslation();
  const [isLoading, setIsLoading] = useState(true);
  const [error, setError] = useState<string | null>(null);

  //! Construct file URL
  const fileUrl = `/api/files/${taskId}/${filePath}`;

  //! Handle iframe load
  const handleLoad = () => {
    setIsLoading(false);
    setError(null);
  };

  //! Handle iframe error (timeout-based detection)
  //! Most browsers don't fire error event for iframe, so we use timeout
  useState(() => {
    const timeout = setTimeout(() => {
      if (isLoading) {
        // Still loading after 30s, might be error
        // But don't set error immediately, let user decide
      }
    }, 30000);
    return () => clearTimeout(timeout);
  });

  //! Error state
  if (error) {
    return (
      <div style={{
        display: 'flex',
        flexDirection: 'column',
        justifyContent: 'center',
        alignItems: 'center',
        height: '100%',
        color: '#999',
        gap: 8,
      }}>
        <span style={{ fontSize: 48 }}>📄</span>
        <p>{error}</p>
        <p style={{ fontSize: 12, color: '#666' }}>{filePath}</p>
        <a
          href={fileUrl}
          target="_blank"
          rel="noopener noreferrer"
          style={{ color: '#1890ff' }}
        >
          {t('preview.downloadFile') || 'Download file'}
        </a>
      </div>
    );
  }

  //! Get file extension
  const ext = fileName.split('.').pop()?.toLowerCase() || '';

  return (
    <div style={{
      display: 'flex',
      flexDirection: 'column',
      height: '100%',
      background: '#f5f5f5',
    }}>
      {/* Toolbar */}
      <div style={{
        display: 'flex',
        alignItems: 'center',
        gap: 8,
        padding: '8px 16px',
        borderBottom: '1px solid #d9d9d9',
        background: '#fafafa',
        flexShrink: 0,
      }}>
        <span style={{ fontSize: 13, color: '#666' }}>
          {fileName}
        </span>
        <a
          href={fileUrl}
          target="_blank"
          rel="noopener noreferrer"
          style={{
            marginLeft: 'auto',
            fontSize: 13,
            color: '#1890ff',
          }}
        >
          {t('preview.openInNewTab') || 'Open in new tab'}
        </a>
      </div>

      {/* PDF viewer */}
      <div style={{
        flex: 1,
        overflow: 'hidden',
        position: 'relative',
      }}>
        {isLoading && (
          <div style={{
            position: 'absolute',
            top: 0,
            left: 0,
            right: 0,
            bottom: 0,
            display: 'flex',
            justifyContent: 'center',
            alignItems: 'center',
            background: 'rgba(255, 255, 255, 0.7)',
          }}>
            <Spin size="large" tip={t('preview.loading') || 'Loading...'} />
          </div>
        )}

        {/* PDF via iframe */}
        <iframe
          src={`${fileUrl}#toolbar=1&navpanes=0&scrollbar=1`}
          title={fileName}
          onLoad={handleLoad}
          style={{
            width: '100%',
            height: '100%',
            border: 'none',
          }}
        />
      </div>
    </div>
  );
}