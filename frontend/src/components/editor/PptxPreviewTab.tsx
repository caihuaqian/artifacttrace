//! PPTX Preview Tab Component
//!
//! Preview PowerPoint presentations (.pptx) using pptx-preview library

import { useState, useEffect, useRef } from 'react';
import { useTranslation } from 'react-i18next';
import { Spin } from 'antd';
import { init } from 'pptx-preview';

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

export default function PptxPreviewTab({ fileId: _fileId, filePath, fileName: _fileName, taskId }: Props) {
  const { t } = useTranslation();
  const [isLoading, setIsLoading] = useState(true);
  const [error, setError] = useState<string | null>(null);
  const containerRef = useRef<HTMLDivElement>(null);
  const previewerRef = useRef<ReturnType<typeof init> | null>(null);

  //! Construct file URL
  const fileUrl = `/api/files/${taskId}/${filePath}`;

  //! Load and render pptx
  useEffect(() => {
    const loadPptx = async () => {
      if (!containerRef.current) return;

      setIsLoading(true);
      setError(null);

      try {
        // Clear any leftover DOM from Strict Mode remount (destroy may not fully clean up)
        containerRef.current.innerHTML = '';

        // Use parent container's actual dimensions for responsive preview
        const parentEl = containerRef.current.parentElement;
        const previewWidth = parentEl?.clientWidth || 960;
        const previewHeight = parentEl?.clientHeight || 720;

        // Initialize previewer with container size
        previewerRef.current = init(containerRef.current, {
          width: previewWidth,
          height: previewHeight,
        });

        // Fetch the pptx file
        const response = await fetch(fileUrl);
        if (!response.ok) {
          throw new Error(`Failed to fetch file: ${response.status}`);
        }

        const arrayBuffer = await response.arrayBuffer();

        // Render using pptx-preview
        await previewerRef.current.preview(arrayBuffer);

        // Override default black background to white
        const wrapper = containerRef.current.querySelector('.pptx-preview-wrapper') as HTMLElement;
        if (wrapper) {
          wrapper.style.background = '#fff';
        }

        setIsLoading(false);
      } catch (e) {
        console.error('Failed to render pptx:', e);
        setError(e instanceof Error ? e.message : 'Failed to render presentation');
        setIsLoading(false);
      }
    };

    loadPptx();

    // Cleanup
    return () => {
      if (previewerRef.current) {
        previewerRef.current.destroy();
      }
    };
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
        <span style={{ fontSize: 48 }}>📊</span>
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
      {/* PPTX viewer */}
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

        {/* Render container for pptx-preview */}
        <div
          ref={containerRef}
          style={{
            minHeight: '100%',
          }}
        />
      </div>
    </div>
  );
}