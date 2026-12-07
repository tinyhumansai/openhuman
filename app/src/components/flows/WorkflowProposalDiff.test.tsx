import { render, screen } from '@testing-library/react';
import { describe, expect, it, vi } from 'vitest';

import type { WorkflowGraph, WorkflowNode } from '../../lib/flows/types';
import WorkflowProposalDiff from './WorkflowProposalDiff';

vi.mock('../../lib/i18n/I18nContext', () => ({ useT: () => ({ t: (key: string) => key }) }));

function node(id: string, overrides: Partial<WorkflowNode> = {}): WorkflowNode {
  return { id, kind: 'agent', name: id, config: {}, ports: [], ...overrides };
}
function graph(nodes: WorkflowNode[], edges: WorkflowGraph['edges'] = []): WorkflowGraph {
  return { schema_version: 1, name: 'g', nodes, edges };
}

describe('WorkflowProposalDiff', () => {
  it('shows the full old and new value of a setting changed in place', () => {
    const before = `echo start ${'x'.repeat(400)} end-of-old`;
    const after = `echo start ${'y'.repeat(400)} end-of-new`;
    render(
      <WorkflowProposalDiff
        current={graph([node('a', { kind: 'code', config: { source: before } })])}
        proposed={graph([node('a', { kind: 'code', config: { source: after } })])}
      />
    );
    expect(screen.getByTestId('workflow-copilot-changed')).toBeInTheDocument();
    expect(screen.getByText('source')).toBeInTheDocument();
    expect(screen.getByText(before)).toBeInTheDocument();
    expect(screen.getByText(after)).toBeInTheDocument();
    expect(screen.queryByText('flows.copilot.noChanges')).not.toBeInTheDocument();
  });

  it('labels kind and name changes', () => {
    render(
      <WorkflowProposalDiff
        current={graph([node('a')])}
        proposed={graph([node('a', { kind: 'http_request', name: 'Fetch' })])}
      />
    );
    expect(screen.getByText('flows.copilot.diff.field.kind')).toBeInTheDocument();
    expect(screen.getByText('flows.copilot.diff.field.name')).toBeInTheDocument();
    expect(screen.getByText('http_request')).toBeInTheDocument();
  });

  it('lists added steps with their settings and removed steps by name', () => {
    render(
      <WorkflowProposalDiff
        current={graph([node('a'), node('b', { name: 'Old step' })])}
        proposed={graph([
          node('a'),
          node('c', { name: 'New step', config: { url: 'https://x.test' } }),
        ])}
      />
    );
    expect(screen.getByTestId('workflow-copilot-added')).toBeInTheDocument();
    expect(screen.getByTestId('workflow-copilot-removed')).toBeInTheDocument();
    expect(screen.getByTestId('workflow-proposal-diff-added')).toHaveTextContent('New step');
    expect(screen.getByTestId('workflow-proposal-diff-added')).toHaveTextContent('https://x.test');
    expect(screen.getByTestId('workflow-proposal-diff-removed')).toHaveTextContent('Old step');
  });

  it('shows a rewire as changed connections', () => {
    const nodes = [node('a', { name: 'A' }), node('b', { name: 'B' }), node('c', { name: 'C' })];
    render(
      <WorkflowProposalDiff
        current={graph(nodes, [
          { from_node: 'a', from_port: 'main', to_node: 'b', to_port: 'main' },
        ])}
        proposed={graph(nodes, [
          { from_node: 'a', from_port: 'main', to_node: 'c', to_port: 'main' },
        ])}
      />
    );
    expect(screen.getByTestId('workflow-copilot-connections')).toBeInTheDocument();
    const connections = screen.getByTestId('workflow-proposal-diff-connections');
    expect(connections).toHaveTextContent('A → B');
    expect(connections).toHaveTextContent('A → C');
  });

  it('shows an approval setting switch and no empty-state line with it', () => {
    const g = graph([node('a')]);
    render(
      <WorkflowProposalDiff
        current={g}
        proposed={g}
        policyChange={{ before: true, after: false }}
      />
    );
    expect(screen.getByTestId('workflow-proposal-diff-policy')).toHaveTextContent(
      'common.enabled → common.disabled'
    );
    expect(screen.queryByText('flows.copilot.noChanges')).not.toBeInTheDocument();
  });

  it('says there are no changes only for an identical proposal', () => {
    const g = graph([node('a')]);
    render(
      <WorkflowProposalDiff current={g} proposed={g} policyChange={{ before: true, after: true }} />
    );
    expect(screen.getByText('flows.copilot.noChanges')).toBeInTheDocument();
    expect(screen.queryByTestId('workflow-proposal-diff-policy')).not.toBeInTheDocument();
  });
});
