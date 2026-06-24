//! DOCX Preview Tab Component
//!
//! Preview Word documents (.docx) using docx-preview library

import { useState, useEffect, useRef } from 'react';
import { useTranslation } from 'react-i18next';
import { Spin } from 'antd';
import { renderAsync } from 'docx-preview';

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

export default function DocxPreviewTab({ fileId: _fileId, filePath, fileName: _fileName, taskId }: Props) {
  const { t } = useTranslation();
  const [isLoading, setIsLoading] = useState(true);
  const [error, setError] = useState<string | null>(null);
  const containerRef = useRef<HTMLDivElement>(null);

  //! Construct file URL
  const fileUrl = `/api/files/${taskId}/${filePath}`;

  //! Load and render docx
  useEffect(() => {
    const loadDocx = async () => {
      if (!containerRef.current) return;

      setIsLoading(true);
      setError(null);

      try {
        // Fetch the docx file
        const response = await fetch(fileUrl);
        if (!response.ok) {
          throw new Error(`Failed to fetch file: ${response.status}`);
        }

        const arrayBuffer = await response.arrayBuffer();

        // Render using docx-preview
        await renderAsync(arrayBuffer, containerRef.current, undefined, {
          className: 'docx-preview-wrapper',
          inWrapper: true,
          ignoreWidth: false,
          ignoreHeight: false,
          ignoreFonts: false,
          breakPages: true,
          ignoreLastRenderedPageBreak: true,
          experimental: false,
          trimXmlDeclaration: true,
          useBase64URL: true,
          renderHeaders: true,
          renderFooters: true,
          renderFootnotes: true,
          renderEndnotes: true,
        });

        setIsLoading(false);
      } catch (e) {
        console.error('Failed to render docx:', e);
        setError(e instanceof Error ? e.message : 'Failed to render document');
        setIsLoading(false);
      }
    };

    loadDocx();
  }, [fileUrl]);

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
      {/* DOCX viewer */}
      <div style={{
        flex: 1,
        overflow: 'auto',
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
            <Spin size="large" tip={t('preview.loading') || '加载中...'} />
          </div>
        )}

        {/* Render container for docx-preview */}
        <div
          ref={containerRef}
          style={{
            padding: '16px',
            minHeight: '100%',
          }}
        />
      </div>
    </div>
  );
}