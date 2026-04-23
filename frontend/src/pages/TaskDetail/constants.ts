//! TaskDetail constants

/// Status color mapping
export const STATUS_COLORS: Record<string, string> = {
  'idle': 'var(--text-tertiary)',
  'in-progress': 'var(--system-orange)',
  'completed': 'var(--system-green)',
  'pending': 'var(--text-tertiary)',
  'running': 'var(--system-blue)',
};