//! Tab Bar Component
//!
//! Tab bar for multi-file editing with switch, close, and context menu support

import { useState } from 'react';
import { Dropdown, Modal } from 'antd';
import type { MenuProps } from 'antd';
import { CloseOutlined, ReloadOutlined, SaveOutlined, FileOutlined } from '@ant-design/icons';
import { useEditorStore, type Tab } from '../../store/editorStore';
import './TabBar.css';

interface Props {
  onReload?: (fileId: string) => void;
  onSave?: (fileId: string) => Promise<void>;
  //! Callback when tab is closed (before close action)
  onTabClose?: (fileId: string) => void;
}

export default function TabBar({ onReload, onSave, onTabClose }: Props) {
  const { tabs, activeTabId, closeTab, closeAllTabs, closeOtherTabs, setActiveTab, clearExternalModification } = useEditorStore();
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
      label: '关闭',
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
      label: '关闭其他',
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
      label: '关闭所有',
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
      label: '保存',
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
      label: '重新加载',
      icon: <ReloadOutlined />,
      disabled: !contextMenuTab,
      onClick: () => {
        if (contextMenuTab && onReload) {
          onReload(contextMenuTab);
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
          clearExternalModification(fileId);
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

      <Modal
        title={
          confirmModal?.action === 'reload'
            ? '文件已被外部修改'
            : '确认关闭'
        }
        open={confirmModal?.visible}
        onOk={handleConfirmAction}
        onCancel={handleModalCancel}
        okText={
          confirmModal?.action === 'reload'
            ? '重新加载'
            : confirmModal?.action === 'close-all'
            ? '关闭所有'
            : '关闭'
        }
        cancelText="取消"
      >
        {confirmModal?.action === 'reload' && (
          <p>
            文件 <strong>{tabs.find(t => t.fileId === confirmModal?.fileId)?.fileName}</strong> 已被外部修改。
            是否重新加载并丢弃本地修改？
          </p>
        )}
        {confirmModal?.action !== 'reload' && (
          <p>
            {confirmModal?.action === 'close-all'
              ? '有未保存的文件，关闭将丢失修改。'
              : `文件 ${tabs.find(t => t.fileId === confirmModal?.fileId)?.fileName} 有未保存的修改，关闭将丢失修改。`}
          </p>
        )}
      </Modal>
    </>
  );
}