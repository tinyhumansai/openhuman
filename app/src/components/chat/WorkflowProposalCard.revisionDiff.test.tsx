import { fireEvent, render, screen, waitFor } from '@testing-library/react';
import { beforeEach, describe, expect, it, vi } from 'vitest';

import type { WorkflowGraph } from '../../lib/flows/types';
import type { WorkflowProposal } from '../../store/chatRuntimeSlice';
import WorkflowProposalCard from './WorkflowProposalCard';

vi.mock('../../lib/i18n/I18nContext', () => ({ useT: () => ({ t: (key: string) => key }) }));

const { mockGetFlow } = vi.hoisted(() => ({ mockGetFlow: vi.fn() }));
vi.mock('../../services/api/threadApi', () => ({
  threadApi: {
    getThreadMessages: vi.fn().mockResolvedValue({ messages: [] }),
    updateMessage: vi.fn().mockResolvedValue({}),
  },
}));
vi.mock('../../services/api/flowsApi', () => ({
  getFlow: (...args: unknown[]) => mockGetFlow(...args),
  createFlow: vi.fn(),
  updateFlow: vi.fn(),
  parseFlowVersionConflict: () => null,
  setFlowEnabled: vi.fn(),
  getApprovalManifest: vi
    .fn()
    .mockResolvedValue({ entries: [], missing: [], already_trusted: [], gate_installed: true }),
}));
vi.mock('../../services/api/approvalApi', () => ({ preauthorizeFlow: vi.fn() }));
vi.mock('../../store/hooks', () => ({ useAppDispatch: () => vi.fn() }));
vi.mock('react-router-dom', () => ({ useNavigate: () => vi.fn() }));

function graphWithUrl(url: string): WorkflowGraph {
  return {
    schema_version: 1,
    name: 'Digest',
    nodes: [
      { id: 't', kind: 'trigger', name: 'Start', config: {}, ports: [] },
      { id: 'fetch', kind: 'http_request', name: 'Fetch report', config: { url }, ports: [] },
    ],
    edges: [{ from_node: 't', from_port: 'main', to_node: 'fetch', to_port: 'main' }],
  };
}

function proposal(partial: Partial<WorkflowProposal> = {}): WorkflowProposal {
  return {
    name: 'Digest',
    graph: graphWithUrl('https://new.test/report'),
    requireApproval: false,
    summary: { trigger: 'manual', steps: [{ kind: 'http_request', name: 'Fetch report' }] },
    ...partial,
  };
}

const savedFlow = {
  id: 'flow-1',
  name: 'Digest',
  enabled: true,
  graph: graphWithUrl('https://old.test/report'),
};

function saveButton() {
  return screen.getByText('chat.flowProposal.save').closest('button') as HTMLButtonElement;
}

describe('WorkflowProposalCard revision review', () => {
  beforeEach(() => {
    mockGetFlow.mockReset();
  });

  it('shows what a revision changes against the saved flow', async () => {
    mockGetFlow.mockResolvedValue(savedFlow);
    render(
      <WorkflowProposalCard
        threadId="t1"
        proposal={proposal({ flowId: 'flow-1', flowVersion: 'v-1' })}
      />
    );
    expect(saveButton()).toBeDisabled();
    await waitFor(() => expect(screen.getByTestId('workflow-copilot-changed')).toBeInTheDocument());
    expect(saveButton()).toBeEnabled();
    expect(mockGetFlow).toHaveBeenCalledWith('flow-1');
    expect(screen.getByText('"https://old.test/report"')).toBeInTheDocument();
    expect(screen.getByText('"https://new.test/report"')).toBeInTheDocument();
  });

  it('keeps Save disabled with a retry when the saved flow fails to load', async () => {
    mockGetFlow.mockRejectedValueOnce(new Error('offline')).mockResolvedValue(savedFlow);
    render(
      <WorkflowProposalCard
        threadId="t1"
        proposal={proposal({ flowId: 'flow-1', flowVersion: 'v-1' })}
      />
    );
    await waitFor(() =>
      expect(screen.getByText(/chat\.flowProposal\.loadError/)).toBeInTheDocument()
    );
    expect(saveButton()).toBeDisabled();
    fireEvent.click(screen.getByText('common.retry'));
    await waitFor(() => expect(screen.getByTestId('workflow-copilot-changed')).toBeInTheDocument());
    expect(saveButton()).toBeEnabled();
    expect(screen.queryByText(/chat\.flowProposal\.loadError/)).not.toBeInTheDocument();
  });
});
