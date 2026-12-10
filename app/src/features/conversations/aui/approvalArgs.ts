const LEADING_KEYS = ['command', 'url', 'path', 'target', 'to', 'recipient'];

/** The redacted arguments of a gated call as pretty JSON, command and target fields first. */
export function formatApprovalArgs(args: unknown): string {
  if (args === undefined || args === null) return '';
  if (typeof args !== 'object' || Array.isArray(args)) return JSON.stringify(args, null, 2);
  const entries = Object.entries(args as Record<string, unknown>);
  if (entries.length === 0) return '';
  const rank = (key: string) => {
    const index = LEADING_KEYS.indexOf(key);
    return index === -1 ? LEADING_KEYS.length : index;
  };
  const ordered = [...entries].sort(([a], [b]) => rank(a) - rank(b));
  return JSON.stringify(Object.fromEntries(ordered), null, 2);
}
