//! Tab Bar Component
//!
//! Tab bar for multi-file editing with switch, close, and context menu support

import { useState } from 'react';
import { useTranslation } from 'react-i18next';
import { Dropdown, Modal, message } from 'antd';
import type { MenuProps } from 'antd';
import { CloseOutlined, ReloadOutlined, SaveOutlined, FileOutlined, PlusOutlined, LeftOutlined } from '@ant-design/icons';
import { useEditorStore, type Tab } from '../../store/editorStore';
import { useInjectionPlanStore } from '../../store/injectionPlanStore';
import './TabBar.css';

interface Props {
  onReload?: (fileId: string) => void;
  onSave?: (fileId: string) => Promise<void>;
  //! Callback when tab is closed (before close action)
  onTabClose?: (fileId: string) => void;
  //! Callback when editor is collapsed
  onCollapse?: () => void;
}

export default function TabBar({ onReload, onSave, onTabClose, onCollapse }: Props) {
  const { t } = useTranslation();
  const { tabs, activeTabId, closeTab, closeAllTabs, closeOtherTabs, setActiveTab, clearExternallyModified, contents } = useEditorStore();
  const injectionPlan = useInjectionPlanStore((state) => state.plan);
  const addManualFile = useInjectionPlanStore((state) => state.addManualFile);
  const [contextMenuTab, setContextMenuTab] = useState<string | null>(null);
  const [confirmModal, setConfirmModal] = useState<{
    visible: boolean;
    fileId: string;
    action: 'close' | 'close-others' | 'close-all' | 'reload';
  } | null>(null);

  //! Get file type icon
  const getFileIcon = () => {
    // All file types use FileOutlined, could be customized later
    return <FileOutlined style={{ marginRight: '6px' }} />;
  };

  //! Handle tab click
  const handleTabClick = (tab: Tab) => {
    if (tab.isExternallyModified) {
      // Show reload prompt for externally modified files
      setConfirmModal({
        visible: true,
        fileId: tab.fileId,
        action: 'reload',
      });
    } else {
      setActiveTab(tab.fileId);
    }
  };

  //! Handle close click
  const handleCloseClick = (tab: Tab, e: React.MouseEvent) => {
    e.stopPropagation();
    if (tab.isUnsaved) {
      // Show confirmation for unsaved files
      setConfirmModal({
        visible: true,
        fileId: tab.fileId,
        action: 'close',
      });
    } else {
      onTabClose?.(tab.fileId);
      closeTab(tab.fileId);
    }
  };

  //! Handle context menu
  const handleContextMenu = (e: React.MouseEvent, tab: Tab) => {
    e.preventDefault();
    setContextMenuTab(tab.fileId);
  };

  //! Context menu items
  const getContextMenuItems: MenuProps['items'] = [
    {
      key: 'close',
      label: t('editor.contextMenuClose'),
      icon: <CloseOutlined />,
      onClick: () => {
        if (contextMenuTab) {
          const tab = tabs.find(t => t.fileId === contextMenuTab);
          if (tab?.isUnsaved) {
            setConfirmModal({ visible: true, fileId: contextMenuTab, action: 'close' });
          } else {
            onTabClose?.(contextMenuTab);
            closeTab(contextMenuTab);
          }
        }
      },
    },
    {
      key: 'close-others',
      label: t('editor.contextMenuCloseOthers'),
      onClick: () => {
        if (contextMenuTab) {
          const unsavedOthers = tabs.filter(t => t.fileId !== contextMenuTab && t.isUnsaved);
          if (unsavedOthers.length > 0) {
            setConfirmModal({ visible: true, fileId: contextMenuTab, action: 'close-others' });
          } else {
            closeOtherTabs(contextMenuTab);
          }
        }
      },
    },
    {
      key: 'close-all',
      label: t('editor.contextMenuCloseAll'),
      onClick: () => {
        const hasUnsaved = tabs.some(t => t.isUnsaved);
        if (hasUnsaved) {
          setConfirmModal({ visible: true, fileId: '', action: 'close-all' });
        } else {
          closeAllTabs();
        }
      },
    },
    { type: 'divider' },
    {
      key: 'save',
      label: t('editor.contextMenuSave'),
      icon: <SaveOutlined />,
      disabled: !contextMenuTab || !tabs.find(t => t.fileId === contextMenuTab)?.isUnsaved,
      onClick: async () => {
        if (contextMenuTab && onSave) {
          await onSave(contextMenuTab);
        }
      },
    },
    {
      key: 'reload',
      label: t('editor.contextMenuReload'),
      icon: <ReloadOutlined />,
      disabled: !contextMenuTab,
      onClick: () => {
        if (contextMenuTab && onReload) {
          onReload(contextMenuTab);
        }
      },
    },
    { type: 'divider' },
    {
      key: 'add-to-injection',
      label: t('editor.addToInjectionContext'),
      icon: <PlusOutlined />,
      disabled: !contextMenuTab || !injectionPlan,
      onClick: () => {
        if (contextMenuTab) {
          const tab = tabs.find(t => t.fileId === contextMenuTab);
          if (tab) {
            // Add file to injection plan with estimated tokens (rough estimate: 1 token per 4 chars)
            const content = contents[contextMenuTab] || '';
            const estimatedTokens = Math.ceil(content.length / 4) || 100;
            addManualFile(tab.filePath, estimatedTokens);
            message.success(t('editor.addedToInjectionContext', { name: tab.fileName }));
          }
        }
      },
    },
  ];

  //! Handle confirm modal action
  const handleConfirmAction = async () => {
    if (!confirmModal) return;

    const { fileId, action } = confirmModal;

    switch (action) {
      case 'close':
        onTabClose?.(fileId);
        closeTab(fileId);
        break;
      case 'close-others':
        // closeOtherTabs keeps only the specified tab active
        // No need to call onTabClose since active tab stays the same
        closeOtherTabs(fileId);
        break;
      case 'close-all':
        // All tabs closed, notify with null
        onTabClose?.('');
        closeAllTabs();
        break;
      case 'reload':
        if (onReload) {
          clearExternallyModified(fileId);
          onReload(fileId);
        }
        setActiveTab(fileId);
        break;
    }

    setConfirmModal(null);
  };

  //! Handle modal cancel
  const handleModalCancel = () => {
    setConfirmModal(null);
  };

  if (tabs.length === 0) {
    return null;
  }

  return (
    <>
      <div className="tab-bar">
        <div className="tab-bar-tabs" style={{ display: 'flex', flex: '1 1 auto', minWidth: 0, overflow: 'hidden' }}>
          {tabs.map((tab) => (
            <Dropdown
              key={tab.fileId}
              menu={{ items: getContextMenuItems }}
              trigger={['contextMenu']}
            >
              <div
                className={`tab-item ${tab.fileId === activeTabId ? 'active' : ''} ${tab.isUnsaved ? 'unsaved' : ''} ${tab.isExternallyModified ? 'modified' : ''}`}
                onClick={() => handleTabClick(tab)}
                onContextMenu={(e) => handleContextMenu(e, tab)}
              >
                {getFileIcon()}
                <span className="tab-title">{tab.fileName}</span>
                {tab.isUnsaved && <span className="unsaved-dot">●</span>}
                {tab.isExternallyModified && <span className="modified-icon">⚠</span>}
                <CloseOutlined
                  className="tab-close"
                  onClick={(e) => handleCloseClick(tab, e)}
                />
              </div>
            </Dropdown>
          ))}
        </div>
        {/* Collapse button - fixed on right */}
        {onCollapse && (
          <button
            onClick={onCollapse}
            title="收起编辑器"
            style={{
              width: '20px',
              height: '20px',
              padding: 0,
              border: '1px solid var(--separator)',
              background: 'var(--fill-secondary)',
              cursor: 'pointer',
              color: 'var(--text-tertiary)',
              borderRadius: '3px',
              display: 'flex',
              alignItems: 'center',
              justifyContent: 'center',
              marginLeft: '8px',
              marginRight: '8px',
              flexShrink: 0,
              alignSelf: 'center',
            }}
          >
            <LeftOutlined style={{ fontSize: '10px' }} />
          </button>
        )}
      </div>

      <Modal
        title={
          confirmModal?.action === 'reload'
            ? t('editor.confirmReloadTitle')
            : t('editor.confirmCloseTitle')
        }
        open={confirmModal?.visible}
        onOk={handleConfirmAction}
        onCancel={handleModalCancel}
        okText={
          confirmModal?.action === 'reload'
            ? t('editor.contextMenuReload')
            : confirmModal?.action === 'close-all'
            ? t('editor.contextMenuCloseAll')
            : t('editor.contextMenuClose')
        }
        cancelText={t('common.cancel')}
      >
        {confirmModal?.action === 'reload' && (
          <p>
            {t('editor.confirmReloadMsg', { name: tabs.find(t => t.fileId === confirmModal?.fileId)?.fileName })}
          </p>
        )}
        {confirmModal?.action !== 'reload' && (
          <p>
            {confirmModal?.action === 'close-all'
              ? t('editor.confirmCloseAllMsg')
              : t('editor.confirmCloseOneMsg', { name: tabs.find(t => t.fileId === confirmModal?.fileId)?.fileName })}
          </p>
        )}
      </Modal>
    </>
  );
}