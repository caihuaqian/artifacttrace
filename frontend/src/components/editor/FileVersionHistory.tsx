//! File Version History Modal
//!
//! Browse file history versions (read-only, doesn't modify disk)

import { Modal, List, Button, Spin, Empty } from 'antd';
import { EyeOutlined } from '@ant-design/icons';
import { useQuery } from '@tanstack/react-query';
import { useTranslation } from 'react-i18next';
import { fileVersionsList, fileVersionGet } from '../../services/api';

interface Props {
  taskId: string;
  filePath: string;
  visible: boolean;
  onClose: () => void;
  onViewVersion: (runId: string, content: string, userMessage?: string) => void;
}

//! 格式化毫秒时间戳为本地时间字符串
function formatLocalTime(timestampMs: number): string {
  const date = new Date(timestampMs);
  return date.toLocaleString('zh-CN', {
    year: 'numeric',
    month: '2-digit',
    day: '2-digit',
    hour: '2-digit',
    minute: '2-digit',
    second: '2-digit',
    hour12: false,
  });
}

export default function FileVersionHistory({
  taskId,
  filePath,
  visible,
  onClose,
  onViewVersion,
}: Props) {
  const { t } = useTranslation();

  // Fetch version history
  const { data: versions, isLoading } = useQuery({
    queryKey: ['fileVersions', taskId, filePath],
    queryFn: () => fileVersionsList(taskId, filePath),
    enabled: visible,
  });

  // Handle view button click
  const handleView = async (blobId: string, userMessage?: string) => {
    try {
      const version = await fileVersionGet(taskId, filePath, blobId);
      onViewVersion(blobId, version.content, userMessage);
      onClose();
    } catch (e) {
      console.error('Failed to get version:', e);
    }
  };

  return (
    <Modal
      title={t('versionHistory.title', { path: filePath })}
      open={visible}
      onCancel={onClose}
      footer={null}
      width={600}
    >
      {isLoading ? (
        <div style={{ textAlign: 'center', padding: '40px' }}>
          <Spin />
        </div>
      ) : !versions || versions.length === 0 ? (
        <Empty description={t('versionHistory.noVersions')} />
      ) : (
        <List
          dataSource={versions}
          renderItem={(v) => (
            <List.Item
              actions={[
                <Button
                  size="small"
                  icon={<EyeOutlined />}
                  onClick={() => handleView(v.blob_id, v.commit_message)}
                >
                  {t('versionHistory.view')}
                </Button>,
              ]}
            >
              <List.Item.Meta
                title={v.commit_message || v.run_id.slice(0, 20)}
                description={`${formatLocalTime(v.timestamp_ms)} (${v.run_id.slice(0, 10)}...)`}
              />
            </List.Item>
          )}
        />
      )}
    </Modal>
  );
}