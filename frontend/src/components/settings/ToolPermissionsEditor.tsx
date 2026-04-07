//! Tool Permissions Editor
//!
//! Edit agent tool permissions using Select component

import { useState, useEffect } from 'react';
import {
  Select,
  Tag,
  Divider,
  Spin,
} from 'antd';
import type { ToolPermissions } from '../../services/api';
import type { ToolInfo } from '../../services/api';
import { toolsList } from '../../services/api';

interface Props {
  permissions?: ToolPermissions;
  onChange: (mode: ToolPermissions['mode'], allowed: string[], denied: string[]) => Promise<void>;
}

export default function ToolPermissionsEditor({ permissions, onChange }: Props) {
  const [mode, setMode] = useState<ToolPermissions['mode']>(permissions?.mode || 'all');
  const [allowed, setAllowed] = useState<string[]>(permissions?.allowed || []);
  const [denied, setDenied] = useState<string[]>(permissions?.denied || []);
  const [allTools, setAllTools] = useState<ToolInfo[]>([]);
  const [loading, setLoading] = useState(true);

  // Sync state when permissions prop changes (e.g., switching agents)
  useEffect(() => {
    if (permissions) {
      setMode(permissions.mode || 'all');
      setAllowed(permissions.allowed || []);
      setDenied(permissions.denied || []);
    }
  }, [permissions]);

  // Fetch tools list on mount
  useEffect(() => {
    toolsList()
      .then((res) => {
        setAllTools(res.tools);
        setLoading(false);
      })
      .catch((err) => {
        console.error('Failed to load tools list:', err);
        setLoading(false);
      });
  }, []);

  // Handle mode change
  const handleModeChange = async (newMode: ToolPermissions['mode']) => {
    setMode(newMode);
    await onChange(newMode, allowed, denied);
  };

  // Handle allowed tools change (multi-select)
  const handleAllowedChange = async (newAllowed: string[]) => {
    setAllowed(newAllowed);
    await onChange(mode, newAllowed, denied);
  };

  // Handle denied tools change (multi-select)
  const handleDeniedChange = async (newDenied: string[]) => {
    setDenied(newDenied);
    await onChange(mode, allowed, newDenied);
  };

  // Build select options grouped by source
  const buildOptions = () => {
    const builtinTools = allTools.filter(t => t.source === 'builtin');
    const mcpTools = allTools.filter(t => t.source === 'mcp');

    const options: Array<{ label: string; options: Array<{ value: string; label: string }> }> = [];

    if (builtinTools.length > 0) {
      options.push({
        label: 'Built-in Tools',
        options: builtinTools.map(t => ({
          value: t.name,
          label: `${t.name} - ${t.description}`,
        })),
      });
    }

    if (mcpTools.length > 0) {
      options.push({
        label: 'MCP Tools',
        options: mcpTools.map(t => ({
          value: t.name,
          label: `${t.name} (${t.server}) - ${t.description}`,
        })),
      });
    }

    return options;
  };

  if (loading) {
    return <Spin size="small" />;
  }

  return (
    <div>
      <div style={{ marginBottom: '16px' }}>
        <label style={{ display: 'block', marginBottom: '8px' }}>Permission Mode</label>
        <Select
          value={mode}
          onChange={handleModeChange}
          style={{ width: '200px' }}
          options={[
            { value: 'all', label: 'All (全部允许)' },
            { value: 'whitelist', label: 'Whitelist (白名单)' },
            { value: 'blacklist', label: 'Blacklist (黑名单)' },
          ]}
        />
      </div>

      {mode === 'whitelist' && (
        <>
          <Divider plain style={{ margin: '12px 0' }}>
            Allowed Tools
          </Divider>
          <Select
            mode="multiple"
            value={allowed}
            onChange={handleAllowedChange}
            placeholder="Select allowed tools"
            style={{ width: '100%' }}
            options={buildOptions()}
            showSearch
            filterOption={(input, option) =>
              (option?.label ?? '').toLowerCase().includes(input.toLowerCase())
            }
            maxTagCount={10}
            maxTagPlaceholder={(omitted) => `+${omitted.length} tools`}
          />
          {allowed.length === 0 && (
            <Tag color="warning" style={{ marginTop: '8px' }}>No tools in whitelist</Tag>
          )}
        </>
      )}

      {mode === 'blacklist' && (
        <>
          <Divider plain style={{ margin: '12px 0' }}>
            Denied Tools
          </Divider>
          <Select
            mode="multiple"
            value={denied}
            onChange={handleDeniedChange}
            placeholder="Select denied tools"
            style={{ width: '100%' }}
            options={buildOptions()}
            showSearch
            filterOption={(input, option) =>
              (option?.label ?? '').toLowerCase().includes(input.toLowerCase())
            }
            maxTagCount={10}
            maxTagPlaceholder={(omitted) => `+${omitted.length} tools`}
            tagRender={(props) => {
              const { value, closable, onClose } = props;
              return (
                <Tag color="error" closable={closable} onClose={onClose} style={{ marginRight: 3 }}>
                  {value}
                </Tag>
              );
            }}
          />
          {denied.length === 0 && (
            <Tag color="success" style={{ marginTop: '8px' }}>No tools denied</Tag>
          )}
        </>
      )}

      {mode === 'all' && (
        <div style={{ color: '#666', marginTop: '8px' }}>
          All tools are allowed. Use blacklist mode to deny specific tools.
        </div>
      )}
    </div>
  );
}