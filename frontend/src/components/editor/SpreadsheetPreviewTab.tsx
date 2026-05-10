//! Spreadsheet Preview Tab Component
//!
//! Preview spreadsheet files: xls, xlsx, csv
//! Uses SheetJS (xlsx) library to parse and render as HTML table

import { useState, useEffect } from 'react';
import { useTranslation } from 'react-i18next';
import { Spin } from 'antd';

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

export default function SpreadsheetPreviewTab({ fileId: _fileId, filePath, fileName, taskId }: Props) {
  const { t } = useTranslation();
  const [isLoading, setIsLoading] = useState(true);
  const [error, setError] = useState<string | null>(null);
  const [sheets, setSheets] = useState<{ name: string; data: unknown[][] }[]>([]);
  const [activeSheet, setActiveSheet] = useState(0);

  //! Construct file URL
  const fileUrl = `/api/files/${taskId}/${filePath}`;

  //! Load and parse spreadsheet
  useEffect(() => {
    const loadSpreadsheet = async () => {
      setIsLoading(true);
      setError(null);

      try {
        // Fetch the file as ArrayBuffer
        const response = await fetch(fileUrl);
        if (!response.ok) {
          throw new Error(`Failed to fetch: ${response.statusText}`);
        }

        const arrayBuffer = await response.arrayBuffer();
        const data = new Uint8Array(arrayBuffer);

        // Parse with SheetJS
        // eslint-disable-next-line @typescript-eslint/no-require-imports
        const XLSX = await import('xlsx');
        const workbook = XLSX.read(data, { type: 'array' });

        // Convert each sheet to array of arrays
        const sheetData = workbook.SheetNames.map(name => {
          const sheet = workbook.Sheets[name];
          const json = XLSX.utils.sheet_to_json(sheet, { header: 1, defval: '' });
          return { name, data: json as unknown[][] };
        });

        setSheets(sheetData);
        setActiveSheet(0);
        setIsLoading(false);
      } catch (e) {
        console.error('Failed to load spreadsheet:', e);
        setError(t('preview.spreadsheetLoadFailed') || 'Failed to load spreadsheet');
        setIsLoading(false);
      }
    };

    loadSpreadsheet();
  }, [fileUrl, t]);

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
        <a
          href={fileUrl}
          target="_blank"
          rel="noopener noreferrer"
          style={{ color: '#1890ff' }}
        >
          {t('preview.downloadFile') || 'Download file'}
        </a>
      </div>
    );
  }

  //! Loading state
  if (isLoading) {
    return (
      <div style={{
        display: 'flex',
        justifyContent: 'center',
        alignItems: 'center',
        height: '100%',
      }}>
        <Spin size="large" tip={t('preview.loading') || 'Loading...'} />
      </div>
    );
  }

  //! Empty state
  if (sheets.length === 0) {
    return (
      <div style={{
        display: 'flex',
        justifyContent: 'center',
        alignItems: 'center',
        height: '100%',
        color: '#999',
      }}>
        <p>{t('preview.emptySpreadsheet') || 'Empty spreadsheet'}</p>
      </div>
    );
  }

  //! Current sheet data
  const currentSheet = sheets[activeSheet];
  const rows = currentSheet.data;
  const maxRows = Math.min(rows.length, 1000); // Limit rows for performance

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
          {fileName}
        </span>

        {/* Sheet tabs */}
        {sheets.length > 1 && (
          <div style={{
            display: 'flex',
            gap: 4,
            marginLeft: 16,
          }}>
            {sheets.map((sheet, index) => (
              <button
                key={sheet.name}
                onClick={() => setActiveSheet(index)}
                style={{
                  padding: '4px 12px',
                  border: index === activeSheet ? '1px solid #1890ff' : '1px solid #d9d9d9',
                  borderRadius: 4,
                  background: index === activeSheet ? '#e6f7ff' : '#fff',
                  color: index === activeSheet ? '#1890ff' : '#666',
                  cursor: 'pointer',
                  fontSize: 12,
                }}
              >
                {sheet.name}
              </button>
            ))}
          </div>
        )}

        <a
          href={fileUrl}
          target="_blank"
          rel="noopener noreferrer"
          style={{
            marginLeft: 'auto',
            fontSize: 13,
            color: '#1890ff',
          }}
        >
          {t('preview.downloadFile') || 'Download file'}
        </a>
      </div>

      {/* Sheet info */}
      <div style={{
        padding: '8px 16px',
        fontSize: 12,
        color: '#999',
        borderBottom: '1px solid #e8e8e8',
        background: '#fff',
      }}>
        {t('preview.rowsCount') || 'Rows'}: {rows.length} | {t('preview.columnsCount') || 'Columns'}: {rows[0]?.length || 0}
        {rows.length > maxRows && (
          <span style={{ color: '#ff4d4f', marginLeft: 8 }}>
            ({t('preview.truncated') || 'Showing first'} {maxRows})
          </span>
        )}
      </div>

      {/* Table container */}
      <div style={{
        flex: 1,
        overflow: 'auto',
        background: '#fff',
      }}>
        <table style={{
          borderCollapse: 'collapse',
          width: '100%',
          fontSize: 13,
        }}>
          <thead>
            {rows[0] && (
              <tr>
                {(rows[0] as unknown[]).map((cell, colIndex) => (
                  <th
                    key={colIndex}
                    style={{
                      border: '1px solid #d9d9d9',
                      padding: '8px 12px',
                      background: '#fafafa',
                      fontWeight: 500,
                      textAlign: 'left',
                      minWidth: 80,
                    }}
                  >
                    {cell?.toString() || ''}
                  </th>
                ))}
              </tr>
            )}
          </thead>
          <tbody>
            {rows.slice(1, maxRows).map((row, rowIndex) => (
              <tr key={rowIndex}>
                {(row as unknown[]).map((cell, colIndex) => (
                  <td
                    key={colIndex}
                    style={{
                      border: '1px solid #e8e8e8',
                      padding: '6px 12px',
                      textAlign: typeof cell === 'number' ? 'right' : 'left',
                    }}
                  >
                    {cell?.toString() || ''}
                  </td>
                ))}
              </tr>
            ))}
          </tbody>
        </table>
      </div>
    </div>
  );
}