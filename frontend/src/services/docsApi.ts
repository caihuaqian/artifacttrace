//! Docs API endpoints (User Guide)

export async function docsUserGuideGet(name: string, lang: string): Promise<string> {
  const response = await fetch(`/api/docs/user-guide?name=${encodeURIComponent(name)}&lang=${encodeURIComponent(lang)}`);
  if (!response.ok) {
    throw new Error(`Failed to load document: ${response.status}`);
  }
  return response.text();
}

export function docsUserGuideImageUrl(filename: string): string {
  return `/api/docs/user-guide/images/${encodeURIComponent(filename)}`;
}