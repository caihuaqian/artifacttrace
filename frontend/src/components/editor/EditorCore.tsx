//! Editor Core Component
//!
//! Regular Monaco Editor for file editing with:
//! - Scroll position tracking and persistence
//! - Ctrl+S save shortcut
//! - Selection tracking
//! - Content change handling (using setValue, no remount on load)

import { useEffect, useRef, useCallback, useMemo } from 'react';
import Editor from '@monaco-editor/react';
import type { OnMount } from '@monaco-editor/react';
import { Spin } from 'antd';
import { useEditorStore, getMonacoLanguage, updateScrollCacheEntry, getScrollCacheEntry } from '../../store/editorStore';
import {
  registerEditorInstance,
  unregisterEditorInstance,
} from './editorScrollManager';

interface Props {
  onSave?: (fileId: string) => Promise<void>;
  onLoad?: (fileId: string) => Promise<void>;
  onSelectionChange?: (selection: {
    text: string;
    startLine: number;
    endLine: number;
    byteOffset: number;
    byteCount: number;
  } | null) => void;
}

export default function EditorCore({ onSave, onLoad, onSelectionChange }: Props) {
  const { tabs, activeTabId, contents, updateContent } = useEditorStore();
  const monacoRef = useRef<any>(null);
  const editorRef = useRef<any>(null);
  const onSaveRef = useRef(onSave);

  //! Get active tab
  const activeTab = tabs.find(t => t.fileId === activeTabId);

  //! Keep onSaveRef updated
  useEffect(() => {
    onSaveRef.current = onSave;
  }, [onSave]);

  //! Load content when tab opened but content not loaded
  //! Only load for regular file tabs (not terminal/backgroundTool/diff/versionHistory)
  useEffect(() => {
    if (activeTab && activeTab.loadedAt === 0 && onLoad) {
      // Skip loading for special tab types
      if (activeTab.isTerminalTab ||
          activeTab.isBackgroundToolTab ||
          activeTab.isDiffTab ||
          activeTab.isVersionHistoryTab ||
          activeTab.fileType === 'binary') {
        return;
      }
      onLoad(activeTab.fileId);
    }
  }, [activeTab, onLoad]);

  //! Get Monaco language
  const language = useMemo(() => {
    if (!activeTab) return 'plaintext';
    return getMonacoLanguage(activeTab.fileType, activeTab.fileName);
  }, [activeTab?.fileType, activeTab?.fileName]);

  //! Key for forcing remount ONLY when file changes (not when content loads)
  const editorKey = activeTabId || '';

  //! Handle editor mount
  const handleEditorMount: OnMount = (editor, monaco) => {
    monacoRef.current = monaco;
    editorRef.current = editor;

    //! Register editor instance
    if (activeTabId) {
      registerEditorInstance(activeTabId, editor);
      console.log('[EditorCore] Editor mounted for:', activeTabId);
    }

    //! Simple markdown tokenizer: only headers and code blocks
    //! Fix the bug where <3 breaks header highlighting
    if (language === 'markdown') {
      monaco.languages.setMonarchTokensProvider('markdown', {
        tokenizer: {
          root: [
            // Code block start: ```  (switch to codeblock state)
            [/^```/, { token: 'keyword', next: '@codeblock' }],
            // Headers: # ## ### #### ##### ###### at line start
            [/^(#{1,6})/, 'keyword'],
            // Everything else is normal text (no HTML detection)
            [/.*/, 'text'],
          ],
          codeblock: [
            // Code block end: ```
            [/^```/, { token: 'keyword', next: '@pop' }],
            // Code content
            [/.*/, 'variable'],
          ],
        },
      });
      console.log('[EditorCore] Simple markdown tokenizer registered');
    }

    //! Register Markdown header folding provider
    //! Monaco's default Markdown folding only supports code blocks (```)
    //! We need custom provider for header folding (# ## ### etc.)
    //! IMPORTANT: Headers inside code blocks should NOT be treated as Markdown headers
    const foldingModel = editor.getModel();
    if (foldingModel && language === 'markdown') {
      monaco.languages.registerFoldingRangeProvider('markdown', {
        provideFoldingRanges: (model: any) => {
          const ranges: any[] = [];
          const lines = model.getLineCount();

          //! First: Identify all code block ranges (```)
          //! We need this to exclude headers inside code blocks
          const codeBlockRanges: { start: number; end: number }[] = [];
          let codeLine = 1;
          while (codeLine <= lines) {
            const lineContent = model.getLineContent(codeLine);
            if (lineContent.startsWith('```')) {
              //! Find closing ```
              for (let j = codeLine + 1; j <= lines; j++) {
                const endLineContent = model.getLineContent(j);
                if (endLineContent.startsWith('```')) {
                  codeBlockRanges.push({ start: codeLine, end: j });
                  //! Add folding range for code block
                  ranges.push({
                    start: codeLine,
                    end: j,
                    kind: monaco.languages.FoldingRangeKind.Region,
                  });
                  //! Skip to after the closing ```
                  codeLine = j + 1;
                  break;
                }
              }
              //! If no closing found, move to next line
              if (codeLine === codeLine) codeLine++;
            } else {
              codeLine++;
            }
          }

          //! Helper: Check if a line is inside any code block
          const isInCodeBlock = (lineNumber: number): boolean => {
            for (const range of codeBlockRanges) {
              if (lineNumber >= range.start && lineNumber <= range.end) {
                return true;
              }
            }
            return false;
          };

          //! Find all headers and their levels (excluding those in code blocks)
          const headers: { line: number; level: number }[] = [];
          for (let i = 1; i <= lines; i++) {
            //! Skip lines inside code blocks
            if (isInCodeBlock(i)) continue;

            const lineContent = model.getLineContent(i);
            const headerMatch = lineContent.match(/^(#{1,6})\s/);
            if (headerMatch) {
              headers.push({ line: i, level: headerMatch[1].length });
            }
          }

          //! Build folding ranges: each header folds to next same-level or higher-level header
          for (let i = 0; i < headers.length; i++) {
            const current = headers[i];
            let endLine = lines;

            //! Find the end line (next header with same or higher level)
            for (let j = i + 1; j < headers.length; j++) {
              if (headers[j].level <= current.level) {
                endLine = headers[j].line - 1;
                break;
              }
            }

            //! Only add range if it spans more than one line
            if (endLine > current.line) {
              ranges.push({
                start: current.line,
                end: endLine,
                kind: monaco.languages.FoldingRangeKind.Region,
              });
            }
          }

          return ranges;
        },
      });
      console.log('[EditorCore] Markdown header folding provider registered (with code block exclusion)');
    }

    //! Track scroll position changes
    let lastScrollLine = 1;
    editor.onDidScrollChange(() => {
      const visibleRanges = editor.getVisibleRanges();
      if (visibleRanges && visibleRanges.length > 0) {
        lastScrollLine = visibleRanges[0].startLineNumber;
      }
    });

    //! Save scroll position when editor is disposed (tab switch or unmount)
    editor.onDidDispose(() => {
      console.log('[EditorCore] Editor disposed for:', activeTabId, 'lastScrollLine:', lastScrollLine);
      if (!activeTabId) return;

      const state = useEditorStore.getState();
      const taskId = state.currentTaskId;
      const tab = state.tabs.find(t => t.fileId === activeTabId);

      if (taskId && tab) {
        updateScrollCacheEntry(taskId, tab.filePath, lastScrollLine);
        console.log('[EditorCore] Dispose: Saved scroll position', lastScrollLine, 'for', tab.filePath);
      }

      unregisterEditorInstance(activeTabId);
      editorRef.current = null;
    });

    //! Register save shortcut (Ctrl+S / Cmd+S)
    editor.addCommand(monaco.KeyMod.CtrlCmd | monaco.KeyCode.KeyS, () => {
      //! Get latest state from store (not captured values)
      const state = useEditorStore.getState();
      const currentActiveTabId = state.activeTabId;
      const currentTask = state.currentTaskId;
      const currentTab = state.tabs.find(t => t.fileId === currentActiveTabId);

      //! Save scroll position before triggering save
      if (currentActiveTabId && currentTask && currentTab) {
        const visibleRanges = editor.getVisibleRanges();
        if (visibleRanges && visibleRanges.length > 0) {
          const firstVisibleLine = visibleRanges[0].startLineNumber;
          updateScrollCacheEntry(currentTask, currentTab.filePath, firstVisibleLine);
          console.log('[EditorCore] Scroll saved before save:', firstVisibleLine, 'for', currentTab.filePath);
        }
      }

      //! Call onSave
      if (currentActiveTabId && onSaveRef.current) {
        onSaveRef.current(currentActiveTabId);
      }
    });

    //! Listen for selection changes
    editor.onDidChangeCursorSelection(() => {
      if (!onSelectionChange) return;

      const selection = editor.getSelection();
      const model = editor.getModel();

      if (selection && model) {
        const text = model.getValueInRange(selection);

        if (text) {
          const startPosition = selection.getStartPosition();
          const startOffset = model.getOffsetAt(startPosition);
          const byteCount = new TextEncoder().encode(text).length;

          onSelectionChange({
            text,
            startLine: selection.startLineNumber,
            endLine: selection.endLineNumber,
            byteOffset: startOffset,
            byteCount,
          });
        } else {
          onSelectionChange(null);
        }
      } else {
        onSelectionChange(null);
      }
    });

    //! Restore scroll position from cache
    //! Use setScrollTop + getTopForLineNumber for precise positioning
    //! revealLine() may place line in middle of viewport, causing offset
    const state = useEditorStore.getState();
    const taskId = state.currentTaskId;
    const tab = state.tabs.find(t => t.fileId === activeTabId);

    if (taskId && tab) {
      const cachedPosition = getScrollCacheEntry(taskId, tab.filePath);
      if (cachedPosition && cachedPosition > 1) {
        const restoreScroll = () => {
          //! Get the scrollTop value for the target line and set it directly
          const scrollTop = editor.getTopForLineNumber(cachedPosition);
          editor.setScrollTop(scrollTop);
          console.log('[EditorCore] Restored scroll to top line', cachedPosition, 'scrollTop:', scrollTop, 'for', tab.filePath);
        };

        //! Try after model is ready
        setTimeout(restoreScroll, 50);
      }
    }
  };

  //! Update content when loaded (without remounting)
  useEffect(() => {
    if (!editorRef.current || !activeTabId || !activeTab) return;

    const content = contents[activeTab.fileId];
    if (content === undefined) return;

    const model = editorRef.current.getModel();
    if (!model) return;

    const currentContent = model.getValue();

    //! Only update if content is different (loaded from server)
    if (currentContent !== content && activeTab.loadedAt > 0) {
      //! Preserve cursor position
      const cursorPosition = editorRef.current.getPosition();

      model.setValue(content);

      //! Restore cursor if valid
      if (cursorPosition) {
        const lineCount = model.getLineCount();
        const safeLine = Math.min(cursorPosition.lineNumber, lineCount);
        const safeColumn = Math.min(cursorPosition.column, model.getLineMaxColumn(safeLine));
        editorRef.current.setPosition({ lineNumber: safeLine, column: safeColumn });
      }

      //! Restore scroll after content update
      const state = useEditorStore.getState();
      const taskId = state.currentTaskId;
      if (taskId) {
        const cachedPosition = getScrollCacheEntry(taskId, activeTab.filePath);
        if (cachedPosition && cachedPosition > 1) {
          //! Use setScrollTop + getTopForLineNumber for precise positioning
          const scrollTop = editorRef.current.getTopForLineNumber(cachedPosition);
          editorRef.current.setScrollTop(scrollTop);
          console.log('[EditorCore] Restored scroll after content update to top line', cachedPosition, 'scrollTop:', scrollTop);
        }
      }

      console.log('[EditorCore] Content updated via setValue for:', activeTab.fileId);
    }
  }, [activeTabId, activeTab, contents]);

  //! Handle content change
  const handleContentChange = useCallback((value: string | undefined) => {
    if (activeTabId && value !== undefined) {
      console.log('[EditorCore] handleContentChange:', activeTabId, 'content length:', value.length);
      updateContent(activeTabId, value);
    }
  }, [activeTabId, updateContent]);

  //! Empty state
  if (!activeTab) return null;

  //! Get initial content (may be empty string if not loaded yet)
  const content = contents[activeTab.fileId] || '';

  //! Render editor
  return (
    <div style={{ height: '100%', width: '100%' }}>
      <Editor
        height="100%"
        language={language}
        defaultValue={content}
        onChange={handleContentChange}
        onMount={handleEditorMount}
        theme="vs-light"
        key={editorKey}
        options={{
          fontFamily: 'Menlo, Monaco, Consolas, "SF Mono", "JetBrains Mono", "Courier New", monospace',
          fontSize: 14,
          lineNumbers: 'on',
          minimap: {
            enabled: true,
            side: 'right',
            showSlider: 'mouseover',
            renderCharacters: false,
            maxColumn: 80,
          },
          wordWrap: 'on',
          automaticLayout: true,
          scrollBeyondLastLine: false,
          readOnly: activeTab.isVersionView,
          tabSize: 2,
          renderWhitespace: 'selection',
          folding: true,
          showFoldingControls: 'always',    //! 折叠图标始终显示
          foldingStrategy: 'auto',           //! 自动识别折叠区域（支持 Markdown 标题）
          foldingHighlight: true,            //! 高亮折叠区域
          bracketPairColorization: { enabled: true },
          hover: { enabled: false },
        }}
        loading={<Spin />}
      />
    </div>
  );
}