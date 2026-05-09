//! Docs Sidebar Component
//!
//! Left sidebar navigation for user guide documents

import { useTranslation } from 'react-i18next';

/// Document list (hardcoded)
const USER_GUIDE_DOCS = [
  { name: 'quick-start', icon: '📖' },
  { name: 'tasks', icon: '📋' },
  { name: 'agents', icon: '🤖' },
  { name: 'external_agents', icon: '🔗' },
  { name: 'files', icon: '📁' },
  { name: 'trace', icon: '🔍' },
  { name: 'settings', icon: '⚙️' },
];

interface DocsSidebarProps {
  activeDoc: string;
  onSelect: (name: string) => void;
}

export function DocsSidebar({ activeDoc, onSelect }: DocsSidebarProps) {
  const { t } = useTranslation();

  return (
    <div style={{
      width: 200,
      borderRight: '1px solid var(--separator)',
      padding: 'var(--space-2)',
      overflow: 'auto',
    }}>
      {USER_GUIDE_DOCS.map((doc) => (
        <button
          key={doc.name}
          onClick={() => onSelect(doc.name)}
          style={{
            width: '100%',
            display: 'flex',
            alignItems: 'center',
            gap: 'var(--space-2)',
            padding: 'var(--space-2) var(--space-3)',
            border: 'none',
            borderRadius: 'var(--radius-sm)',
            cursor: 'pointer',
            fontSize: 'var(--text-footnote)',
            fontWeight: activeDoc === doc.name ? 'var(--weight-semibold)' : 'var(--weight-regular)',
            color: activeDoc === doc.name ? 'var(--text-primary)' : 'var(--text-secondary)',
            background: activeDoc === doc.name ? 'var(--fill-secondary)' : 'transparent',
            transition: 'background 0.1s',
            marginBottom: 'var(--space-1)',
          }}
        >
          <span style={{ fontSize: 16 }}>{doc.icon}</span>
          <span>{t(`docs.${doc.name}`)}</span>
        </button>
      ))}
    </div>
  );
}

export default DocsSidebar;