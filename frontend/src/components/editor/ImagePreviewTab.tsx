//! Image Preview Tab Component
//!
//! Preview image files: png, jpg, jpeg, gif, svg, webp, bmp, ico
//! Uses HTML <img> tag directly with API URL

import { useState } from 'react';
import { useTranslation } from 'react-i18next';
import { Spin } from 'antd';
import { ZoomInOutlined, ZoomOutOutlined, ReloadOutlined } from '@ant-design/icons';

interface Props {
  //! File ID (used as unique key)
  fileId: string;
  //! File path relative to task
  filePath: string;
  //! Task ID for API URL
  taskId: string;
}

export default function ImagePreviewTab({ fileId: _fileId, filePath, taskId }: Props) {
  const { t } = useTranslation();
  const [scale, setScale] = useState(1);
  const [isLoading, setIsLoading] = useState(true);
  const [error, setError] = useState<string | null>(null);

  //! Construct file URL
  const fileUrl = `/api/files/${taskId}/${filePath}`;

  //! Handle image load
  const handleLoad = () => {
    setIsLoading(false);
    setError(null);
  };

  //! Handle image error
  const handleError = () => {
    setIsLoading(false);
    setError(t('preview.imageLoadFailed') || 'Failed to load image');
  };

  //! Zoom controls
  const zoomIn = () => setScale(s => Math.min(s + 0.25, 4));
  const zoomOut = () => setScale(s => Math.max(s - 0.25, 0.25));
  const resetZoom = () => setScale(1);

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
        <span style={{ fontSize: 48 }}>📷</span>
        <p>{error}</p>
        <p style={{ fontSize: 12, color: '#666' }}>{filePath}</p>
      </div>
    );
  }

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
          {t('preview.zoom')}: {Math.round(scale * 100)}%
        </span>
        <button
          onClick={zoomOut}
          disabled={scale <= 0.25}
          style={{
            padding: '4px 8px',
            border: '1px solid #d9d9d9',
            borderRadius: 4,
            background: scale <= 0.25 ? '#f5f5f5' : '#fff',
            cursor: scale <= 0.25 ? 'not-allowed' : 'pointer',
          }}
        >
          <ZoomOutOutlined />
        </button>
        <button
          onClick={zoomIn}
          disabled={scale >= 4}
          style={{
            padding: '4px 8px',
            border: '1px solid #d9d9d9',
            borderRadius: 4,
            background: scale >= 4 ? '#f5f5f5' : '#fff',
            cursor: scale >= 4 ? 'not-allowed' : 'pointer',
          }}
        >
          <ZoomInOutlined />
        </button>
        <button
          onClick={resetZoom}
          style={{
            padding: '4px 8px',
            border: '1px solid #d9d9d9',
            borderRadius: 4,
            background: '#fff',
            cursor: 'pointer',
          }}
        >
          <ReloadOutlined />
        </button>
      </div>

      {/* Image container */}
      <div style={{
        flex: 1,
        overflow: 'auto',
        display: 'flex',
        justifyContent: 'center',
        alignItems: 'center',
        padding: 16,
      }}>
        {isLoading && (
          <Spin size="large" />
        )}
        <img
          src={fileUrl}
          alt={filePath}
          onLoad={handleLoad}
          onError={handleError}
          style={{
            maxWidth: '100%',
            maxHeight: '100%',
            transform: `scale(${scale})`,
            transformOrigin: 'center center',
            objectFit: 'contain',
            display: isLoading ? 'none' : 'block',
          }}
        />
      </div>
    </div>
  );
}