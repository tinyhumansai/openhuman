import { fireEvent, render, screen, waitFor } from '@testing-library/react';
import { beforeEach, describe, expect, it, vi } from 'vitest';

import type { WorkflowGraph } from '../../lib/flows/types';
import type { WorkflowProposal } from '../../store/chatRuntimeSlice';
import WorkflowProposalCard from './WorkflowProposalCard';

vi.mock('../../lib/i18n/I18nContext', () => ({ useT: () => ({ t: (key: string) => key }) }));

const { mockGetFlow, mockUpdateFlow, mockCreateFlow } = vi.hoisted(() => ({
  mockGetFlow: vi.fn(),
  mockUpdateFlow: vi.fn(),
  mockCreateFlow: vi.fn(),
}));
vi.mock('../../services/api/threadApi', () => ({
  threadApi: {
    getThreadMessages: vi.fn().mockResolvedValue({ messages: [] }),
    updateMessage: vi.fn().mockResolvedValue({}),
  },
}));
vi.mock('../../services/api/flowsApi', () => ({
  getFlow: (...args: unknown[]) => mockGetFlow(...args),
  createFlow: (...args: unknown[]) => mockCreateFlow(...args),
  updateFlow: (...args: unknown[]) => mockUpdateFlow(...args),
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
  require_approval: true,
};

function saveButton() {
  return screen.getByText('chat.flowProposal.save').closest('button') as HTMLButtonElement;
}

describe('WorkflowProposalCard revision review', () => {
  beforeEach(() => {
    mockGetFlow.mockReset();
    mockUpdateFlow.mockReset().mockResolvedValue({ id: 'flow-1', name: 'Digest', enabled: true });
    mockCreateFlow.mockReset().mockResolvedValue({ id: 'f1', name: 'Digest', enabled: true });
  });

  it('shows what a revision changes against the saved flow', async () => {
    mockGetFlow.mockResolvedValue(savedFlow);
    render(
      <WorkflowProposalCard
        threadId="t1"
        proposal={proposal({ flowId: 'flow-1', flowVersion: 'v-1' })}
      />
    );
    await waitFor(() => expect(screen.getByTestId('workflow-copilot-changed')).toBeInTheDocument());
    expect(mockGetFlow).toHaveBeenCalledWith('flow-1');
    expect(screen.getByText('https://old.test/report')).toBeInTheDocument();
    expect(screen.getByText('https://new.test/report')).toBeInTheDocument();
    expect(screen.getByTestId('workflow-proposal-diff-policy')).toBeInTheDocument();
  });

  it('keeps Save disabled until the saved flow has loaded', async () => {
    let resolve: (flow: typeof savedFlow) => void = () => {};
    mockGetFlow.mockReturnValue(new Promise(r => (resolve = r)));
    render(
      <WorkflowProposalCard
        threadId="t1"
        proposal={proposal({ flowId: 'flow-1', flowVersion: 'v-1' })}
      />
    );
    expect(saveButton()).toBeDisabled();
    expect(screen.getByText('flows.copilot.diff.loading')).toBeInTheDocument();
    fireEvent.click(saveButton());
    expect(mockUpdateFlow).not.toHaveBeenCalled();

    resolve(savedFlow);
    await waitFor(() => expect(saveButton()).toBeEnabled());
    fireEvent.click(saveButton());
    await waitFor(() => expect(mockUpdateFlow).toHaveBeenCalledTimes(1));
  });

  it('keeps Save disabled when the saved flow cannot be loaded, and retries on request', async () => {
    mockGetFlow.mockRejectedValueOnce(new Error('core unreachable')).mockResolvedValue(savedFlow);
    render(
      <WorkflowProposalCard
        threadId="t1"
        proposal={proposal({ flowId: 'flow-1', flowVersion: 'v-1' })}
      />
    );
    await waitFor(() =>
      expect(screen.getByText('flows.copilot.diff.loadError')).toBeInTheDocument()
    );
    expect(saveButton()).toBeDisabled();

    fireEvent.click(screen.getByText('common.retry'));
    await waitFor(() => expect(screen.getByTestId('workflow-copilot-changed')).toBeInTheDocument());
    expect(saveButton()).toBeEnabled();
    expect(mockGetFlow).toHaveBeenCalledTimes(2);
  });

  it('does not load anything for a proposal that creates a new flow', () => {
    render(<WorkflowProposalCard threadId="t1" proposal={proposal()} />);
    expect(mockGetFlow).not.toHaveBeenCalled();
    expect(saveButton()).toBeEnabled();
    expect(screen.queryByTestId('workflow-proposal-diff')).not.toBeInTheDocument();
  });
});
