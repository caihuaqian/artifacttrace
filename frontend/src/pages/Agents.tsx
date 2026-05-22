//! Agents page

import { useEffect, useState } from 'react';
import { useLocation } from 'react-router-dom';
import { useTranslation } from 'react-i18next';
import { agentsList, agentsCreate } from '../services/api';
import type { Agent } from '../services/api';
import { toAgentInfo, type AgentInfo } from '../services/agentApi';
import { connectWs } from '../services/ws';
import { User, Plus, RefreshCw, Loader2, X } from '../components/Icons';
import { AgentListItem } from '../components/AgentListItem';
import { AgentChatPanel } from '../components/AgentChatPanel';

export default function AgentsPage() {
  const { t } = useTranslation();
  const [agents, setAgents] = useState<Agent[]>([]);
  const [loading, setLoading] = useState(true);
  const [connecting, setConnecting] = useState(true);
  const [error, setError] = useState<string | null>(null);
  const [selectedAgent, setSelectedAgent] = useState<AgentInfo | null>(null);
  const [showCreateModal, setShowCreateModal] = useState(false);
  const [createName, setCreateName] = useState('');
  const [createDescription, setCreateDescription] = useState('');
  const [creating, setCreating] = useState(false);
  const location = useLocation();

  // Get agentId from URL hash
  const getAgentIdFromHash = () => {
    const hash = location.hash.slice(1); // Remove #
    if (!hash) return null;
    return decodeURIComponent(hash);
  };

  useEffect(() => {
    initWs();
  }, []);

  // Handle URL hash changes
  useEffect(() => {
    const agentId = getAgentIdFromHash();
    if (agentId && agents.length > 0) {
      const agent = agents.find(a => a.id === agentId);
      if (agent) {
        setSelectedAgent(toAgentInfo(agent));
      }
    }
  }, [location.hash, agents]);

  // Listen for hash changes
  useEffect(() => {
    const handleHashChange = () => {
      const agentId = getAgentIdFromHash();
      if (agentId && agents.length > 0) {
        const agent = agents.find(a => a.id === agentId);
        if (agent) {
          setSelectedAgent(toAgentInfo(agent));
        }
      } else {
        setSelectedAgent(null);
      }
    };

    window.addEventListener('hashchange', handleHashChange);
    return () => window.removeEventListener('hashchange', handleHashChange);
  }, [agents]);

  async function initWs() {
    try {
      await connectWs();
      setConnecting(false);
      loadAgents();
    } catch (e) {
      setConnecting(false);
      setError(t('agents.connectionFailed'));
      setLoading(false);
    }
  }

  async function loadAgents() {
    setLoading(true);
    setError(null);
    try {
      const list = await agentsList();
      setAgents(list);

      // Check if there's a hash in URL and select that agent
      const agentId = getAgentIdFromHash();
      if (agentId) {
        const agent = list.find(a => a.id === agentId);
        if (agent) {
          setSelectedAgent(toAgentInfo(agent));
        }
      }
    } catch (e) {
      setError(t('agents.loadFailed'));
    } finally {
      setLoading(false);
    }
  }

  function handleSelectAgent(agent: Agent) {
    setSelectedAgent(toAgentInfo(agent));
    // Use pushState to set hash without encoding
    window.history.replaceState(null, '', `#${agent.id}`);
  }

  async function handleModelUpdated(updatedAgent: Agent) {
    // Update local agents list
    setAgents(prev => prev.map(a => a.id === updatedAgent.id ? updatedAgent : a));
    // If this agent is selected, update the selected agent info too
    if (selectedAgent?.id === updatedAgent.id) {
      setSelectedAgent(toAgentInfo(updatedAgent));
    }
  }

  async function handleCreateAgent() {
    if (!createName.trim()) return;

    setCreating(true);
    try {
      const newAgent = await agentsCreate({
        name: createName.trim(),
        description: createDescription.trim() || undefined,
      });
      // Refresh list
      const list = await agentsList();
      setAgents(list);
      setShowCreateModal(false);
      setCreateName('');
      setCreateDescription('');
      // Select the new agent
      setSelectedAgent(toAgentInfo(newAgent));
      window.history.replaceState(null, '', `#${newAgent.id}`);
    } catch (e) {
      console.error('Failed to create agent:', e);
      alert(`${t('agents.createFailed')}: ${e}`);
    } finally {
      setCreating(false);
    }
  }

  // Connection state
  if (connecting) {
    return (
      <div style={{
        height: '100%',
        display: 'flex',
        flexDirection: 'column',
        alignItems: 'center',
        justifyContent: 'center',
        gap: 'var(--space-3)',
        color: 'var(--text-secondary)',
      }}>
        <Loader2 size={24} className="animate-spin" />
        <span style={{ fontSize: 'var(--text-footnote)' }}>{t('tasks.connectingBackend')}</span>
      </div>
    );
  }

  // Error state
  if (error && agents.length === 0) {
    return (
      <div style={{
        height: '100%',
        display: 'flex',
        flexDirection: 'column',
        alignItems: 'center',
        justifyContent: 'center',
        gap: 'var(--space-3)',
        padding: 'var(--space-8)',
        textAlign: 'center',
      }}>
        <div style={{ color: 'var(--system-red)', fontSize: 'var(--text-footnote)' }}>{error}</div>
        <button
          onClick={loadAgents}
          className="btn-secondary focus-ring"
          style={{
            padding: '8px 16px',
            borderRadius: 'var(--radius-sm)',
            fontSize: 'var(--text-caption1)',
            fontWeight: 'var(--weight-medium)',
          }}
        >
          {t('common.retry')}
        </button>
      </div>
    );
  }

  return (
    <div style={{
      height: '100%',
      display: 'flex',
      flexDirection: 'column',
      background: 'var(--bg)',
      overflow: 'hidden',
    }}>
      {/* Toolbar */}
      <div style={{
        padding: 'var(--space-3) var(--space-4)',
        borderBottom: '1px solid var(--separator)',
        display: 'flex',
        alignItems: 'center',
        justifyContent: 'space-between',
        flexShrink: 0,
      }}>
        <div style={{
          fontSize: 'var(--text-footnote)',
          color: 'var(--text-secondary)',
        }}>
          {t('agents.count', { count: agents.length })}
        </div>
        <div style={{ display: 'flex', alignItems: 'center', gap: 'var(--space-2)' }}>
          <button
            onClick={loadAgents}
            className="btn-secondary focus-ring"
            disabled={loading}
            style={{
              borderRadius: 'var(--radius-sm)',
              padding: '6px 12px',
              fontSize: 'var(--text-caption1)',
              fontWeight: 'var(--weight-medium)',
              border: 'none',
              display: 'flex',
              alignItems: 'center',
              gap: 4,
            }}
          >
            <RefreshCw size={14} className={loading ? 'animate-spin' : ''} />
            {t('common.refresh')}
          </button>
          <button
            onClick={() => setShowCreateModal(true)}
            className="btn-primary focus-ring"
            style={{
              borderRadius: 'var(--radius-sm)',
              padding: '6px 12px',
              fontSize: 'var(--text-caption1)',
              fontWeight: 'var(--weight-semibold)',
              border: 'none',
              display: 'flex',
              alignItems: 'center',
              gap: 4,
            }}
          >
            <Plus size={14} />
            {t('common.create')}
          </button>
        </div>
      </div>

      {/* Main content */}
      <div style={{ flex: 1, display: 'flex', overflow: 'hidden' }}>
        {/* Left: Agent list */}
        <div style={{
          width: 240,
          borderRight: '1px solid var(--separator)',
          overflow: 'auto',
          flexShrink: 0,
        }}>
          {loading ? (
            <div style={{
              display: 'flex',
              alignItems: 'center',
              justifyContent: 'center',
              height: 100,
              color: 'var(--text-tertiary)',
              gap: 'var(--space-2)',
            }}>
              <Loader2 size={16} className="animate-spin" />
              {t('common.loading')}
            </div>
          ) : agents.length === 0 ? (
            <div style={{
              display: 'flex',
              flexDirection: 'column',
              alignItems: 'center',
              justifyContent: 'center',
              height: 100,
              color: 'var(--text-tertiary)',
              fontSize: 'var(--text-caption1)',
            }}>
              <User size={24} style={{ opacity: 0.3, marginBottom: 'var(--space-2)' }} />
              {t('agents.noAgents')}
            </div>
          ) : (
            <div>
              {agents.map((agent) => (
                <AgentListItem
                  key={agent.id}
                  agent={agent}
                  isSelected={selectedAgent?.id === agent.id}
                  onClick={() => handleSelectAgent(agent)}
                  onModelUpdated={handleModelUpdated}
                />
              ))}
            </div>
          )}
        </div>

        {/* Right: Agent chat view */}
        <div style={{ flex: 1, display: 'flex', flexDirection: 'column', overflow: 'hidden' }}>
          {selectedAgent ? (
            <AgentChatPanel agent={selectedAgent} mode="agent" showInput={true} />
          ) : (
            <div style={{
              flex: 1,
              display: 'flex',
              flexDirection: 'column',
              alignItems: 'center',
              justifyContent: 'center',
              color: 'var(--text-tertiary)',
              fontSize: 'var(--text-caption1)',
              background: 'var(--bg-secondary)',
            }}>
              <User size={48} style={{ opacity: 0.2, marginBottom: 'var(--space-3)' }} />
              <div>{t('agents.selectAgent')}</div>
              <div style={{ fontSize: 'var(--text-caption2)', marginTop: 'var(--space-1)', opacity: 0.6 }}>
                {t('agents.canModifyFiles')}
              </div>
            </div>
          )}
        </div>
      </div>

      {/* Create Agent Modal */}
      {showCreateModal && (
        <div
          style={{
            position: 'fixed',
            inset: 0,
            background: 'rgba(0,0,0,0.3)',
            display: 'flex',
            alignItems: 'center',
            justifyContent: 'center',
            zIndex: 100,
          }}
          onClick={(e) => {
            if (e.target === e.currentTarget) setShowCreateModal(false);
          }}
        >
          <div
            style={{
              background: 'var(--bg)',
              borderRadius: 'var(--radius-lg)',
              padding: 'var(--space-4)',
              width: 400,
              maxWidth: '90vw',
              boxShadow: 'var(--shadow-lg)',
            }}
          >
            <div style={{
              display: 'flex',
              alignItems: 'center',
              justifyContent: 'space-between',
              marginBottom: 'var(--space-4)',
            }}>
              <div style={{ fontSize: 'var(--text-headline)', fontWeight: 'var(--weight-semibold)' }}>
                {t('agents.createTitle')}
              </div>
              <button
                onClick={() => setShowCreateModal(false)}
                style={{
                  background: 'none',
                  border: 'none',
                  padding: 4,
                  cursor: 'pointer',
                  color: 'var(--text-tertiary)',
                }}
              >
                <X size={18} />
              </button>
            </div>

            <div style={{ marginBottom: 'var(--space-3)' }}>
              <label style={{
                display: 'block',
                fontSize: 'var(--text-caption1)',
                fontWeight: 'var(--weight-medium)',
                marginBottom: 'var(--space-1)',
                color: 'var(--text-secondary)',
              }}>
                {t('agents.nameRequired')}
              </label>
              <input
                type="text"
                value={createName}
                onChange={(e) => setCreateName(e.target.value)}
                placeholder={t('agents.namePlaceholder')}
                style={{
                  width: '100%',
                  padding: 'var(--space-2) var(--space-3)',
                  borderRadius: 'var(--radius-sm)',
                  border: '1px solid var(--separator)',
                  fontSize: 'var(--text-footnote)',
                  outline: 'none',
                }}
                autoFocus
              />
            </div>

            <div style={{ marginBottom: 'var(--space-4)' }}>
              <label style={{
                display: 'block',
                fontSize: 'var(--text-caption1)',
                fontWeight: 'var(--weight-medium)',
                marginBottom: 'var(--space-1)',
                color: 'var(--text-secondary)',
              }}>
                {t('agents.description')}
              </label>
              <textarea
                value={createDescription}
                onChange={(e) => setCreateDescription(e.target.value)}
                placeholder={t('agents.descriptionPlaceholder')}
                rows={3}
                style={{
                  width: '100%',
                  padding: 'var(--space-2) var(--space-3)',
                  borderRadius: 'var(--radius-sm)',
                  border: '1px solid var(--separator)',
                  fontSize: 'var(--text-footnote)',
                  resize: 'none',
                  outline: 'none',
                }}
              />
            </div>

            <div style={{ display: 'flex', justifyContent: 'flex-end', gap: 'var(--space-2)' }}>
              <button
                onClick={() => setShowCreateModal(false)}
                className="btn-secondary focus-ring"
                style={{
                  padding: '8px 16px',
                  borderRadius: 'var(--radius-sm)',
                  fontSize: 'var(--text-caption1)',
                  border: 'none',
                }}
              >
                {t('common.cancel')}
              </button>
              <button
                onClick={handleCreateAgent}
                disabled={!createName.trim() || creating}
                className="btn-primary focus-ring"
                style={{
                  padding: '8px 16px',
                  borderRadius: 'var(--radius-sm)',
                  fontSize: 'var(--text-caption1)',
                  border: 'none',
                  fontWeight: 'var(--weight-medium)',
                }}
              >
                {creating ? t('common.creating') : t('common.create')}
              </button>
            </div>
          </div>
        </div>
      )}
    </div>
  );
}