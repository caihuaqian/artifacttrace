//! Diff Editor Tab Component
//!
//! Displays diff between two file versions with:
//! - Original/modified version selection
//! - Swap button
//! - Read-only diff editor

import { useEffect, useState, useCallback, useRef } from 'react';
import { DiffEditor } from '@monaco-editor/react';
import { Spin, Button, Select, message } from 'antd';
import { SwapOutlined } from '@ant-design/icons';
import { useEditorStore, getMonacoLanguage, FileType } from '../../store/editorStore';
import { fileVersionsList, fileVersionGet } from '../../services/api';
import type { FileVersion } from '../../services/api';
import type { DiffInfo } from '../../store/editorStore';
import './DiffEditor.css';

interface Props {
  fileId: string;
  filePath: string;
  fileName: string;
  fileType: FileType;
  diffInfo: DiffInfo;
  contents: Record<string, string>;
}

export default function DiffEditorTab({ fileId, filePath, fileName, fileType, diffInfo, contents }: Props) {
  //! Monaco ref for cleanup
  const monacoRef = useRef<any>(null);
  const diffEditorRef = useRef<any>(null);

  //! Diff state
  const [diffVersions, setDiffVersions] = useState<FileVersion[]>([]);
  const [isLoadingDiffVersions, setIsLoadingDiffVersions] = useState(false);
  const [isLoadingDiffContent, setIsLoadingDiffContent] = useState(false);
  const [originalRunId, setOriginalRunId] = useState(diffInfo.originalRunId);
  const [modifiedRunId, setModifiedRunId] = useState(diffInfo.modifiedRunId);

  //! Compute blob_ids from run_ids
  const originalBlobId = diffVersions.find(v => v.run_id === originalRunId)?.blob_id || '';
  const modifiedBlobId = diffVersions.find(v => v.run_id === modifiedRunId)?.blob_id || '';

  //! Get Monaco language
  const language = getMonacoLanguage(fileType, fileName);

  //! Sync local state with diffInfo when tab changes
  useEffect(() => {
    setOriginalRunId(diffInfo.originalRunId);
    setModifiedRunId(diffInfo.modifiedRunId);
  }, [diffInfo.originalRunId, diffInfo.modifiedRunId]);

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
  }, [originalBlobId, modifiedBlobId]);

  //! Load version list when diff tab opens
  useEffect(() => {
    const loadVersions = async () => {
      const taskId = useEditorStore.getState().currentTaskId;
      if (!taskId) return;

      setIsLoadingDiffVersions(true);
      try {
        const list = await fileVersionsList(taskId, filePath);
        setDiffVersions(list);
      } catch (e) {
        console.error('Failed to load versions:', e);
      } finally {
        setIsLoadingDiffVersions(false);
      }
    };
    loadVersions();
  }, [filePath]);

  //! Handle version change - load content and update store
  const handleVersionChange = useCallback(async (side: 'original' | 'modified', blobId: string) => {
    const taskId = useEditorStore.getState().currentTaskId;
    if (!taskId) return;

    setIsLoadingDiffContent(true);
    try {
      const result = await fileVersionGet(taskId, filePath, blobId);
      const version = diffVersions.find(v => v.blob_id === blobId);
      const label = version ? `${version.timestamp_str} - ${version.commit_message || '手动保存'}` : blobId;
      const runId = version?.run_id || '';

      //! Update store
      const storeContents = useEditorStore.getState().contents;
      const key = fileId + ':' + side;
      const newContents = { ...storeContents, [key]: result.content };

      //! Update diffInfo
      const storeTabs = useEditorStore.getState().tabs;
      const newTabs = storeTabs.map(t => {
        if (t.fileId === fileId && t.diffInfo) {
          return {
            ...t,
            diffInfo: {
              ...t.diffInfo,
              [side === 'original' ? 'originalRunId' : 'modifiedRunId']: runId,
              [side === 'original' ? 'originalLabel' : 'modifiedLabel']: label,
              [side === 'original' ? 'originalBlobId' : 'modifiedBlobId']: blobId,
            },
          };
        }
        return t;
      });

      useEditorStore.setState({
        contents: newContents,
        tabs: newTabs,
      });

      //! Update local state
      if (side === 'original') {
        setOriginalRunId(runId);
      } else {
        setModifiedRunId(runId);
      }
    } catch (e) {
      console.error('Failed to load version content:', e);
      message.error('加载版本内容失败');
    } finally {
      setIsLoadingDiffContent(false);
    }
  }, [fileId, filePath, diffVersions]);

  //! Swap diff tab function
  const handleSwap = useCallback(() => {
    useEditorStore.getState().swapDiffTab(fileId);
    const newInfo = useEditorStore.getState().tabs.find(t => t.fileId === fileId)?.diffInfo;
    if (newInfo) {
      setOriginalRunId(newInfo.modifiedRunId);
      setModifiedRunId(newInfo.originalRunId);
    }
  }, [fileId]);

  //! Handle diff editor mount
  const handleDiffTabMount = (editor: any, monaco: any) => {
    diffEditorRef.current = editor;
    monacoRef.current = monaco;

    //! Ensure both original and modified editors have consistent wordWrap
    //! Monaco DiffEditor sometimes has inconsistent wordWrap in side-by-side mode
    //! Need to apply wordWrap after Monaco fully initializes
    const applyWordWrap = () => {
      //! Use DiffEditor's updateOptions to set wordWrap for both sides
      editor.updateOptions({ wordWrap: 'on', diffWordWrap: 'on' });

      //! Also directly update each editor
      const originalEditor = editor.getOriginalEditor();
      const modifiedEditor = editor.getModifiedEditor();

      if (originalEditor) {
        originalEditor.updateOptions({ wordWrap: 'on' });
      }
      if (modifiedEditor) {
        modifiedEditor.updateOptions({ wordWrap: 'on' });
      }
    };

    //! Apply immediately
    applyWordWrap();

    //! Also apply after delays (Monaco may reset wordWrap during model init)
    setTimeout(applyWordWrap, 100);
    setTimeout(applyWordWrap, 300);
    setTimeout(applyWordWrap, 500);
  };

  //! Build select options
  const versionOptions = diffVersions.map(v => ({
    value: v.blob_id,
    label: `${v.timestamp_str} - ${v.commit_message || '手动保存'}`,
  }));

  //! Get diff contents
  const originalContent = contents[fileId + ':original'] || '';
  const modifiedContent = contents[fileId + ':modified'] || '';

  //! Re-apply wordWrap when content changes (version switch)
  useEffect(() => {
    if (diffEditorRef.current) {
      const applyWordWrap = () => {
        //! Use DiffEditor's updateOptions
        diffEditorRef.current.updateOptions({ wordWrap: 'on', diffWordWrap: 'on' });

        //! Also directly update each editor
        const originalEditor = diffEditorRef.current.getOriginalEditor();
        const modifiedEditor = diffEditorRef.current.getModifiedEditor();

        if (originalEditor) {
          originalEditor.updateOptions({ wordWrap: 'on' });
        }
        if (modifiedEditor) {
          modifiedEditor.updateOptions({ wordWrap: 'on' });
        }
      };

      applyWordWrap();
      setTimeout(applyWordWrap, 100);
      setTimeout(applyWordWrap, 300);
    }
  }, [originalContent, modifiedContent]);

  return (
    <div style={{ height: '100%', width: '100%' }}>
      {/* Diff header with Select dropdowns and swap button */}
      <div className="diff-editor-header">
        <Select
          className="diff-select-left"
          value={originalBlobId}
          options={versionOptions}
          onChange={(val) => {
            const version = diffVersions.find(v => v.blob_id === val);
            if (version) {
              setOriginalRunId(version.run_id);
              handleVersionChange('original', val);
            }
          }}
          loading={isLoadingDiffVersions}
          disabled={isLoadingDiffContent}
          placeholder="选择原始版本"
          popupMatchSelectWidth={false}
        />
        <Button
          size="small"
          icon={<SwapOutlined />}
          onClick={handleSwap}
          disabled={isLoadingDiffContent}
        >
          交换
        </Button>
        <Select
          className="diff-select-right"
          value={modifiedBlobId}
          options={versionOptions}
          onChange={(val) => {
            const version = diffVersions.find(v => v.blob_id === val);
            if (version) {
              setModifiedRunId(version.run_id);
              handleVersionChange('modified', val);
            }
          }}
          loading={isLoadingDiffVersions}
          disabled={isLoadingDiffContent}
          placeholder="选择修改版本"
          popupMatchSelectWidth={false}
        />
      </div>

      {/* Loading overlay */}
      {isLoadingDiffContent && (
        <div className="diff-loading-overlay">
          <Spin />
        </div>
      )}

      <DiffEditor
        key={`diff-tab-${originalBlobId}-${modifiedBlobId}`}
        height="calc(100% - 40px)"
        language={language}
        original={originalContent}
        modified={modifiedContent}
        onMount={handleDiffTabMount}
        options={{
          readOnly: true,
          renderSideBySide: true,
          minimap: { enabled: false },
          scrollBeyondLastLine: false,
          fontFamily: 'Menlo, Monaco, Consolas, "SF Mono", "JetBrains Mono", "Courier New", monospace',
          fontSize: 14,
          lineNumbers: 'on',
          wordWrap: 'on',
          //! Ensure original editor also wraps
          originalEditable: false,
          //! Diff-specific wordWrap option
          diffWordWrap: 'on',
          automaticLayout: true,
        }}
        theme="vs-light"
        loading={<Spin />}
      />
    </div>
  );
}