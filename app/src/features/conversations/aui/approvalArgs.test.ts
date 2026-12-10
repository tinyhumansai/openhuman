import { describe, expect, it } from 'vitest';

import { formatApprovalArgs } from './approvalArgs';

describe('formatApprovalArgs', () => {
  it('lists command and target fields before the rest', () => {
    const text = formatApprovalArgs({ timeout: 30, path: '/tmp/a', command: 'ls -la' });
    expect(Object.keys(JSON.parse(text))).toEqual(['command', 'path', 'timeout']);
    expect(text).toContain('\n  "command": "ls -la"');
  });

  it('renders non-object arguments as JSON', () => {
    expect(formatApprovalArgs(['a', 'b'])).toBe('[\n  "a",\n  "b"\n]');
    expect(formatApprovalArgs('echo hi')).toBe('"echo hi"');
  });

  it('is empty when there are no arguments', () => {
    expect(formatApprovalArgs(undefined)).toBe('');
    expect(formatApprovalArgs(null)).toBe('');
    expect(formatApprovalArgs({})).toBe('');
  });
});
