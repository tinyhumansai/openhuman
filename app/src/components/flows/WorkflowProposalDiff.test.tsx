import { render, screen, within } from '@testing-library/react';
import { describe, expect, it, vi } from 'vitest';

import type { WorkflowGraph, WorkflowNode } from '../../lib/flows/types';
import WorkflowProposalDiff from './WorkflowProposalDiff';

vi.mock('../../lib/i18n/I18nContext', () => ({ useT: () => ({ t: (key: string) => key }) }));

function node(id: string, name: string, config: Record<string, unknown> = {}): WorkflowNode {
  return { id, kind: 'agent', name, config, ports: [] };
}

function graphOf(nodes: WorkflowNode[], edges: WorkflowGraph['edges'] = []): WorkflowGraph {
  return { schema_version: 1, name: 'g', nodes, edges };
}

const edge = (from: string, to: string) => ({
  from_node: from,
  from_port: 'main',
  to_node: to,
  to_port: 'main',
});

describe('WorkflowProposalDiff', () => {
  it('keeps string values distinguishable from booleans', () => {
    render(
      <WorkflowProposalDiff
        current={graphOf([node('a', 'a', { flag: false })])}
        proposed={graphOf([node('a', 'a', { flag: 'false' })])}
      />
    );
    const changed = screen.getByTestId('workflow-proposal-diff-changed');
    expect(within(changed).getByText('false')).toBeInTheDocument();
    expect(within(changed).getByText('"false"')).toBeInTheDocument();
  });

  it('describes removed connections with current names and added ones with proposed names', () => {
    render(
      <WorkflowProposalDiff
        current={graphOf([node('a', 'Old'), node('b', 'B'), node('c', 'C')], [edge('a', 'b')])}
        proposed={graphOf([node('a', 'New'), node('b', 'B'), node('c', 'C')], [edge('a', 'c')])}
      />
    );
    const connections = screen.getByTestId('workflow-proposal-diff-connections');
    expect(within(connections).getByText('Old → B')).toBeInTheDocument();
    expect(within(connections).getByText('New → C')).toBeInTheDocument();
  });

  it('counts name and approval changes as changes', () => {
    const g = graphOf([node('a', 'a')]);
    const { rerender } = render(<WorkflowProposalDiff current={g} proposed={g} />);
    expect(screen.getByText('flows.copilot.noChanges')).toBeInTheDocument();
    rerender(
      <WorkflowProposalDiff
        current={g}
        proposed={g}
        currentMeta={{ name: 'Old', requireApproval: false }}
        proposedMeta={{ name: 'New', requireApproval: false }}
      />
    );
    expect(screen.queryByText('flows.copilot.noChanges')).not.toBeInTheDocument();
    const meta = screen.getByTestId('workflow-proposal-diff-meta');
    expect(within(meta).getByText('"Old"')).toBeInTheDocument();
    expect(within(meta).getByText('"New"')).toBeInTheDocument();
  });

  it('labels changed fields through the translation keys', () => {
    render(
      <WorkflowProposalDiff
        current={graphOf([node('a', 'a', { url: 'x' })])}
        proposed={graphOf([{ ...node('a', 'b', { url: 'y' }), type_version: 2 }])}
      />
    );
    expect(screen.getByText('flows.copilot.field.name')).toBeInTheDocument();
    expect(screen.getByText('flows.copilot.field.typeVersion')).toBeInTheDocument();
    expect(screen.getByText('flows.copilot.field.config: url')).toBeInTheDocument();
  });
});
