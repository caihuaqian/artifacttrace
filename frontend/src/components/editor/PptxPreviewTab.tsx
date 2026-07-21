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
    // cancelled 标志：Strict Mode 会 mount→unmount→mount，
    // 第一次的 async preview 完成后不能继续写入（否则会和第二次叠加成双倍页数）
    let cancelled = false;
    let previewer: ReturnType<typeof init> | null = null;

    const loadPptx = async () => {
      if (!containerRef.current) return;

      setIsLoading(true);
      setError(null);

      try {
        // 清空容器，并为本次渲染创建独立子元素。
        // cleanup 时移除该子元素即可让旧 previewer 的异步写入脱离 DOM，不影响显示。
        containerRef.current.innerHTML = '';
        const targetEl = document.createElement('div');
        containerRef.current.appendChild(targetEl);

        // Use parent container's actual dimensions for responsive preview
        const parentEl = containerRef.current.parentElement;
        const previewWidth = parentEl?.clientWidth || 960;
        const previewHeight = parentEl?.clientHeight || 720;

        // Initialize previewer with container size（绑定到本次独立子元素）
        previewer = init(targetEl, {
          width: previewWidth,
          height: previewHeight,
        });
        previewerRef.current = previewer;

        // Fetch the pptx file
        const response = await fetch(fileUrl);
        if (cancelled) return;
        if (!response.ok) {
          throw new Error(`Failed to fetch file: ${response.status}`);
        }

        const arrayBuffer = await response.arrayBuffer();
        if (cancelled) return;

        // Render using pptx-preview
        await previewer.preview(arrayBuffer);
        if (cancelled) return;

        // Override default black background to white
        const wrapper = targetEl.querySelector('.pptx-preview-wrapper') as HTMLElement;
        if (wrapper) {
          wrapper.style.background = '#fff';
        }

        setIsLoading(false);
      } catch (e) {
        if (cancelled) return;
        console.error('Failed to render pptx:', e);
        setError(e instanceof Error ? e.message : 'Failed to render presentation');
        setIsLoading(false);
      }
    };

    loadPptx();

    // Cleanup
    return () => {
      cancelled = true;
      // 移除本次的子元素，旧 previewer 即使还在异步写入也已脱离 DOM
      if (containerRef.current) {
        containerRef.current.innerHTML = '';
      }
      if (previewer) {
        try {
          previewer.destroy();
        } catch {
          // destroy 可能因 DOM 已移除而抛错，忽略
        }
      }
      previewerRef.current = null;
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