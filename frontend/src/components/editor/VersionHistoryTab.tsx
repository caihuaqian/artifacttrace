//! Version History Tab Component
//!
//! Displays file version history with:
//! - Version selection dropdowns (left/right)
//! - Diff mode when both versions selected
//! - Single view mode when right = <无>
//! - Delete version functionality
//! - Save to disk functionality

import { useEffect, useState, useCallback, useRef } from 'react';
import Editor, { DiffEditor } from '@monaco-editor/react';
import { Spin, Button, Dropdown, Select, message, Modal } from 'antd';
import { SwapOutlined, DeleteOutlined, SaveOutlined, ExclamationCircleOutlined, HistoryOutlined } from '@ant-design/icons';
import { useEditorStore, getMonacoLanguage, FileType } from '../../store/editorStore';
import { fileVersionsList, fileVersionGet, fileVersionDelete, fileWrite } from '../../services/api';
import type { FileVersion } from '../../services/api';
import './DiffEditor.css';

//! Special value for "no version selected" (show single version)
const NO_VERSION_VALUE = '<无>';

interface Props {
  fileId: string;
  filePath: string;
  fileName: string;
  fileType: FileType;
  contents: Record<string, string>;
}

export default function VersionHistoryTab({ fileId, filePath, fileName, fileType, contents }: Props) {
  //! Monaco ref for cleanup
  const monacoRef = useRef<any>(null);
  const diffEditorRef = useRef<any>(null);

  //! Version state
  const [versions, setVersions] = useState<FileVersion[]>([]);
  const [isLoadingVersions, setIsLoadingVersions] = useState(false);
  const [isLoadingContent, setIsLoadingContent] = useState(false);
  const [leftBlobId, setLeftBlobId] = useState<string>('');
  const [rightBlobId, setRightBlobId] = useState<string>(NO_VERSION_VALUE);

  //! Get Monaco language
  const language = getMonacoLanguage(fileType, fileName);

  //! Load version list on mount
  useEffect(() => {
    console.log('[VersionHistory] Loading versions for:', filePath);
    const loadVersions = async () => {
      const taskId = useEditorStore.getState().currentTaskId;
      if (!taskId) return;

      setIsLoadingVersions(true);
      try {
        const list = await fileVersionsList(taskId, filePath);
        console.log('[VersionHistory] Got versions:', list.length);
        setVersions(list);

        //! Load latest version content for left select (default)
        if (list.length > 0) {
          const latest = list[0];
          setLeftBlobId(latest.blob_id);
          const result = await fileVersionGet(taskId, filePath, latest.blob_id);
          useEditorStore.getState().updateVersionHistoryTab(
            fileId,
            latest.blob_id,
            null,
            result.content
          );
        }
      } catch (e) {
        console.error('Failed to load versions:', e);
        message.error('加载版本历史失败');
      } finally {
        setIsLoadingVersions(false);
      }
    };
    loadVersions();
  }, [fileId, filePath]);

  //! Cleanup diff editor models
  useEffect(() => {
    return () => {
      if (diffEditorRef.current) {
        try {
          const editor = diffEditorRef.current;
          const originalModel = editor.getOriginalEditor()?.getModel();
          const modifiedModel = editor.getModifiedEditor()?.getModel();
          if (originalModel) originalModel.dispose();
          if (modifiedModel) modifiedModel.dispose();
        } catch (e) {
          // Ignore cleanup errors
        }
        diffEditorRef.current = null;
      }
    };
  }, [leftBlobId, rightBlobId]);

  //! Handle version change
  const handleVersionHistoryChange = useCallback(async (side: 'left' | 'right', blobId: string) => {
    const taskId = useEditorStore.getState().currentTaskId;
    if (!taskId) return;

    //! Update local state
    if (side === 'left') {
      setLeftBlobId(blobId);
    } else {
      setRightBlobId(blobId);
    }

    //! If right is <无>, just load single version content
    if (side === 'right' && blobId === NO_VERSION_VALUE) {
      setIsLoadingContent(true);
      try {
        const result = await fileVersionGet(taskId, filePath, leftBlobId);
        useEditorStore.getState().updateVersionHistoryTab(
          fileId,
          leftBlobId,
          null,
          result.content
        );
      } catch (e) {
        console.error('Failed to load version:', e);
        message.error('加载版本失败');
      } finally {
        setIsLoadingContent(false);
      }
      return;
    }

    //! Load both versions for diff or single view
    setIsLoadingContent(true);
    try {
      const currentLeft = side === 'left' ? blobId : leftBlobId;
      const currentRight = side === 'right' ? blobId : rightBlobId;

      const leftResult = await fileVersionGet(taskId, filePath, currentLeft);

      if (currentRight === NO_VERSION_VALUE) {
        //! Single view mode
        useEditorStore.getState().updateVersionHistoryTab(
          fileId,
          currentLeft,
          null,
          leftResult.content
        );
      } else {
        //! Diff mode - load both
        const rightResult = await fileVersionGet(taskId, filePath, currentRight);
        useEditorStore.getState().updateVersionHistoryTab(
          fileId,
          currentLeft,
          currentRight,
          leftResult.content,
          rightResult.content
        );
      }
    } catch (e) {
      console.error('Failed to load version:', e);
      message.error('加载版本失败');
    } finally {
      setIsLoadingContent(false);
    }
  }, [fileId, filePath, leftBlobId, rightBlobId]);

  //! Swap versions
  const handleVersionHistorySwap = useCallback(() => {
    if (rightBlobId === NO_VERSION_VALUE) return;

    const newLeft = rightBlobId;
    const newRight = leftBlobId;
    setLeftBlobId(newLeft);
    setRightBlobId(newRight);

    const originalContent = contents[fileId + ':original'] || '';
    const modifiedContent = contents[fileId + ':modified'] || '';
    useEditorStore.getState().updateVersionHistoryTab(
      fileId,
      newLeft,
      newRight,
      modifiedContent,
      originalContent
    );
  }, [fileId, rightBlobId, leftBlobId, contents]);

  //! Delete version
  const handleDeleteVersion = useCallback((blobId: string) => {
    const version = versions.find(v => v.blob_id === blobId);
    if (!version) return;

    Modal.confirm({
      title: '删除历史版本',
      icon: <ExclamationCircleOutlined />,
      content: `确定删除版本 "${version.commit_message || '手动保存'}" (${version.timestamp_str})？删除后无法恢复。`,
      okText: '删除',
      cancelText: '取消',
      okButtonProps: { danger: true },
      onOk: async () => {
        const taskId = useEditorStore.getState().currentTaskId;
        if (!taskId) return;

        try {
          await fileVersionDelete(taskId, filePath, blobId);
          message.success('版本已删除');

          //! Refresh version list
          const list = await fileVersionsList(taskId, filePath);
          setVersions(list);

          //! If deleted current left version, switch to next
          if (blobId === leftBlobId && list.length > 0) {
            const newLeft = list[0].blob_id;
            setLeftBlobId(newLeft);
            const result = await fileVersionGet(taskId, filePath, newLeft);
            useEditorStore.getState().updateVersionHistoryTab(
              fileId,
              newLeft,
              rightBlobId === blobId ? NO_VERSION_VALUE : rightBlobId,
              result.content
            );
            if (rightBlobId === blobId) {
              setRightBlobId(NO_VERSION_VALUE);
            }
          } else if (blobId === rightBlobId) {
            setRightBlobId(NO_VERSION_VALUE);
            const leftContent = contents[fileId + ':original'] || '';
            useEditorStore.getState().updateVersionHistoryTab(
              fileId,
              leftBlobId,
              null,
              leftContent
            );
          }
        } catch (e) {
          console.error('Failed to delete version:', e);
          message.error('删除失败');
        }
      },
    });
  }, [versions, fileId, filePath, leftBlobId, rightBlobId, contents]);

  //! Save content to disk
  const handleSaveVersionHistory = useCallback(async () => {
    const taskId = useEditorStore.getState().currentTaskId;
    if (!taskId) return;

    const content = contents[fileId + ':original'] || '';

    Modal.confirm({
      title: '保存版本内容',
      icon: <ExclamationCircleOutlined />,
      content: `保存将覆盖磁盘当前版本 "${filePath}"，确定继续？`,
      okText: '确定保存',
      cancelText: '取消',
      onOk: async () => {
        try {
          await fileWrite(taskId, filePath, content);
          message.success('保存成功');
          useEditorStore.getState().convertVersionHistoryTabToNormal(fileId);
        } catch (e) {
          console.error('Failed to save:', e);
          message.error('保存失败');
        }
      },
    });
  }, [fileId, filePath, contents]);

  //! Handle content change (single mode)
  const handleVersionHistoryContentChange = useCallback((value: string | undefined) => {
    if (value === undefined) return;
    const newContents = { ...useEditorStore.getState().contents };
    newContents[fileId + ':original'] = value;
    useEditorStore.setState({ contents: newContents });
  }, [fileId]);

  //! Handle diff editor mount
  const handleDiffEditorMount = (editor: any, monaco: any) => {
    diffEditorRef.current = editor;
    monacoRef.current = monaco;

    //! Ensure both original and modified editors have consistent wordWrap
    //! Monaco DiffEditor sometimes has inconsistent wordWrap in side-by-side mode
    const originalEditor = editor.getOriginalEditor();
    const modifiedEditor = editor.getModifiedEditor();

    if (originalEditor && modifiedEditor) {
      originalEditor.updateOptions({ wordWrap: 'on' });
      modifiedEditor.updateOptions({ wordWrap: 'on' });
      console.log('[VersionHistoryTab] Both editors updated with wordWrap: on');
    }
  };

  //! Get content for display
  const leftContent = contents[fileId + ':original'] || '';
  const rightContent = contents[fileId + ':modified'] || '';
  const isDiffMode = rightBlobId !== NO_VERSION_VALUE;

  //! Get current version label
  const currentVersion = versions.find(v => v.blob_id === leftBlobId);
  const leftLabel = currentVersion
    ? `${currentVersion.timestamp_str} - ${currentVersion.commit_message || '手动保存'}`
    : '选择版本';

  //! Build select options
  const versionOptions = versions.map(v => ({
    value: v.blob_id,
    label: `${v.timestamp_str} - ${v.commit_message || '手动保存'}`,
  }));

  const rightOptions = [
    { value: NO_VERSION_VALUE, label: NO_VERSION_VALUE },
    ...versionOptions,
  ];

  //! Custom dropdown content for left version select (with delete button)
  const leftDropdownContent = (
    <div
      style={{
        minWidth: 280,
        maxHeight: 400,
        overflowY: 'auto',
        backgroundColor: '#fff',
        borderRadius: 8,
        boxShadow: '0 2px 8px rgba(0,0,0,0.15)',
      }}
    >
      {isLoadingVersions ? (
        <div style={{ padding: 24, textAlign: 'center' }}>
          <Spin size="small" />
        </div>
      ) : versions.length === 0 ? (
        <div style={{ padding: 16, color: '#999' }}>暂无历史版本</div>
      ) : (
        versions.map((v) => (
          <div
            key={v.blob_id}
            style={{
              display: 'flex',
              alignItems: 'center',
              justifyContent: 'space-between',
              padding: '8px 12px',
              cursor: 'pointer',
              backgroundColor: v.blob_id === leftBlobId ? '#e6f7ff' : 'transparent',
              transition: 'background 0.2s',
            }}
            onMouseEnter={(e) => {
              if (v.blob_id !== leftBlobId) {
                e.currentTarget.style.backgroundColor = '#f5f5f5';
              }
            }}
            onMouseLeave={(e) => {
              if (v.blob_id !== leftBlobId) {
                e.currentTarget.style.backgroundColor = 'transparent';
              }
            }}
            onClick={() => handleVersionHistoryChange('left', v.blob_id)}
          >
            <div style={{ flex: 1, overflow: 'hidden' }}>
              <div
                style={{
                  fontWeight: v.blob_id === leftBlobId ? 500 : 400,
                  overflow: 'hidden',
                  textOverflow: 'ellipsis',
                  whiteSpace: 'nowrap',
                }}
              >
                {v.commit_message || '手动保存'}
              </div>
              <div style={{ color: '#999', fontSize: '12px' }}>{v.timestamp_str}</div>
            </div>
            <Button
              type="text"
              size="small"
              icon={<DeleteOutlined />}
              danger
              onClick={(e) => {
                e.stopPropagation();
                handleDeleteVersion(v.blob_id);
              }}
            />
          </div>
        ))
      )}
    </div>
  );

  return (
    <div style={{ height: '100%', width: '100%' }}>
      {/* Version history header */}
      <div className="diff-editor-header">
        {/* Left: Dropdown for version select with delete */}
        <Dropdown
          popupRender={() => leftDropdownContent}
          trigger={['click']}
          disabled={isLoadingContent}
        >
          <Button size="small" icon={<HistoryOutlined />} loading={isLoadingVersions}>
            {leftLabel.length > 30 ? leftLabel.slice(0, 30) + '...' : leftLabel}
          </Button>
        </Dropdown>

        {/* Swap button - only show when in diff mode */}
        {isDiffMode && (
          <Button
            size="small"
            icon={<SwapOutlined />}
            onClick={handleVersionHistorySwap}
            disabled={isLoadingContent}
          >
            交换
          </Button>
        )}

        {/* Right select: <无> + version list */}
        <Select
          className="diff-select-right"
          value={rightBlobId}
          options={rightOptions}
          onChange={(val) => handleVersionHistoryChange('right', val)}
          loading={isLoadingVersions}
          disabled={isLoadingContent}
          placeholder="对比版本"
          popupMatchSelectWidth={false}
          style={{ minWidth: 120 }}
        />

        {/* Save button - only show in single mode */}
        {!isDiffMode && (
          <Button
            size="small"
            type="primary"
            icon={<SaveOutlined />}
            onClick={handleSaveVersionHistory}
            disabled={isLoadingContent}
          >
            保存
          </Button>
        )}
      </div>

      {/* Loading overlay */}
      {isLoadingContent && (
        <div className="diff-loading-overlay">
          <Spin />
        </div>
      )}

      {/* Render Editor or DiffEditor based on mode */}
      {isDiffMode ? (
        <DiffEditor
          key={`vh-diff-${leftBlobId}-${rightBlobId}`}
          height="calc(100% - 40px)"
          language={language}
          original={leftContent}
          modified={rightContent}
          onMount={handleDiffEditorMount}
          options={{
            readOnly: true,
            renderSideBySide: true,
            minimap: { enabled: false },
            scrollBeyondLastLine: false,
            fontFamily: 'Menlo, Monaco, Consolas, "SF Mono", "JetBrains Mono", "Courier New", monospace',
            fontSize: 14,
            lineNumbers: 'on',
            wordWrap: 'on',
            automaticLayout: true,
          }}
          theme="vs-light"
          loading={<Spin />}
        />
      ) : (
        <Editor
          key={`vh-single-${leftBlobId}`}
          height="calc(100% - 40px)"
          language={language}
          value={leftContent}
          onChange={handleVersionHistoryContentChange}
          theme="vs-light"
          options={{
            readOnly: false,
            fontFamily: 'Menlo, Monaco, Consolas, "SF Mono", "JetBrains Mono", "Courier New", monospace',
            fontSize: 14,
            lineNumbers: 'on',
            minimap: { enabled: false },
            wordWrap: 'on',
            automaticLayout: true,
            scrollBeyondLastLine: false,
            tabSize: 2,
          }}
          loading={<Spin />}
        />
      )}
    </div>
  );
}