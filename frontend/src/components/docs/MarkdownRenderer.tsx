//! Markdown Renderer Component
//!
//! Render Markdown content with image path handling

import ReactMarkdown from 'react-markdown';
import remarkGfm from 'remark-gfm';
import { docsUserGuideImageUrl } from '../../services/api';

interface MarkdownRendererProps {
  content: string;
}

export function MarkdownRenderer({ content }: MarkdownRendererProps) {
  return (
    <div className="markdown-body" style={{
      padding: 'var(--space-4)',
      maxWidth: 800,
      fontSize: 'var(--text-body)',
      lineHeight: 'var(--leading-relaxed)',
    }}>
      <ReactMarkdown
        remarkPlugins={[remarkGfm]}
        components={{
          // Handle image paths - convert relative to API URL
          img: ({ src, alt, ...props }) => {
            if (src && !src.startsWith('http') && !src.startsWith('data:')) {
              // images/task-detail.png -> /api/docs/user-guide/images/task-detail.png
              const fullSrc = docsUserGuideImageUrl(src.replace(/^images\//, ''));
              return (
                <img
                  src={fullSrc}
                  alt={alt || ''}
                  style={{
                    maxWidth: '100%',
                    borderRadius: 'var(--radius-sm)',
                    border: '1px solid var(--separator)',
                    marginTop: 'var(--space-2)',
                    marginBottom: 'var(--space-2)',
                  }}
                  {...props}
                />
              );
            }
            return <img src={src} alt={alt || ''} {...props} />;
          },
          // Style headings
          h1: ({ children }) => (
            <h1 style={{
              fontSize: 'var(--text-title2)',
              fontWeight: 'var(--weight-bold)',
              marginBottom: 'var(--space-4)',
              paddingBottom: 'var(--space-2)',
              borderBottom: '1px solid var(--separator)',
            }}>
              {children}
            </h1>
          ),
          h2: ({ children }) => (
            <h2 style={{
              fontSize: 'var(--text-title3)',
              fontWeight: 'var(--weight-semibold)',
              marginTop: 'var(--space-4)',
              marginBottom: 'var(--space-2)',
            }}>
              {children}
            </h2>
          ),
          h3: ({ children }) => (
            <h3 style={{
              fontSize: 'var(--text-body)',
              fontWeight: 'var(--weight-semibold)',
              marginTop: 'var(--space-3)',
              marginBottom: 'var(--space-1)',
            }}>
              {children}
            </h3>
          ),
          // Style paragraphs
          p: ({ children }) => (
            <p style={{ marginBottom: 'var(--space-2)' }}>{children}</p>
          ),
          // Style lists
          ul: ({ children }) => (
            <ul style={{
              marginLeft: 'var(--space-4)',
              marginBottom: 'var(--space-2)',
            }}>
              {children}
            </ul>
          ),
          ol: ({ children }) => (
            <ol style={{
              marginLeft: 'var(--space-4)',
              marginBottom: 'var(--space-2)',
            }}>
              {children}
            </ol>
          ),
          li: ({ children }) => (
            <li style={{ marginBottom: 'var(--space-1)' }}>{children}</li>
          ),
          // Style code blocks
          code: ({ className, children, ...props }) => {
            const isInline = !className;
            if (isInline) {
              return (
                <code style={{
                  background: 'var(--fill-tertiary)',
                  padding: '2px 6px',
                  borderRadius: 'var(--radius-sm)',
                  fontSize: 'var(--text-caption1)',
                  fontFamily: 'monospace',
                }} {...props}>
                  {children}
                </code>
              );
            }
            return (
              <code style={{
                display: 'block',
                background: 'var(--bg-secondary)',
                padding: 'var(--space-3)',
                borderRadius: 'var(--radius-sm)',
                fontSize: 'var(--text-caption1)',
                fontFamily: 'monospace',
                overflow: 'auto',
                marginBottom: 'var(--space-2)',
              }} {...props}>
                {children}
              </code>
            );
          },
          pre: ({ children }) => (
            <pre style={{
              background: 'var(--bg-secondary)',
              padding: 'var(--space-3)',
              borderRadius: 'var(--radius-sm)',
              overflow: 'auto',
              marginBottom: 'var(--space-2)',
            }}>
              {children}
            </pre>
          ),
          // Style tables
          table: ({ children }) => (
            <div style={{ marginBottom: 'var(--space-2)', overflow: 'auto' }}>
              <table style={{
                width: '100%',
                borderCollapse: 'collapse',
                fontSize: 'var(--text-footnote)',
              }}>
                {children}
              </table>
            </div>
          ),
          th: ({ children }) => (
            <th style={{
              padding: 'var(--space-2)',
              borderBottom: '2px solid var(--separator)',
              fontWeight: 'var(--weight-semibold)',
              textAlign: 'left',
            }}>
              {children}
            </th>
          ),
          td: ({ children }) => (
            <td style={{
              padding: 'var(--space-2)',
              borderBottom: '1px solid var(--separator)',
            }}>
              {children}
            </td>
          ),
          // Style links
          a: ({ href, children }) => {
            // Handle internal links like [任务管理](tasks)
            if (href && !href.startsWith('http') && !href.startsWith('#')) {
              // This is an internal doc link, will be handled by parent component
              return (
                <a
                  href={`#${href}`}
                  style={{
                    color: 'var(--system-blue)',
                    textDecoration: 'none',
                  }}
                >
                  {children}
                </a>
              );
            }
            return (
              <a
                href={href}
                target={href?.startsWith('http') ? '_blank' : undefined}
                rel={href?.startsWith('http') ? 'noopener noreferrer' : undefined}
                style={{
                  color: 'var(--system-blue)',
                  textDecoration: 'none',
                }}
              >
                {children}
              </a>
            );
          },
          // Style blockquotes
          blockquote: ({ children }) => (
            <blockquote style={{
              borderLeft: '4px solid var(--separator)',
              paddingLeft: 'var(--space-3)',
              marginLeft: 0,
              marginBottom: 'var(--space-2)',
              color: 'var(--text-secondary)',
            }}>
              {children}
            </blockquote>
          ),
        }}
      >
        {content}
      </ReactMarkdown>
    </div>
  );
}

export default MarkdownRenderer;