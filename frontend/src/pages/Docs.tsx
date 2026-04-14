//! Docs Page - User Guide
//!
//! Display user guide documentation with sidebar navigation

import { useState, useEffect } from 'react';
import { useTranslation } from 'react-i18next';
import { Spin } from 'antd';
import { DocsSidebar } from '../components/docs/DocsSidebar';
import { MarkdownRenderer } from '../components/docs/MarkdownRenderer';
import { docsUserGuideGet } from '../services/api';

export default function DocsPage() {
  const { t, i18n } = useTranslation();
  const [activeDoc, setActiveDoc] = useState('quick-start');
  const [content, setContent] = useState('');
  const [loading, setLoading] = useState(false);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    loadDoc(activeDoc, i18n.language);
  }, [activeDoc, i18n.language]);

  const loadDoc = async (name: string, lang: string) => {
    setLoading(true);
    setError(null);
    try {
      const result = await docsUserGuideGet(name, lang);
      setContent(result);
    } catch (e) {
      // Try fallback to other language
      const fallbackLang = lang === 'zh' ? 'en' : 'zh';
      try {
        const fallback = await docsUserGuideGet(name, fallbackLang);
        setContent(fallback);
      } catch {
        setError(t('docs.notFound'));
      }
    }
    setLoading(false);
  };

  // Handle internal doc links
  const handleDocClick = (name: string) => {
    setActiveDoc(name);
  };

  return (
    <div style={{
      height: '100%',
      display: 'flex',
      flexDirection: 'column',
    }}>
      {/* Header */}
      <div style={{
        padding: 'var(--space-3) var(--space-4)',
        borderBottom: '1px solid var(--separator)',
        display: 'flex',
        alignItems: 'center',
      }}>
        <h1 style={{
          fontSize: 'var(--text-title3)',
          fontWeight: 'var(--weight-semibold)',
          margin: 0,
        }}>
          {t('nav.docs')}
        </h1>
      </div>

      {/* Content */}
      <div style={{
        flex: 1,
        display: 'flex',
        overflow: 'hidden',
      }}>
        {/* Sidebar */}
        <DocsSidebar activeDoc={activeDoc} onSelect={handleDocClick} />

        {/* Document content */}
        <div style={{
          flex: 1,
          overflow: 'auto',
          background: 'var(--bg)',
        }}>
          {loading ? (
            <div style={{
              display: 'flex',
              alignItems: 'center',
              justifyContent: 'center',
              height: '100%',
            }}>
              <Spin size="large" tip={t('docs.loading')} />
            </div>
          ) : error ? (
            <div style={{
              display: 'flex',
              alignItems: 'center',
              justifyContent: 'center',
              height: '100%',
              color: 'var(--text-tertiary)',
            }}>
              {error}
            </div>
          ) : (
            <MarkdownRenderer content={content} />
          )}
        </div>
      </div>
    </div>
  );
}