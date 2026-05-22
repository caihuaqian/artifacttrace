//! HTML Preview Component
//!
//! Sandbox iframe for safe HTML preview

import './HtmlPreview.css';

interface Props {
  content: string;
}

export default function HtmlPreview({ content }: Props) {
  return (
    <div className="html-preview">
      <iframe
        srcDoc={content}
        sandbox="allow-scripts allow-same-origin"
        title="HTML Preview"
      />
    </div>
  );
}