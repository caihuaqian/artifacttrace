//! Model Selector Button - reusable dropdown button for selecting model
//!
//! Used in AgentStatusBar, AgentListItem, and other places where model selection is needed.

import { useState, useRef, useEffect } from 'react';
import { useTranslation } from 'react-i18next';
import { ChevronDown, Check, Search } from './Icons';
import { agentsUpdate } from '../services/agentApi';
import type { Agent, ModelProvider } from '../types/settings';

// Global state to track currently open menu (to ensure only one is open at a time)
let currentOpenMenuId: string | null = null;
const openMenuCallbacks: Map<string, (isOpen: boolean) => void> = new Map();

function registerMenuCallback(menuId: string, callback: (isOpen: boolean) => void) {
  openMenuCallbacks.set(menuId, callback);
}

function unregisterMenuCallback(menuId: string) {
  openMenuCallbacks.delete(menuId);
}

function closeOtherMenus(currentMenuId: string) {
  if (currentOpenMenuId && currentOpenMenuId !== currentMenuId) {
    const callback = openMenuCallbacks.get(currentOpenMenuId);
    if (callback) {
      callback(false);
    }
  }
  currentOpenMenuId = currentMenuId;
}

function closeCurrentMenu() {
  currentOpenMenuId = null;
}

interface ModelSelectorButtonProps {
  /// Agent to update
  agent: Agent;
  /// All model providers from settings
  modelProviders: Record<string, ModelProvider>;
  /// Global default model
  globalDefaultModel?: string;
  /// Callback when model updated
  onModelUpdated?: (agent: Agent) => void;
  /// Button size
  size?: number;
}

/// Flatten model providers to a list of "provider/model-id" strings
function flattenModels(modelProviders: Record<string, ModelProvider>): { key: string; provider: string; modelId: string; modelName: string }[] {
  const models: { key: string; provider: string; modelId: string; modelName: string }[] = [];
  for (const [providerName, provider] of Object.entries(modelProviders)) {
    for (const model of provider.models) {
      models.push({
        key: `${providerName}/${model.id}`,
        provider: providerName,
        modelId: model.id,
        modelName: model.name || model.id,
      });
    }
  }
  return models;
}

export function ModelSelectorButton({
  agent,
  modelProviders,
  globalDefaultModel,
  onModelUpdated,
  size = 10,
}: ModelSelectorButtonProps) {
  const { t } = useTranslation();
  const [menuOpen, setMenuOpen] = useState(false);
  const [menuPosition, setMenuPosition] = useState({ x: 0, y: 0 });
  const [loading, setLoading] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [searchQuery, setSearchQuery] = useState('');
  const buttonRef = useRef<HTMLButtonElement>(null);
  const menuRef = useRef<HTMLDivElement>(null);
  const searchInputRef = useRef<HTMLInputElement>(null);
  const menuId = useRef<string>(`model-menu-${agent.id}-${Math.random().toString(36).slice(2)}`);

  const availableModels = flattenModels(modelProviders);
  const currentModel = agent.defaultModel || globalDefaultModel || '';

  // Register menu callback for global coordination
  useEffect(() => {
    registerMenuCallback(menuId.current, (isOpen: boolean) => {
      setMenuOpen(isOpen);
    });
    return () => {
      unregisterMenuCallback(menuId.current);
    };
  }, []);

  // Controlled setMenuOpen that coordinates with other menus
  function setOpen(isOpen: boolean) {
    if (isOpen) {
      closeOtherMenus(menuId.current);
    } else {
      closeCurrentMenu();
    }
    setMenuOpen(isOpen);
  }

  // Filter models by search query
  const filteredModels = availableModels.filter(model => {
    const query = searchQuery.toLowerCase();
    return (
      model.provider.toLowerCase().includes(query) ||
      model.modelId.toLowerCase().includes(query) ||
      model.modelName.toLowerCase().includes(query)
    );
  });

  // Close menu when clicking outside
  useEffect(() => {
    if (!menuOpen) return;

    function handleClickOutside(e: MouseEvent) {
      const target = e.target as HTMLElement;
      if (buttonRef.current && !buttonRef.current.contains(target) && menuRef.current && !menuRef.current.contains(target)) {
        setOpen(false);
      }
    }

    document.addEventListener('click', handleClickOutside);
    return () => document.removeEventListener('click', handleClickOutside);
  }, [menuOpen]);

  // Handle model selection
  async function handleSelectModel(modelKey: string) {
    setLoading(true);
    setError(null);

    try {
      const result = await agentsUpdate({
        agent_id: agent.id,
        default_model: modelKey,
      });

      if (result.agent) {
        onModelUpdated?.(result.agent);
        setOpen(false);
      }
    } catch (e) {
      const errMsg = e instanceof Error ? e.message : 'Failed to update model';
      setError(errMsg);
    } finally {
      setLoading(false);
    }
  }

  // Handle "use global default" option
  async function handleUseGlobalDefault() {
    setLoading(true);
    setError(null);

    try {
      const result = await agentsUpdate({
        agent_id: agent.id,
        default_model: '',  // Clear agent's default model
      });

      if (result.agent) {
        onModelUpdated?.(result.agent);
        setOpen(false);
      }
    } catch (e) {
      const errMsg = e instanceof Error ? e.message : 'Failed to update model';
      setError(errMsg);
    } finally {
      setLoading(false);
    }
  }

  function toggleMenu(e: React.MouseEvent<HTMLButtonElement>) {
    e.stopPropagation();
    const button = e.currentTarget;
    const rect = button.getBoundingClientRect();

    const menuWidth = 200;
    const menuHeight = 300;

    let x = rect.left;
    let y = rect.bottom + 4;

    if (x + menuWidth > window.innerWidth) {
      x = window.innerWidth - menuWidth - 8;
    }
    if (y + menuHeight > window.innerHeight) {
      y = rect.top - menuHeight - 4;
    }
    if (x < 8) {
      x = 8;
    }

    setOpen(!menuOpen);
    setMenuPosition({ x, y });
  }

  // Don't render if no model providers
  if (!modelProviders || Object.keys(modelProviders).length === 0) {
    return null;
  }

  return (
    <>
      <button
        ref={buttonRef}
        onClick={toggleMenu}
        title={t('agentModel.selectModel')}
        className="focus-ring"
        style={{
          padding: '1px 4px',
          border: menuOpen ? '1px solid var(--system-blue)' : '1px solid var(--separator)',
          background: menuOpen ? 'rgba(0, 122, 255, 0.1)' : 'transparent',
          cursor: loading ? 'wait' : 'pointer',
          color: menuOpen ? 'var(--system-blue)' : 'var(--text-tertiary)',
          fontSize: 'var(--text-caption2)',
          borderRadius: 'var(--radius-sm)',
          display: 'flex',
          alignItems: 'center',
          flexShrink: 0,
        }}
      >
        <ChevronDown size={size} />
      </button>

      {menuOpen && (
        <div
          ref={menuRef}
          style={{
            position: 'fixed',
            left: menuPosition.x,
            top: menuPosition.y,
            minWidth: 200,
            maxWidth: 300,
            background: 'var(--bg)',
            border: '1px solid var(--separator)',
            borderRadius: 'var(--radius-md)',
            boxShadow: 'var(--shadow-dropdown)',
            padding: 'var(--space-1)',
            zIndex: 1000,
          }}
        >
          {/* Header */}
          <div style={{
            padding: 'var(--space-1) var(--space-2)',
            fontSize: 'var(--text-caption2)',
            color: 'var(--text-tertiary)',
            borderBottom: '1px solid var(--separator)',
          }}>
            为 @{agent.name} 选择模型
          </div>

          {/* Current model display */}
          <div style={{
            padding: 'var(--space-1) var(--space-2)',
            fontSize: 'var(--text-caption1)',
            color: 'var(--text-secondary)',
          }}>
            {t('agentModel.current')}: {currentModel || t('agentModel.useGlobalDefault')}
          </div>

          {/* Search input */}
          <div style={{
            padding: 'var(--space-1) var(--space-2)',
            borderBottom: '1px solid var(--separator)',
          }}>
            <div style={{
              display: 'flex',
              alignItems: 'center',
              gap: 'var(--space-1)',
              background: 'var(--bg-secondary)',
              borderRadius: 'var(--radius-sm)',
              padding: '2px var(--space-1)',
            }}>
              <Search size={14} style={{ color: 'var(--text-tertiary)' }} />
              <input
                ref={searchInputRef}
                type="text"
                value={searchQuery}
                onChange={(e) => setSearchQuery(e.target.value)}
                placeholder={t('agentModel.searchPlaceholder')}
                className="focus-ring"
                style={{
                  border: 'none',
                  background: 'transparent',
                  outline: 'none',
                  fontSize: 'var(--text-caption1)',
                  color: 'var(--text-primary)',
                  width: '100%',
                }}
              />
            </div>
          </div>

          {/* Error display */}
          {error && (
            <div style={{
              padding: 'var(--space-1) var(--space-2)',
              fontSize: 'var(--text-caption2)',
              color: 'var(--system-red)',
              background: 'rgba(255, 77, 79, 0.1)',
              borderRadius: 'var(--radius-sm)',
            }}>
              {error}
            </div>
          )}

          {/* Model list */}
          <div style={{
            maxHeight: 250,
            overflowY: 'auto',
          }}>
            {/* Use global default option */}
            <button
              onClick={handleUseGlobalDefault}
              disabled={loading}
              className="focus-ring"
              style={{
                display: 'flex',
                alignItems: 'center',
                justifyContent: 'space-between',
                width: '100%',
                padding: 'var(--space-1) var(--space-2)',
                border: 'none',
                background: !currentModel ? 'rgba(0, 122, 255, 0.1)' : 'transparent',
                cursor: loading ? 'wait' : 'pointer',
                fontSize: 'var(--text-caption1)',
                color: 'var(--text-primary)',
                borderRadius: 'var(--radius-sm)',
              }}
            >
              <span>{t('agentModel.useGlobalDefault')}</span>
              {!currentModel && <Check size={14} />}
            </button>

            {/* Divider */}
            <div style={{
              height: 1,
              background: 'var(--separator)',
              margin: 'var(--space-1) 0',
            }} />

            {/* Filtered models */}
            {filteredModels.length === 0 && searchQuery && (
              <div style={{
                padding: 'var(--space-2)',
                fontSize: 'var(--text-caption2)',
                color: 'var(--text-tertiary)',
                textAlign: 'center',
              }}>
                {t('agentModel.noModelsFound')}
              </div>
            )}

            {filteredModels.map((model) => (
              <button
                key={model.key}
                onClick={() => handleSelectModel(model.key)}
                disabled={loading}
                className="focus-ring"
                style={{
                  display: 'flex',
                  alignItems: 'center',
                  justifyContent: 'space-between',
                  width: '100%',
                  padding: 'var(--space-1) var(--space-2)',
                  border: 'none',
                  background: currentModel === model.key ? 'rgba(0, 122, 255, 0.1)' : 'transparent',
                  cursor: loading ? 'wait' : 'pointer',
                  fontSize: 'var(--text-caption1)',
                  color: 'var(--text-primary)',
                  borderRadius: 'var(--radius-sm)',
                }}
              >
                <span style={{ display: 'flex', alignItems: 'center', gap: 'var(--space-1)' }}>
                  <span style={{
                    fontSize: 'var(--text-caption2)',
                    color: 'var(--text-tertiary)',
                    padding: '1px 4px',
                    background: 'var(--bg-secondary)',
                    borderRadius: 'var(--radius-sm)',
                  }}>
                    {model.provider}
                  </span>
                  <span>{model.modelName}</span>
                </span>
                {currentModel === model.key && <Check size={14} />}
              </button>
            ))}
          </div>
        </div>
      )}
    </>
  );
}