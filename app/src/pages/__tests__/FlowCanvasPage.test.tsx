/**
 * FlowCanvasPage (issue B5b / Phase 3) — the editable Workflow Canvas builder
 * at `/flows/:id`. Asserts the loading → canvas happy path, the not-found state
 * (mirrors the Rust `flows_get` "not found" error), the generic error state,
 * and the Phase 3d host wiring: Save persists via `flows_update`, and the
 * unsaved-changes guard intercepts the Back button while dirty.
 */
import { act, fireEvent, render, screen, waitFor } from '@testing-library/react';
import { createMemoryRouter, MemoryRouter, Route, RouterProvider, Routes } from 'react-router-dom';
import { beforeEach, describe, expect, it, vi } from 'vitest';

import { SidebarSlotOutlet, SidebarSlotProvider } from '../../components/layout/shell/SidebarSlot';
import type { WorkflowGraph } from '../../lib/flows/types';
import type { Flow, FlowRun } from '../../services/api/flowsApi';
import type { WorkflowProposal } from '../../store/chatRuntimeSlice';
import FlowCanvasPage, {
  asCopilotBuildSeed,
  asCopilotPrefillSeed,
  FlowCanvasDraftPage,
  formatRunError,
  isPlaceholderTitle,
} from '../FlowCanvasPage';

const getFlow = vi.hoisted(() => vi.fn());
const updateFlow = vi.hoisted(() => vi.fn());
const createFlow = vi.hoisted(() => vi.fn());
const validateFlow = vi.hoisted(() => vi.fn());
const listFlowConnections = vi.hoisted(() => vi.fn());
const runFlowDetached = vi.hoisted(() => vi.fn());
const setFlowEnabled = vi.hoisted(() => vi.fn());
const getApprovalManifest = vi.hoisted(() =>
  vi.fn<(...args: unknown[]) => Promise<unknown>>(() =>
    Promise.reject(new Error('manifest unavailable'))
  )
);
// Backs the projected `FlowRunsSidebar` (real, not stubbed): now that the Back
// button + run history live in the shell's sidebar region (`SidebarContent`),
// every `renderEditor` mounts a `SidebarSlotProvider`/`SidebarSlotOutlet`, so
// this sidebar actually renders (and calls `listFlowRuns`) in every describe
// block, not just the side-panel-switching tests. Default to an empty list so
// `useFlowRunsQuery`/`useFlowRunsLiveRefresh` always see a real array.
const listFlowRuns = vi.hoisted(() => vi.fn<(flowId: string) => Promise<FlowRun[]>>());
vi.mock('../../services/api/flowsApi', async importOriginal => ({
  ...(await importOriginal<typeof import('../../services/api/flowsApi')>()),
  getFlow,
  updateFlow,
  createFlow,
  validateFlow,
  listFlowConnections,
  runFlowDetached,
  setFlowEnabled,
  getApprovalManifest,
  listFlowRuns,
}));
// Default to an empty list (see the doc comment above) — overridden per test
// via `listFlowRuns.mockResolvedValue(...)` where the run list itself matters.
listFlowRuns.mockResolvedValue([]);

// F-M1: a tiny in-memory socket stand-in (same shape as
// `EditableFlowCanvas.runOverlay.test.tsx`) so a `flow:run_progress` event can
// be delivered deterministically, letting us prove nothing was subscribed
// (and so no event could have been dropped) before `activeRunId` was set.
const socketHandlers = vi.hoisted(() => new Map<string, Set<(data: unknown) => void>>());
const socketOn = vi.hoisted(() =>
  vi.fn((event: string, cb: (data: unknown) => void) => {
    const set = socketHandlers.get(event) ?? new Set();
    set.add(cb);
    socketHandlers.set(event, set);
  })
);
const socketOff = vi.hoisted(() =>
  vi.fn((event: string, cb: (data: unknown) => void) => {
    socketHandlers.get(event)?.delete(cb);
  })
);
vi.mock('../../services/socketService', () => ({
  socketService: { on: socketOn, off: socketOff },
}));

function emitRunProgress(payload: { run_id: string; node_id: string; status: string }) {
  act(() => {
    for (const event of ['flow:run_progress', 'flow_run_progress']) {
      for (const cb of socketHandlers.get(event) ?? []) cb(payload);
    }
  });
}

// Stub the copilot panel: it drives the real chat runtime (redux + socket),
// which is out of scope here — we only assert the host opens it and hands the
// right seed through.
const copilotPanelProps = vi.hoisted(() => ({ current: null as Record<string, unknown> | null }));
vi.mock('../../components/flows/WorkflowCopilotPanel', () => ({
  default: (props: Record<string, unknown>) => {
    copilotPanelProps.current = props;
    return <div data-testid="stub-copilot-panel" />;
  },
}));

function makeFlow(overrides: Partial<Flow> = {}): Flow {
  return {
    id: 'test-id',
    name: 'Daily digest',
    description: '',
    enabled: true,
    graph: {
      schema_version: 1,
      id: 'test-id',
      name: 'Daily digest',
      nodes: [
        {
          id: 't',
          kind: 'trigger',
          name: 'Start',
          config: {},
          ports: [],
          position: { x: 0, y: 0 },
        },
      ],
      edges: [],
    },
    created_at: '2026-01-01T00:00:00Z',
    updated_at: '2026-01-01T00:00:00Z',
    last_run_at: null,
    last_status: null,
    require_approval: false,
    ...overrides,
  };
}

function renderAtFlowId(id: string) {
  return render(
    <MemoryRouter initialEntries={[`/flows/${id}`]}>
      <Routes>
        <Route path="/flows/:id" element={<FlowCanvasPage />} />
      </Routes>
    </MemoryRouter>
  );
}

describe('FlowCanvasPage', () => {
  beforeEach(() => {
    getFlow.mockReset();
    updateFlow.mockReset();
    createFlow.mockReset();
    validateFlow.mockReset();
    listFlowConnections.mockReset();
    runFlowDetached.mockReset();
    setFlowEnabled.mockReset();
    validateFlow.mockResolvedValue({ valid: true, errors: [], warnings: [] });
    listFlowConnections.mockResolvedValue([]);
    updateFlow.mockResolvedValue(makeFlow());
    createFlow.mockResolvedValue(makeFlow({ id: 'created-id', name: 'Daily digest' }));
    setFlowEnabled.mockResolvedValue(makeFlow({ enabled: true }));
    socketHandlers.clear();
    socketOn.mockClear();
    socketOff.mockClear();
  });

  it('shows a loading state while the flow is being fetched', () => {
    getFlow.mockReturnValue(new Promise(() => {})); // never resolves
    renderAtFlowId('test-id');

    expect(screen.getByText('Loading workflow…')).toBeInTheDocument();
  });

  it('loads the flow and renders the canvas with the flow name as the title', async () => {
    getFlow.mockResolvedValue(makeFlow());
    renderAtFlowId('test-id');

    await waitFor(() => expect(screen.getByTestId('flow-canvas')).toBeInTheDocument());
    expect(getFlow).toHaveBeenCalledWith('test-id');
    expect(screen.getByTestId('flow-canvas-title')).toHaveValue('Daily digest');
  });

  it('renames a persisted flow via the editable title (metadata-only update)', async () => {
    getFlow.mockResolvedValue(makeFlow());
    updateFlow.mockResolvedValue(makeFlow({ name: 'Renamed' }));
    renderAtFlowId('test-id');

    const title = await screen.findByTestId('flow-canvas-title');
    fireEvent.change(title, { target: { value: 'Renamed' } });
    fireEvent.blur(title);

    await waitFor(() => expect(updateFlow).toHaveBeenCalledWith('test-id', { name: 'Renamed' }));
    // Name-only update — no graph in the payload, so it can't fire a schedule.
    expect(updateFlow.mock.calls[0][1]).not.toHaveProperty('graph');
  });

  it('shows a not-found state when the flow does not exist', async () => {
    getFlow.mockRejectedValue(new Error("flow 'missing-id' not found"));
    renderAtFlowId('missing-id');

    await waitFor(() => expect(screen.getByTestId('flow-canvas-not-found')).toBeInTheDocument());
  });

  it('shows an error state for any other failure', async () => {
    getFlow.mockRejectedValue(new Error('core unreachable'));
    renderAtFlowId('test-id');

    await waitFor(() => expect(screen.getByTestId('flow-canvas-error')).toBeInTheDocument());
    expect(screen.getByText('core unreachable')).toBeInTheDocument();
  });

  it('retries a transient workflow load error without losing the requested flow', async () => {
    getFlow
      .mockRejectedValueOnce(new Error('temporary core outage'))
      .mockResolvedValueOnce(makeFlow());
    renderAtFlowId('test-id');

    expect(await screen.findByTestId('flow-canvas-error')).toHaveTextContent(
      'temporary core outage'
    );

    fireEvent.click(screen.getByTestId('flow-canvas-retry'));

    expect(await screen.findByTestId('flow-canvas')).toBeInTheDocument();
    expect(getFlow).toHaveBeenCalledTimes(2);
    expect(getFlow).toHaveBeenLastCalledWith('test-id');
  });

  describe('run-error banner (#flows-canvas-error-banner)', () => {
    // Run always goes through the header icon → confirm popup → accept, same
    // as a real user flow (see `handleRun` wiring around `confirmAction`).
    // Two `fireEvent.click`s in a row: the first (Run) synchronously opens
    // the confirm popup via a plain `useState` setter, so no flush is needed
    // between them.
    function clickRun() {
      fireEvent.click(screen.getByTestId('flow-canvas-run'));
      fireEvent.click(screen.getByTestId('flow-action-confirm-accept'));
    }

    it('renders the run-error banner (trimmed) without covering undo/redo, and lets it be dismissed', async () => {
      getFlow.mockResolvedValue(makeFlow());
      runFlowDetached.mockRejectedValue(
        new Error(
          'capability error: graph error: capability error: code node exited non-zero (timed_out=false):'
        )
      );
      renderAtFlowId('test-id');
      await waitFor(() => expect(screen.getByTestId('flow-canvas')).toBeInTheDocument());

      clickRun();

      const banner = await screen.findByTestId('flow-canvas-run-error');
      // The raw nested "capability error: graph error: capability error: "
      // wrapper prefixes are stripped — only the innermost tail remains.
      expect(banner).toHaveTextContent('code node exited non-zero (timed_out=false)');
      expect(banner).not.toHaveTextContent('graph error');

      // Regression for the overlap bug: the banner sits at top-14, well
      // below the canvas's own top-3 undo/redo controls, and both remain
      // present/interactive rather than one covering the other.
      expect(banner.parentElement).toHaveClass('top-14');
      expect(screen.getByTestId('flow-editor-undo')).toBeInTheDocument();
      expect(screen.getByTestId('flow-editor-redo')).toBeInTheDocument();

      fireEvent.click(screen.getByTestId('flow-canvas-run-error-dismiss'));
      expect(screen.queryByTestId('flow-canvas-run-error')).not.toBeInTheDocument();
    });

    it('auto-dismisses the run-error banner after the timeout, and restarts the timer on a new error', async () => {
      getFlow.mockResolvedValue(makeFlow());
      runFlowDetached.mockRejectedValue(new Error('capability error: boom'));
      renderAtFlowId('test-id');
      await waitFor(() => expect(screen.getByTestId('flow-canvas')).toBeInTheDocument());

      // Switch to fake timers only now — the load above already went through
      // `waitFor` (real timers); the run/timeout portion below only needs
      // fake macrotasks plus microtask flushes for the rejected `runFlowDetached`
      // promise, matching the FlowRunsDrawer.test.tsx fake-timer precedent.
      vi.useFakeTimers();
      try {
        clickRun();
        await act(async () => {
          await Promise.resolve();
          await Promise.resolve();
        });
        expect(screen.getByTestId('flow-canvas-run-error')).toBeInTheDocument();

        // Not yet at the 12s mark — banner is still up.
        await act(async () => {
          vi.advanceTimersByTime(11_000);
        });
        expect(screen.getByTestId('flow-canvas-run-error')).toBeInTheDocument();

        // A new failure before the old timer fires resets the clock rather
        // than stacking on top of it.
        clickRun();
        await act(async () => {
          await Promise.resolve();
          await Promise.resolve();
        });
        await act(async () => {
          vi.advanceTimersByTime(11_000);
        });
        expect(screen.getByTestId('flow-canvas-run-error')).toBeInTheDocument();

        await act(async () => {
          vi.advanceTimersByTime(2_000);
        });
        expect(screen.queryByTestId('flow-canvas-run-error')).not.toBeInTheDocument();
      } finally {
        vi.useRealTimers();
      }
    });
  });

  describe('detached run (F-M1): activeRunId set before any progress event', () => {
    function clickRun() {
      fireEvent.click(screen.getByTestId('flow-canvas-run'));
      fireEvent.click(screen.getByTestId('flow-action-confirm-accept'));
    }

    // The whole point of `flows_run_detached` (F-M1): `flows_run` blocked
    // server-side until the run finished, so by the time the RPC resolved
    // every `flow:run_progress` event for that run had already fired and been
    // dropped — `useFlowRunProgress` only subscribes once `activeRunId` is
    // set. This proves the fix end to end: no socket subscription exists
    // before Run resolves, the canvas subscribes the moment `activeRunId` is
    // set from the immediate `{run_id}` response, and an event delivered
    // AFTER that point is not dropped.
    it('subscribes to run progress only after run_detached resolves, and does not drop a subsequent event', async () => {
      getFlow.mockResolvedValue(makeFlow());
      let resolveRun!: (value: {
        run_id: string;
        flow_id: string;
        status: 'running';
        detached: true;
      }) => void;
      runFlowDetached.mockReturnValue(
        new Promise(resolve => {
          resolveRun = resolve;
        })
      );
      renderAtFlowId('test-id');
      await waitFor(() => expect(screen.getByTestId('flow-canvas')).toBeInTheDocument());

      clickRun();
      // The RPC is still in flight — nothing has subscribed yet, so an event
      // that arrived NOW (the pre-fix failure mode) would have nowhere to go.
      expect(socketOn).not.toHaveBeenCalledWith('flow:run_progress', expect.any(Function));

      await act(async () => {
        resolveRun({ run_id: 'test-id:t1', flow_id: 'test-id', status: 'running', detached: true });
        await Promise.resolve();
        await Promise.resolve();
      });

      // `activeRunId` is now set from the immediate response — the canvas
      // subscribed for exactly that run id.
      await waitFor(() =>
        expect(socketOn).toHaveBeenCalledWith('flow:run_progress', expect.any(Function))
      );

      const nodeWrapper = () =>
        document.querySelector('.react-flow__node[data-id="t"]') as Element | null;
      expect(nodeWrapper()).not.toHaveClass('flow-node-running');

      emitRunProgress({ run_id: 'test-id:t1', node_id: 't', status: 'running' });
      await waitFor(() => expect(nodeWrapper()).toHaveClass('flow-node-running'));
    });
  });

  it('ignores a stale response for a superseded id after navigating to a new one', async () => {
    // Deferred promises so the test controls resolution order precisely: the
    // first (old-id) fetch resolves AFTER the second (new-id) one, mimicking
    // a slow response for a page the user has since navigated away from.
    let resolveFirst!: (flow: Flow) => void;
    const firstFetch = new Promise<Flow>(resolve => {
      resolveFirst = resolve;
    });
    getFlow.mockImplementation((id: string) =>
      id === 'old-id' ? firstFetch : Promise.resolve(makeFlow({ id: 'new-id', name: 'New flow' }))
    );

    const router = createMemoryRouter([{ path: '/flows/:id', element: <FlowCanvasPage /> }], {
      initialEntries: ['/flows/old-id'],
    });
    render(<RouterProvider router={router} />);

    // Navigate away before the old id's fetch resolves.
    router.navigate('/flows/new-id');
    await waitFor(() => expect(screen.getByTestId('flow-canvas-title')).toHaveValue('New flow'));

    // Now let the stale old-id fetch resolve — it must not clobber the
    // already-rendered new-id state.
    resolveFirst(makeFlow({ id: 'old-id', name: 'Old flow (stale)' }));
    await Promise.resolve();
    await Promise.resolve();

    expect(screen.getByTestId('flow-canvas-title')).toHaveValue('New flow');
    expect(screen.queryByDisplayValue('Old flow (stale)')).not.toBeInTheDocument();
  });

  function renderEditor(id = 'test-id') {
    // The Back button now lives in the shell's dynamic sidebar region
    // (`SidebarContent`), so the outlet + provider must be mounted for it to
    // portal anywhere and be clickable.
    return render(
      <MemoryRouter initialEntries={[`/flows/${id}`]}>
        <SidebarSlotProvider>
          <SidebarSlotOutlet />
          <Routes>
            <Route path="/flows/:id" element={<FlowCanvasPage />} />
            <Route path="/flows" element={<div data-testid="flows-list">Flows list</div>} />
          </Routes>
        </SidebarSlotProvider>
      </MemoryRouter>
    );
  }

  it('persists the live graph via flows_update when Save is clicked', async () => {
    getFlow.mockResolvedValue(makeFlow());
    renderEditor();
    await waitFor(() => expect(screen.getByTestId('flow-canvas')).toBeInTheDocument());

    // Edit the graph (add a node) so it is dirty, then Save.
    // The node palette is the "Manual" tab — hidden by default now the Copilot
    // shows — so switch to it before adding a node.
    fireEvent.click(screen.getByTestId('flow-canvas-legend-toggle'));
    fireEvent.click(screen.getByTestId('flow-palette-item-agent'));
    fireEvent.click(screen.getByTestId('flow-editor-save'));
    // Save (and Run/Discard) open a confirm popup before firing.
    fireEvent.click(screen.getByTestId('flow-action-confirm-accept'));

    await waitFor(() => expect(updateFlow).toHaveBeenCalledTimes(1));
    const [calledId, update] = updateFlow.mock.calls[0];
    expect(calledId).toBe('test-id');
    expect(update.graph.nodes.map((n: { kind: string }) => n.kind).sort()).toEqual([
      'agent',
      'trigger',
    ]);
  });

  it('tells the user when another save landed before the approval check, and reloads on request', async () => {
    getFlow.mockResolvedValue(makeFlow());
    updateFlow.mockResolvedValue(makeFlow({ updated_at: '2026-01-02T00:00:00Z' }));
    getApprovalManifest.mockResolvedValueOnce({
      version: '2026-01-03T00:00:00Z',
      gate_installed: true,
      entries: [],
      missing: [],
    });
    renderEditor();
    await waitFor(() => expect(screen.getByTestId('flow-canvas')).toBeInTheDocument());

    fireEvent.click(screen.getByTestId('flow-canvas-legend-toggle'));
    fireEvent.click(screen.getByTestId('flow-palette-item-agent'));
    fireEvent.click(screen.getByTestId('flow-editor-save'));
    fireEvent.click(screen.getByTestId('flow-action-confirm-accept'));

    await waitFor(() =>
      expect(screen.getByTestId('flow-canvas-changed-after-save')).toBeInTheDocument()
    );
    getFlow.mockClear();
    fireEvent.click(screen.getByTestId('flow-canvas-changed-after-save-reload'));
    await waitFor(() => expect(getFlow).toHaveBeenCalledTimes(1));
  });

  it('clears the changed-after-save warning when a later save checks the revision it saved', async () => {
    getFlow.mockResolvedValue(makeFlow());
    updateFlow.mockResolvedValue(makeFlow({ updated_at: '2026-01-02T00:00:00Z' }));
    const manifest = { gate_installed: true, entries: [], missing: [] };
    getApprovalManifest.mockClear();
    getApprovalManifest
      .mockResolvedValueOnce({ ...manifest, version: '2026-01-03T00:00:00Z' })
      .mockResolvedValueOnce({ ...manifest, version: '2026-01-02T00:00:00Z' });
    renderEditor();
    await waitFor(() => expect(screen.getByTestId('flow-canvas')).toBeInTheDocument());

    fireEvent.click(screen.getByTestId('flow-canvas-legend-toggle'));
    fireEvent.click(screen.getByTestId('flow-palette-item-agent'));
    fireEvent.click(screen.getByTestId('flow-editor-save'));
    fireEvent.click(screen.getByTestId('flow-action-confirm-accept'));
    await waitFor(() =>
      expect(screen.getByTestId('flow-canvas-changed-after-save')).toBeInTheDocument()
    );

    fireEvent.click(screen.getByTestId('flow-palette-item-agent'));
    fireEvent.click(screen.getByTestId('flow-editor-save'));
    fireEvent.click(screen.getByTestId('flow-action-confirm-accept'));
    await waitFor(() => expect(getApprovalManifest).toHaveBeenCalledTimes(2));
    await waitFor(() =>
      expect(screen.queryByTestId('flow-canvas-changed-after-save')).not.toBeInTheDocument()
    );
  });

  // Issue B21: `flows_update` re-validates/normalizes the graph server-side
  // before persisting, so the canonical response can legitimately differ from
  // what the client sent (schema migration, id defaults, etc.). Previously the
  // canvas re-baselined against its OWN pre-save nodes/edges and ignored the
  // response entirely — the canonical shape only ever appeared after a
  // navigate-away-and-back remount refetched it via `flows_get`. Assert the
  // canvas now reflects the SAVE RESPONSE's graph immediately, with no
  // navigation and no remount of `FlowCanvasPage`.
  it('re-syncs the canvas from the flows_update response on save, without a remount (B21)', async () => {
    getFlow.mockResolvedValue(makeFlow());
    // The server "normalizes" the saved graph: it accepts the client's
    // trigger+agent nodes but also injects a third node the client never
    // added (standing in for a server-side migration/default-fill), and
    // renames the trigger. A stale canvas would keep showing only the two
    // client-added nodes named "Start"/"New agent".
    updateFlow.mockResolvedValue(
      makeFlow({
        graph: {
          schema_version: 1,
          id: 'test-id',
          name: 'Daily digest',
          nodes: [
            {
              id: 't',
              kind: 'trigger',
              name: 'Start (normalized)',
              config: {},
              ports: [],
              position: { x: 0, y: 0 },
            },
            {
              id: 'new-agent-0',
              kind: 'agent',
              name: 'New agent',
              config: {},
              ports: [],
              position: { x: 80, y: 80 },
            },
            {
              id: 'server-added',
              kind: 'transform',
              name: 'Server-added node',
              config: {},
              ports: [],
              position: { x: 160, y: 160 },
            },
          ],
          edges: [],
        },
      })
    );
    renderEditor();
    await waitFor(() => expect(screen.getByTestId('flow-canvas')).toBeInTheDocument());

    // The node palette is the "Manual" tab — hidden by default now the Copilot
    // shows — so switch to it before adding a node.
    fireEvent.click(screen.getByTestId('flow-canvas-legend-toggle'));
    fireEvent.click(screen.getByTestId('flow-palette-item-agent'));
    expect(screen.getAllByTestId('flow-node')).toHaveLength(2);

    fireEvent.click(screen.getByTestId('flow-editor-save'));
    // Save (and Run/Discard) open a confirm popup before firing.
    fireEvent.click(screen.getByTestId('flow-action-confirm-accept'));
    await waitFor(() => expect(updateFlow).toHaveBeenCalledTimes(1));

    // The canvas now shows the RESPONSE's three nodes (including the one the
    // client never added and the renamed trigger) — no navigation, no
    // `flows_get` refetch, no remount required.
    await waitFor(() => expect(screen.getAllByTestId('flow-node')).toHaveLength(3));
    expect(screen.getByText('Start (normalized)')).toBeInTheDocument();
    expect(screen.getByText('Server-added node')).toBeInTheDocument();
    // Still the same page/component — proving this wasn't a navigate-away
    // remount refetch in disguise.
    expect(getFlow).toHaveBeenCalledTimes(1);
    expect(screen.getByTestId('flow-canvas-page')).toBeInTheDocument();
  });

  // ---------------------------------------------------------------------------
  // F4/F5 fix: Save/Accept/Reject bump `canvasVersion`, remounting the editable
  // canvas — which previously always reset both the pan/zoom viewport
  // (`fitView` refits on every mount) and the undo history. Fix A threads a
  // `savedViewport` ref (captured via `onViewportChange`, survives the
  // remount) through so a remount can restore pan/zoom instead of losing it;
  // `EditableFlowCanvas` exposes `data-viewport-restored` on its root so this
  // is observable without reaching into React Flow internals. Fix B stops the
  // *redundant* second bump `handleSave` fired on top of Accept's own bump
  // whenever the server echoed the graph back unchanged.
  // ---------------------------------------------------------------------------
  describe('F4/F5: canvas viewport preserved + no redundant remount', () => {
    it('reads as no-viewport-restored on the very first mount', async () => {
      getFlow.mockResolvedValue(makeFlow());
      renderEditor();
      await waitFor(() => expect(screen.getByTestId('flow-canvas')).toBeInTheDocument());

      expect(screen.getByTestId('flow-canvas')).toHaveAttribute('data-viewport-restored', 'false');
    });

    it('restores the captured viewport across a remount triggered by a server-normalized save (B21)', async () => {
      getFlow.mockResolvedValue(makeFlow());
      // Same server-normalization shape as the B21 test above: the response
      // legitimately differs from what was sent, so Fix B still lets the
      // remount-triggering bump through — this test asserts that when a
      // remount DOES happen, the captured viewport survives it via Fix A.
      updateFlow.mockResolvedValue(
        makeFlow({
          graph: {
            schema_version: 1,
            id: 'test-id',
            name: 'Daily digest',
            nodes: [
              {
                id: 't',
                kind: 'trigger',
                name: 'Start (normalized)',
                config: {},
                ports: [],
                position: { x: 0, y: 0 },
              },
              {
                id: 'new-agent-0',
                kind: 'agent',
                name: 'New agent',
                config: {},
                ports: [],
                position: { x: 80, y: 80 },
              },
              {
                id: 'server-added',
                kind: 'transform',
                name: 'Server-added node',
                config: {},
                ports: [],
                position: { x: 160, y: 160 },
              },
            ],
            edges: [],
          },
        })
      );
      renderEditor();
      await waitFor(() => expect(screen.getByTestId('flow-canvas')).toBeInTheDocument());
      expect(screen.getByTestId('flow-canvas')).toHaveAttribute('data-viewport-restored', 'false');

      // Pan the canvas — React Flow's `onViewportChange` fires off a real
      // wheel event on the pane (panOnScroll is on), which is what the host
      // page's `handleViewportChange` captures into the ref that survives the
      // upcoming remount. Wait for the pane's own `.react-flow__viewport`
      // transform to actually change rather than a fixed sleep (scheduler-
      // dependent — React Flow's viewport update isn't synchronous with the
      // wheel event) so the test isn't flaky under slow CI runners.
      const pane = document.querySelector('.react-flow__pane');
      expect(pane).not.toBeNull();
      // jsdom has no layout engine and returns a zero-sized rectangle by
      // default. React Flow deliberately ignores a wheel pan without a
      // measurable viewport, which made this otherwise behavioral test flaky
      // in the Linux coverage container.
      vi.spyOn(pane as Element, 'getBoundingClientRect').mockReturnValue({
        x: 0,
        y: 0,
        width: 800,
        height: 600,
        top: 0,
        right: 800,
        bottom: 600,
        left: 0,
        toJSON: () => ({}),
      });
      const viewportEl = document.querySelector('.react-flow__viewport') as HTMLElement | null;
      expect(viewportEl).not.toBeNull();
      const transformBeforePan = viewportEl?.style.transform;
      fireEvent.wheel(pane as Element, { deltaY: -50, deltaX: 0, clientX: 200, clientY: 200 });
      await waitFor(() => {
        expect(viewportEl?.style.transform).not.toBe(transformBeforePan);
      });

      fireEvent.click(screen.getByTestId('flow-canvas-legend-toggle'));
      fireEvent.click(screen.getByTestId('flow-palette-item-agent'));
      fireEvent.click(screen.getByTestId('flow-editor-save'));
      fireEvent.click(screen.getByTestId('flow-action-confirm-accept'));
      await waitFor(() => expect(updateFlow).toHaveBeenCalledTimes(1));

      // The server-normalized response differs from what was sent, so the
      // canvas remounts (3 nodes, matching the B21 behavior) — and the
      // freshly mounted canvas reads the captured viewport back.
      await waitFor(() => expect(screen.getAllByTestId('flow-node')).toHaveLength(3));
      expect(screen.getByTestId('flow-canvas')).toHaveAttribute('data-viewport-restored', 'true');
    });

    it('accepting a proposal the server echoes back unchanged does not double-remount (no redundant Save-triggered bump)', async () => {
      getFlow.mockResolvedValue(makeFlow({ name: 'Daily digest' }));
      const proposal = makeProposal();
      // The server persists the proposed graph verbatim — no normalization —
      // so `handleSave`'s own bump must be skipped; only Accept's single bump
      // (preview → draft) should remount the canvas.
      updateFlow.mockResolvedValue(makeFlow({ name: 'Daily digest', graph: proposal.graph }));
      copilotPanelProps.current = null;
      renderEditor();
      await waitFor(() => expect(screen.getByTestId('flow-canvas')).toBeInTheDocument());
      await waitFor(() => expect(listFlowConnections).toHaveBeenCalledTimes(1));

      await act(async () => {
        await (copilotPanelProps.current?.onAccept as (p: WorkflowProposal) => Promise<void>)(
          proposal
        );
      });

      await waitFor(() => expect(updateFlow).toHaveBeenCalledTimes(1));
      // Exactly one extra mount for Accept's own preview→draft bump — Fix B's
      // gate on `handleSave`'s bump means the accept-triggered save did NOT
      // fire a second one on top of it.
      expect(listFlowConnections).toHaveBeenCalledTimes(2);
    });
  });

  it('does not prompt when navigating Back with no unsaved changes', async () => {
    getFlow.mockResolvedValue(makeFlow());
    renderEditor();
    await waitFor(() => expect(screen.getByTestId('flow-canvas')).toBeInTheDocument());

    fireEvent.click(screen.getByTestId('flow-canvas-back'));
    // Pristine → straight to the list, no confirmation dialog.
    await waitFor(() => expect(screen.getByTestId('flows-list')).toBeInTheDocument());
    expect(screen.queryByTestId('flow-leave-confirm')).not.toBeInTheDocument();
  });

  it('prompts before leaving when dirty, and discards to navigate away', async () => {
    getFlow.mockResolvedValue(makeFlow());
    renderEditor();
    await waitFor(() => expect(screen.getByTestId('flow-canvas')).toBeInTheDocument());

    // Make it dirty, then click Back — a confirmation dialog blocks navigation.
    // The node palette is the "Manual" tab — hidden by default now the Copilot
    // shows — so switch to it before adding a node.
    fireEvent.click(screen.getByTestId('flow-canvas-legend-toggle'));
    fireEvent.click(screen.getByTestId('flow-palette-item-agent'));
    fireEvent.click(screen.getByTestId('flow-canvas-back'));
    expect(screen.getByTestId('flow-leave-confirm')).toBeInTheDocument();
    expect(screen.queryByTestId('flows-list')).not.toBeInTheDocument();

    // Staying dismisses the dialog and keeps the editor mounted.
    fireEvent.click(screen.getByTestId('flow-leave-stay'));
    expect(screen.queryByTestId('flow-leave-confirm')).not.toBeInTheDocument();
    expect(screen.getByTestId('flow-canvas')).toBeInTheDocument();

    // Re-open the prompt and confirm leaving → navigates to the list.
    fireEvent.click(screen.getByTestId('flow-canvas-back'));
    fireEvent.click(screen.getByTestId('flow-leave-discard'));
    await waitFor(() => expect(screen.getByTestId('flows-list')).toBeInTheDocument());
  });

  // -------------------------------------------------------------------------
  // Draft canvas (Phase 4e) — the chat "Open in canvas" action lands here with
  // the proposed graph in router state. Opening it must NEVER persist.
  // -------------------------------------------------------------------------
  const draftGraph = {
    schema_version: 1,
    name: 'Proposed flow',
    nodes: [
      { id: 't', kind: 'trigger', name: 'Start', config: {}, ports: [], position: { x: 0, y: 0 } },
    ],
    edges: [],
  };

  function renderDraft(state: unknown) {
    return render(
      <MemoryRouter initialEntries={[{ pathname: '/flows/draft', state }]}>
        <Routes>
          <Route path="/flows/draft" element={<FlowCanvasDraftPage />} />
          <Route path="/flows/:id" element={<FlowCanvasPage />} />
          <Route path="/flows" element={<div data-testid="flows-list">Flows list</div>} />
        </Routes>
      </MemoryRouter>
    );
  }

  it('renders the draft canvas from router state without fetching or persisting', async () => {
    renderDraft({ name: 'Proposed flow', graph: draftGraph, requireApproval: true });

    await waitFor(() => expect(screen.getByTestId('flow-canvas')).toBeInTheDocument());
    expect(screen.getByTestId('flow-canvas-title')).toHaveValue('Proposed flow');
    // A draft is not fetched, is not runnable, and has persisted nothing.
    expect(getFlow).not.toHaveBeenCalled();
    expect(createFlow).not.toHaveBeenCalled();
    expect(updateFlow).not.toHaveBeenCalled();
    expect(screen.queryByTestId('flow-canvas-run')).not.toBeInTheDocument();
  });

  it('creates (never updates) the flow when a draft is saved', async () => {
    renderDraft({ name: 'Proposed flow', graph: draftGraph, requireApproval: true });
    await waitFor(() => expect(screen.getByTestId('flow-canvas')).toBeInTheDocument());

    // Edit to make it dirty, then Save → the single persistence gate fires
    // `flows_create` (with the require-approval flag), not `flows_update`.
    // The node palette is the "Manual" tab — hidden by default now the Copilot
    // shows — so switch to it before adding a node.
    fireEvent.click(screen.getByTestId('flow-canvas-legend-toggle'));
    fireEvent.click(screen.getByTestId('flow-palette-item-agent'));
    fireEvent.click(screen.getByTestId('flow-editor-save'));
    // Save (and Run/Discard) open a confirm popup before firing.
    fireEvent.click(screen.getByTestId('flow-action-confirm-accept'));

    await waitFor(() => expect(createFlow).toHaveBeenCalledTimes(1));
    const [name, graph, requireApproval] = createFlow.mock.calls[0];
    expect(name).toBe('Proposed flow');
    expect(requireApproval).toBe(true);
    expect(graph.nodes.map((n: { kind: string }) => n.kind).sort()).toEqual(['agent', 'trigger']);
    expect(updateFlow).not.toHaveBeenCalled();
  });

  it('shows an empty state when the draft route is hit with no draft in state', () => {
    renderDraft(null);
    expect(screen.getByTestId('flow-canvas-draft-missing')).toBeInTheDocument();
    expect(screen.queryByTestId('flow-canvas')).not.toBeInTheDocument();
  });
});

describe('FlowCanvasPage side panel switching', () => {
  beforeEach(() => {
    getFlow.mockReset();
    updateFlow.mockReset();
    createFlow.mockReset();
    validateFlow.mockReset();
    listFlowConnections.mockReset();
    runFlowDetached.mockReset();
    setFlowEnabled.mockReset();
    listFlowRuns.mockReset();
    validateFlow.mockResolvedValue({ valid: true, errors: [], warnings: [] });
    listFlowConnections.mockResolvedValue([]);
    listFlowRuns.mockResolvedValue([]);
    socketHandlers.clear();
    socketOn.mockClear();
    socketOff.mockClear();
  });

  function renderEditor(id = 'test-id') {
    return render(
      <MemoryRouter initialEntries={[`/flows/${id}`]}>
        <SidebarSlotProvider>
          <SidebarSlotOutlet />
          <Routes>
            <Route path="/flows/:id" element={<FlowCanvasPage />} />
            <Route path="/flows" element={<div data-testid="flows-list">Flows list</div>} />
          </Routes>
        </SidebarSlotProvider>
      </MemoryRouter>
    );
  }

  it('opens with the Copilot tab shown by default', async () => {
    getFlow.mockResolvedValue(makeFlow());
    renderEditor();
    await waitFor(() => expect(screen.getByTestId('flow-canvas')).toBeInTheDocument());

    expect(screen.getByTestId('flow-canvas-side-panel')).toBeInTheDocument();
    expect(screen.getByTestId('stub-copilot-panel')).toBeInTheDocument();
    expect(screen.getByTestId('flow-canvas-copilot-toggle')).toHaveAttribute('data-state', 'on');
  });

  it('switches to Manual (the node palette) via the toggle', async () => {
    getFlow.mockResolvedValue(makeFlow());
    renderEditor();
    await waitFor(() => expect(screen.getByTestId('flow-canvas')).toBeInTheDocument());

    fireEvent.click(screen.getByTestId('flow-canvas-legend-toggle'));

    expect(screen.getByTestId('flow-node-palette')).toBeInTheDocument();
    expect(screen.queryByTestId('stub-copilot-panel')).not.toBeInTheDocument();
    expect(screen.getByTestId('flow-canvas-legend-toggle')).toHaveAttribute('data-state', 'on');
  });

  it('closes the side panel and shows the open-panel button on the canvas toolbar', async () => {
    getFlow.mockResolvedValue(makeFlow());
    renderEditor();
    await waitFor(() => expect(screen.getByTestId('flow-canvas')).toBeInTheDocument());

    fireEvent.click(screen.getByTestId('flow-canvas-close-panel'));

    expect(screen.queryByTestId('flow-canvas-side-panel')).not.toBeInTheDocument();
    expect(screen.getByTestId('flow-canvas-open-panel')).toBeInTheDocument();
  });

  it("reopens the side panel (back to Copilot) from the toolbar's open-panel button", async () => {
    getFlow.mockResolvedValue(makeFlow());
    renderEditor();
    await waitFor(() => expect(screen.getByTestId('flow-canvas')).toBeInTheDocument());

    fireEvent.click(screen.getByTestId('flow-canvas-close-panel'));
    fireEvent.click(screen.getByTestId('flow-canvas-open-panel'));

    expect(screen.getByTestId('flow-canvas-side-panel')).toBeInTheDocument();
    expect(screen.getByTestId('stub-copilot-panel')).toBeInTheDocument();
  });

  it('selecting a run in the runs sidebar opens the Run tab in the side panel', async () => {
    getFlow.mockResolvedValue(makeFlow());
    listFlowRuns.mockResolvedValue([
      {
        id: 'run-1',
        flow_id: 'test-id',
        thread_id: 'run-1',
        status: 'completed',
        started_at: '2026-01-01T00:00:00Z',
        finished_at: '2026-01-01T00:05:00Z',
        steps: [],
        pending_approvals: [],
      },
    ]);
    renderEditor();
    await waitFor(() => expect(screen.getByTestId('flow-canvas')).toBeInTheDocument());

    const runRow = await screen.findByTestId('flow-runs-sidebar-run-run-1');
    fireEvent.click(runRow);

    expect(screen.getByTestId('flow-canvas-run-toggle')).toHaveAttribute('data-state', 'on');
    expect(screen.getByTestId('flow-run-inspector-panel')).toBeInTheDocument();
    // The run panel replaces the copilot — only one side-panel body at a time.
    expect(screen.queryByTestId('stub-copilot-panel')).not.toBeInTheDocument();
  });
});

describe('isPlaceholderTitle', () => {
  it('treats an empty or whitespace-only title as a placeholder', () => {
    expect(isPlaceholderTitle('', 'New workflow')).toBe(true);
    expect(isPlaceholderTitle('   ', 'New workflow')).toBe(true);
  });

  it('treats the localized generic placeholder as a placeholder', () => {
    expect(isPlaceholderTitle('New workflow', 'New workflow')).toBe(true);
    expect(isPlaceholderTitle('  New workflow  ', 'New workflow')).toBe(true);
  });

  it('does not treat a user-chosen or description-derived name as a placeholder', () => {
    expect(isPlaceholderTitle('My flow', 'New workflow')).toBe(false);
    expect(isPlaceholderTitle('Standup reminder', 'New workflow')).toBe(false);
  });
});

describe('formatRunError', () => {
  it('strips repeated nested "<word> error: " wrapper prefixes down to the innermost tail', () => {
    expect(
      formatRunError(
        'capability error: graph error: capability error: code node exited non-zero (timed_out=false):'
      )
    ).toBe('code node exited non-zero (timed_out=false)');
  });

  it('leaves a message with no wrapper prefix unchanged', () => {
    expect(formatRunError('flow has no trigger node')).toBe('flow has no trigger node');
  });

  it('drops a bare trailing colon left over from a single, unstripped wrapper label', () => {
    expect(formatRunError('capability error:')).toBe('capability error');
  });

  it('falls back to the original message rather than returning an empty string', () => {
    expect(formatRunError(':')).toBe(':');
  });
});

// -----------------------------------------------------------------------------
// Copilot proposal name adoption — accepting a `propose_workflow` proposal
// carries a top-level `name` the canvas previously dropped, leaving the flow
// titled the generic placeholder even when the agent proposed a real name.
// -----------------------------------------------------------------------------
function makeProposal(overrides: Partial<WorkflowProposal> = {}): WorkflowProposal {
  return {
    name: 'Standup reminder',
    graph: {
      schema_version: 1,
      name: 'Standup reminder',
      nodes: [
        {
          id: 't',
          kind: 'trigger',
          name: 'Start',
          config: {},
          ports: [],
          position: { x: 0, y: 0 },
        },
        {
          id: 'a',
          kind: 'agent',
          name: 'Send reminder',
          config: {},
          ports: [],
          position: { x: 80, y: 80 },
        },
      ],
      edges: [],
    },
    requireApproval: false,
    summary: { trigger: 'manual', steps: [] },
    ...overrides,
  };
}

describe('FlowCanvasPage copilot proposal name adoption', () => {
  beforeEach(() => {
    copilotPanelProps.current = null;
    getFlow.mockReset();
    updateFlow.mockReset();
    createFlow.mockReset();
    validateFlow.mockReset();
    listFlowConnections.mockReset();
    setFlowEnabled.mockReset();
    validateFlow.mockResolvedValue({ valid: true, errors: [], warnings: [] });
    listFlowConnections.mockResolvedValue([]);
    // Accept now persists immediately (review + save in one step, see
    // `handleAcceptProposal`) — default every test to a successful save so
    // tests that only care about the title/name adoption aren't tripped up
    // by an unmocked (`undefined`-resolving) `updateFlow`/`createFlow`.
    updateFlow.mockResolvedValue(makeFlow());
    createFlow.mockResolvedValue(makeFlow({ id: 'created-id' }));
    setFlowEnabled.mockResolvedValue(makeFlow({ enabled: true }));
  });

  function renderEditor(id = 'test-id') {
    // The Back button now lives in the shell's dynamic sidebar region
    // (`SidebarContent`), so the outlet + provider must be mounted for it to
    // portal anywhere and be clickable.
    return render(
      <MemoryRouter initialEntries={[`/flows/${id}`]}>
        <SidebarSlotProvider>
          <SidebarSlotOutlet />
          <Routes>
            <Route path="/flows/:id" element={<FlowCanvasPage />} />
            <Route path="/flows" element={<div data-testid="flows-list">Flows list</div>} />
          </Routes>
        </SidebarSlotProvider>
      </MemoryRouter>
    );
  }

  // `handleAcceptProposal` is async (it awaits the persist call) — drive it
  // through `act(async () => …)` so React flushes every state update the
  // resulting save produces before the test asserts on them. `opts` mirrors
  // the copilot panel's own "Save & enable" call (PR1) — omitted for a plain
  // Accept & save, `{ enable: true }` for the enable path.
  function acceptProposal(
    proposal: WorkflowProposal = makeProposal(),
    opts?: { enable?: boolean }
  ) {
    return act(async () => {
      await (
        copilotPanelProps.current?.onAccept as (
          p: WorkflowProposal,
          opts?: { enable?: boolean }
        ) => Promise<void>
      )(proposal, opts);
    });
  }

  it('adopts the proposal name when the title is the generic placeholder', async () => {
    getFlow.mockResolvedValue(makeFlow({ name: 'New workflow' }));
    updateFlow.mockResolvedValue(makeFlow({ name: 'Standup reminder' }));
    renderEditor();
    await waitFor(() => expect(screen.getByTestId('flow-canvas')).toBeInTheDocument());
    expect(screen.getByTestId('flow-canvas-title')).toHaveValue('New workflow');

    await acceptProposal();

    expect(screen.getByTestId('flow-canvas-title')).toHaveValue('Standup reminder');
  });

  it('adopts the proposal name when the title is blank', async () => {
    getFlow.mockResolvedValue(makeFlow({ name: '' }));
    updateFlow.mockResolvedValue(makeFlow({ name: 'Standup reminder' }));
    renderEditor();
    await waitFor(() => expect(screen.getByTestId('flow-canvas')).toBeInTheDocument());

    await acceptProposal();

    expect(screen.getByTestId('flow-canvas-title')).toHaveValue('Standup reminder');
  });

  it('does not clobber a user-set title when accepting a proposal', async () => {
    getFlow.mockResolvedValue(makeFlow({ name: 'My flow' }));
    // The name is unchanged by this accept, so the accept-triggered save's
    // response echoes it back unchanged too — matching a real server, which
    // only touches `name` when it's part of the update payload.
    updateFlow.mockResolvedValue(makeFlow({ name: 'My flow' }));
    renderEditor();
    await waitFor(() => expect(screen.getByTestId('flow-canvas')).toBeInTheDocument());

    await acceptProposal();

    expect(screen.getByTestId('flow-canvas-title')).toHaveValue('My flow');
  });

  // Regression (CodeRabbit on #4886): the committed `name` only updates on
  // blur/Enter (`commitRename`), so while the user is still typing a custom
  // title the committed `name` can read as the stale placeholder even though
  // the visible input already holds real user input. Adoption must check the
  // VISIBLE `titleDraft`, or it clobbers in-progress typing.
  it('does not clobber an in-progress (uncommitted) title edit when accepting a proposal', async () => {
    getFlow.mockResolvedValue(makeFlow({ name: 'New workflow' }));
    // The uncommitted edit never reaches `name`, so the accept-triggered
    // save's payload/response name is unchanged from the loaded flow.
    updateFlow.mockResolvedValue(makeFlow({ name: 'New workflow' }));
    renderEditor();
    await waitFor(() => expect(screen.getByTestId('flow-canvas')).toBeInTheDocument());

    // User is mid-typing a custom title — not yet committed via blur/Enter.
    fireEvent.change(screen.getByTestId('flow-canvas-title'), {
      target: { value: 'My in-progress title' },
    });
    expect(screen.getByTestId('flow-canvas-title')).toHaveValue('My in-progress title');

    await acceptProposal();

    expect(screen.getByTestId('flow-canvas-title')).toHaveValue('My in-progress title');
  });

  it('Accept on an existing flow fires updateFlow(flowId, { graph, name }) immediately, with no separate Save click', async () => {
    getFlow.mockResolvedValue(makeFlow({ name: 'New workflow' }));
    updateFlow.mockResolvedValue(makeFlow({ name: 'Standup reminder' }));
    renderEditor();
    await waitFor(() => expect(screen.getByTestId('flow-canvas')).toBeInTheDocument());

    await acceptProposal();

    expect(updateFlow).toHaveBeenCalledTimes(1);
    const [calledId, update] = updateFlow.mock.calls[0];
    expect(calledId).toBe('test-id');
    expect(update.name).toBe('Standup reminder');
    expect(update.graph).toBeDefined();
    // The accept-triggered save re-syncs the canvas from the response and
    // clears the dirty baseline — no lingering "Unsaved changes" badge, and
    // no manual Save click was fired to get here.
    expect(screen.queryByTestId('flow-editor-dirty')).not.toBeInTheDocument();
  });

  // Regression (CodeRabbit on #4886): accepting a proposal that changes only
  // the top-level `name` (graph unchanged) previously left the editor's dirty
  // state false — since the graph-only diff saw no change — so Save stayed
  // disabled and the adopted title could never be persisted. Accept now saves
  // immediately regardless of dirty tracking, so this asserts the
  // accept-triggered save still fires — and carries the adopted name — even
  // when the graph itself didn't change.
  it('persists a name-only accepted proposal (graph unchanged) via the accept-triggered save', async () => {
    const flow = makeFlow({ name: 'New workflow' });
    getFlow.mockResolvedValue(flow);
    updateFlow.mockResolvedValue(makeFlow({ name: 'Standup reminder' }));
    renderEditor();
    await waitFor(() => expect(screen.getByTestId('flow-canvas')).toBeInTheDocument());

    // Clean on load.
    expect(screen.queryByTestId('flow-editor-dirty')).not.toBeInTheDocument();

    await acceptProposal(makeProposal({ name: 'Standup reminder', graph: flow.graph }));

    await waitFor(() =>
      expect(screen.getByTestId('flow-canvas-title')).toHaveValue('Standup reminder')
    );
    expect(updateFlow).toHaveBeenCalledTimes(1);
    const [, update] = updateFlow.mock.calls[0];
    expect(update.name).toBe('Standup reminder');
  });

  // Regression (CodeRabbit on #4886): when the backend returns a name that
  // differs from what was submitted (server-side normalization), the title
  // input must re-sync to the persisted value too — not just the committed
  // `name` — or the stale draft can be resubmitted verbatim on a later blur.
  // Covers F2: `handleSave` re-syncing both `name` and `titleDraft` from the
  // server response name.
  it('re-syncs titleDraft from the persisted response name on the accept-triggered save', async () => {
    getFlow.mockResolvedValue(makeFlow({ name: 'New workflow' }));
    updateFlow.mockResolvedValue(makeFlow({ name: 'Standup Reminder (normalized)' }));
    renderEditor();
    await waitFor(() => expect(screen.getByTestId('flow-canvas')).toBeInTheDocument());

    await acceptProposal();

    // The visible input (`titleDraft`) must reflect the server-normalized
    // name, not just the committed `name` — otherwise a later blur would
    // resubmit the stale, pre-normalization value.
    await waitFor(() =>
      expect(screen.getByTestId('flow-canvas-title')).toHaveValue('Standup Reminder (normalized)')
    );
    expect(updateFlow).toHaveBeenCalledTimes(1);
  });

  // Regression for the CodeRabbit finding: the accepted PROPOSAL's own
  // `requireApproval` policy must reach `createFlow`, not the draft route's
  // pre-existing value — otherwise Accept would silently keep the old canvas
  // policy instead of the one the agent proposed. Route state deliberately
  // uses the OPPOSITE value from the proposal so a test that reads the
  // route's value (the pre-fix bug) fails loudly instead of passing by
  // coincidence.
  it('Accept on a draft canvas fires createFlow(name, graph, requireApproval) using the PROPOSAL policy and navigates to /flows/<id>', async () => {
    createFlow.mockResolvedValue(makeFlow({ id: 'created-id', name: 'Standup reminder' }));
    getFlow.mockResolvedValue(makeFlow({ id: 'created-id', name: 'Standup reminder' }));
    render(
      <MemoryRouter
        initialEntries={[
          {
            pathname: '/flows/draft',
            state: {
              name: 'New workflow',
              graph: {
                schema_version: 1,
                name: 'New workflow',
                nodes: [
                  {
                    id: 't',
                    kind: 'trigger',
                    name: 'Start',
                    config: {},
                    ports: [],
                    position: { x: 0, y: 0 },
                  },
                ],
                edges: [],
              },
              // Route (pre-existing draft) policy is FALSE — the opposite of
              // the proposal below — so the assertion can't pass by both
              // values coincidentally matching.
              requireApproval: false,
            },
          },
        ]}>
        <Routes>
          <Route path="/flows/draft" element={<FlowCanvasDraftPage />} />
          <Route path="/flows/:id" element={<FlowCanvasPage />} />
        </Routes>
      </MemoryRouter>
    );
    await waitFor(() => expect(screen.getByTestId('flow-canvas')).toBeInTheDocument());
    expect(screen.getByTestId('flow-canvas-title')).toHaveValue('New workflow');

    // Proposal policy is TRUE — must be what reaches `createFlow`.
    await acceptProposal(makeProposal({ requireApproval: true }));

    expect(createFlow).toHaveBeenCalledTimes(1);
    const [name, graph, requireApproval] = createFlow.mock.calls[0];
    expect(name).toBe('Standup reminder');
    expect(graph).toBeDefined();
    expect(requireApproval).toBe(true);
    expect(updateFlow).not.toHaveBeenCalled();

    // `handleSave`'s draft-create path replaces into the new flow's canonical
    // route — Accept alone drives that navigation, matching what a manual
    // Save click right after Accept used to require.
    await waitFor(() => expect(getFlow).toHaveBeenCalledWith('created-id'));
  });

  it('Accept on a saved flow fires updateFlow with the PROPOSAL requireApproval policy', async () => {
    // The loaded flow's persisted policy is FALSE; the accepted proposal's
    // is TRUE — the update payload must carry the proposal's value, not
    // silently keep the flow's current one.
    getFlow.mockResolvedValue(makeFlow({ require_approval: false }));
    updateFlow.mockResolvedValue(makeFlow({ require_approval: true }));
    renderEditor();
    await waitFor(() => expect(screen.getByTestId('flow-canvas')).toBeInTheDocument());

    await acceptProposal(makeProposal({ requireApproval: true }));

    expect(updateFlow).toHaveBeenCalledTimes(1);
    expect(updateFlow).toHaveBeenCalledWith(
      'test-id',
      expect.objectContaining({ requireApproval: true })
    );
  });

  it('tracks the last saved approval policy so a later proposal back to the loaded value shows as a change', async () => {
    getFlow.mockResolvedValue(makeFlow({ require_approval: false }));
    updateFlow.mockResolvedValue(makeFlow({ require_approval: true }));
    renderEditor();
    await waitFor(() => expect(screen.getByTestId('flow-canvas')).toBeInTheDocument());
    expect(copilotPanelProps.current?.flowRequireApproval).toBe(false);

    await acceptProposal(makeProposal({ requireApproval: true }));

    await waitFor(() => expect(copilotPanelProps.current?.flowRequireApproval).toBe(true));
  });

  it('tracks the approval policy the core saved, not the one the proposal asked for', async () => {
    getFlow.mockResolvedValue(makeFlow({ require_approval: true }));
    // The core keeps approval on for a flow with an outbound step.
    updateFlow.mockResolvedValue(makeFlow({ require_approval: true }));
    renderEditor();
    await waitFor(() => expect(screen.getByTestId('flow-canvas')).toBeInTheDocument());

    await acceptProposal(makeProposal({ requireApproval: false }));

    await waitFor(() =>
      expect(updateFlow).toHaveBeenCalledWith(
        'test-id',
        expect.objectContaining({ requireApproval: false })
      )
    );
    await waitFor(() => expect(copilotPanelProps.current?.flowRequireApproval).toBe(true));
  });

  it('tells the copilot panel whether Accept will adopt the proposed name', async () => {
    getFlow.mockResolvedValue(makeFlow({ name: 'My flow' }));
    renderEditor();
    await waitFor(() => expect(screen.getByTestId('flow-canvas')).toBeInTheDocument());
    expect(copilotPanelProps.current?.proposalAdoptsName).toBe(false);
  });

  it('tells the copilot panel Accept will adopt the proposed name for a placeholder title', async () => {
    getFlow.mockResolvedValue(makeFlow({ name: 'New workflow' }));
    renderEditor();
    await waitFor(() => expect(screen.getByTestId('flow-canvas')).toBeInTheDocument());
    expect(copilotPanelProps.current?.proposalAdoptsName).toBe(true);
  });

  // Regression test for the review finding (F1, HIGH): `handleAcceptProposal`
  // used to swallow a failed accept-triggered save (log + no rethrow), so
  // `onAccept` always resolved — the copilot panel's `clearProposal()` always
  // ran, and the proposal card silently vanished on a real save failure with
  // no way to retry (its own catch branch was dead code). This test fails
  // without the rethrow (the promise resolves instead of rejecting) and
  // passes with it.
  it('rethrows an accept-triggered save failure so the caller can leave the proposal visible for retry', async () => {
    getFlow.mockResolvedValue(makeFlow({ name: 'My flow' }));
    updateFlow.mockRejectedValue(new Error('network unreachable'));
    renderEditor();
    await waitFor(() => expect(screen.getByTestId('flow-canvas')).toBeInTheDocument());
    expect(screen.queryByTestId('flow-editor-dirty')).not.toBeInTheDocument();

    // Catch INSIDE `act()` (rather than via `expect(...).rejects`, which lets
    // the rejection escape the `act()` scope unhandled) so React still
    // flushes the synchronous draft/preview updates `handleAcceptProposal`
    // makes before the failed `await handleSave(...)` — otherwise the
    // assertions below would race an incomplete render.
    let caughtErr: unknown;
    await act(async () => {
      try {
        await (copilotPanelProps.current?.onAccept as (p: WorkflowProposal) => Promise<void>)(
          makeProposal()
        );
      } catch (err) {
        caughtErr = err;
      }
    });

    // This is the fix under test: without the rethrow, `caughtErr` stays
    // `undefined` and this assertion fails.
    expect(caughtErr).toBeInstanceOf(Error);
    expect((caughtErr as Error).message).toBe('network unreachable');

    // The proposed graph is handed to the failing save attempt before it is
    // rethrown. Assert that direct contract rather than the canvas node count:
    // the canvas may remount while its failed-save state settles, and that
    // rendering detail is not what keeps the proposal available for retry.
    expect(updateFlow).toHaveBeenCalledTimes(1);
    expect((updateFlow.mock.calls[0][1].graph as WorkflowGraph).nodes).toHaveLength(2);

    // The draft remains dirty, with the header Save button enabled as the
    // manual retry — matching what `WorkflowCopilotPanel`'s own catch branch
    // (which skips `clearProposal()` on rejection) relies on to keep the card
    // visible.
    //
    // These three assertions land on state derived from the REMOUNTED canvas
    // (`handleAcceptProposal` bumps `canvasVersion`, which changes the
    // `<FlowCanvas key=...>` and forces a fresh child mount) — its own
    // mount-time effects (`onDirtyChange`/`onSaveMetaChange`) can settle on a
    // later microtask/effect flush than the outer `act()` above guarantees,
    // so poll via `waitFor` instead of asserting immediately (this was
    // observed to occasionally race in CI).
    await waitFor(() => expect(screen.getByTestId('flow-editor-dirty')).toBeInTheDocument());
    await waitFor(() => expect(screen.getByTestId('flow-editor-save')).not.toBeDisabled());
  });

  // PR1 — "Save & enable": `handleAcceptProposal`'s `opts.enable` follow-up.
  describe('Save & enable (PR1)', () => {
    it('calls setFlowEnabled(flowId, true) after a successful save on an existing flow', async () => {
      getFlow.mockResolvedValue(makeFlow({ id: 'test-id', enabled: false }));
      updateFlow.mockResolvedValue(makeFlow({ id: 'test-id', enabled: false }));
      renderEditor();
      await waitFor(() => expect(screen.getByTestId('flow-canvas')).toBeInTheDocument());

      await acceptProposal(makeProposal(), { enable: true });

      expect(updateFlow).toHaveBeenCalledTimes(1);
      expect(setFlowEnabled).toHaveBeenCalledTimes(1);
      expect(setFlowEnabled).toHaveBeenCalledWith('test-id', true, '2026-01-01T00:00:00Z');
    });

    it('calls setFlowEnabled with the newly-created id on a draft', async () => {
      createFlow.mockResolvedValue(makeFlow({ id: 'created-id', name: 'Standup reminder' }));
      getFlow.mockResolvedValue(makeFlow({ id: 'created-id', name: 'Standup reminder' }));
      render(
        <MemoryRouter
          initialEntries={[
            {
              pathname: '/flows/draft',
              state: {
                name: 'New workflow',
                graph: {
                  schema_version: 1,
                  name: 'New workflow',
                  nodes: [
                    {
                      id: 't',
                      kind: 'trigger',
                      name: 'Start',
                      config: {},
                      ports: [],
                      position: { x: 0, y: 0 },
                    },
                  ],
                  edges: [],
                },
                requireApproval: false,
              },
            },
          ]}>
          <Routes>
            <Route path="/flows/draft" element={<FlowCanvasDraftPage />} />
            <Route path="/flows/:id" element={<FlowCanvasPage />} />
          </Routes>
        </MemoryRouter>
      );
      await waitFor(() => expect(screen.getByTestId('flow-canvas')).toBeInTheDocument());

      await acceptProposal(makeProposal(), { enable: true });

      expect(createFlow).toHaveBeenCalledTimes(1);
      await waitFor(() => expect(setFlowEnabled).toHaveBeenCalledTimes(1));
      expect(setFlowEnabled).toHaveBeenCalledWith('created-id', true, '2026-01-01T00:00:00Z');
    });

    it('on a draft "Save & enable", runs enable BEFORE navigating, and swallows an enable failure (flow saved, armed from its own page)', async () => {
      createFlow.mockResolvedValue(makeFlow({ id: 'created-id', name: 'Standup reminder' }));
      getFlow.mockResolvedValue(makeFlow({ id: 'created-id', name: 'Standup reminder' }));
      setFlowEnabled.mockRejectedValue(new Error('enable rpc failed'));
      render(
        <MemoryRouter
          initialEntries={[
            {
              pathname: '/flows/draft',
              state: {
                name: 'New workflow',
                graph: {
                  schema_version: 1,
                  name: 'New workflow',
                  nodes: [
                    {
                      id: 't',
                      kind: 'trigger',
                      name: 'Start',
                      config: {},
                      ports: [],
                      position: { x: 0, y: 0 },
                    },
                  ],
                  edges: [],
                },
                requireApproval: false,
              },
            },
          ]}>
          <Routes>
            <Route path="/flows/draft" element={<FlowCanvasDraftPage />} />
            <Route path="/flows/:id" element={<FlowCanvasPage />} />
          </Routes>
        </MemoryRouter>
      );
      await waitFor(() => expect(screen.getByTestId('flow-canvas')).toBeInTheDocument());

      let caughtErr: unknown;
      await act(async () => {
        try {
          await (
            copilotPanelProps.current?.onAccept as (
              p: WorkflowProposal,
              opts?: { enable?: boolean }
            ) => Promise<void>
          )(makeProposal(), { enable: true });
        } catch (err) {
          caughtErr = err;
        }
      });

      // On a draft the create succeeds first, so the enable is attempted
      // BEFORE the deferred navigation (the whole point of the fix — otherwise
      // navigate would unmount this page and the enable RPC would resolve
      // against a dead component). And because the flow IS saved, a draft
      // enable failure must NOT rethrow: rethrowing would strand the user on
      // the draft and a retry would create a DUPLICATE flow. Instead we
      // navigate to the real flow and let the user arm it there. (Contrast the
      // existing-flow rethrow test above, which keeps the proposal for retry.)
      expect(createFlow).toHaveBeenCalledTimes(1);
      await waitFor(() =>
        expect(setFlowEnabled).toHaveBeenCalledWith('created-id', true, '2026-01-01T00:00:00Z')
      );
      expect(caughtErr).toBeUndefined();
      // Navigation to the real flow happened afterward (its page fetches it).
      await waitFor(() => expect(getFlow).toHaveBeenCalledWith('created-id'));
    });

    it('does NOT call setFlowEnabled for a plain Accept & save (no opts)', async () => {
      getFlow.mockResolvedValue(makeFlow({ id: 'test-id' }));
      renderEditor();
      await waitFor(() => expect(screen.getByTestId('flow-canvas')).toBeInTheDocument());

      await acceptProposal();

      expect(updateFlow).toHaveBeenCalledTimes(1);
      expect(setFlowEnabled).not.toHaveBeenCalled();
    });

    it('rethrows an enable failure after a successful save, so the saved flow is not lost and the caller can retry', async () => {
      getFlow.mockResolvedValue(makeFlow({ id: 'test-id' }));
      updateFlow.mockResolvedValue(makeFlow({ id: 'test-id' }));
      setFlowEnabled.mockRejectedValue(new Error('enable rpc failed'));
      renderEditor();
      await waitFor(() => expect(screen.getByTestId('flow-canvas')).toBeInTheDocument());

      let caughtErr: unknown;
      await act(async () => {
        try {
          await (
            copilotPanelProps.current?.onAccept as (
              p: WorkflowProposal,
              opts?: { enable?: boolean }
            ) => Promise<void>
          )(makeProposal(), { enable: true });
        } catch (err) {
          caughtErr = err;
        }
      });

      // The save itself succeeded — `updateFlow` was called and resolved —
      // only the follow-up enable call failed. Rethrowing lets the copilot
      // panel's own catch branch skip `clearProposal()`, keeping the card
      // visible for retry (matching the plain-save failure contract).
      expect(updateFlow).toHaveBeenCalledTimes(1);
      expect(setFlowEnabled).toHaveBeenCalledTimes(1);
      expect(caughtErr).toBeInstanceOf(Error);
      expect((caughtErr as Error).message).toBe('enable rpc failed');
    });
  });
});

describe('FlowCanvasPage copilot proposal review overlay', () => {
  beforeEach(() => {
    copilotPanelProps.current = null;
    getFlow.mockReset();
    validateFlow.mockReset();
    listFlowConnections.mockReset();
    validateFlow.mockResolvedValue({ valid: true, errors: [], warnings: [] });
    listFlowConnections.mockResolvedValue([]);
  });

  it('marks a step the proposal rewrites under the same id', async () => {
    const proposal = makeProposal();
    const proposed = proposal.graph as WorkflowGraph;
    const saved: WorkflowGraph = {
      ...proposed,
      nodes: proposed.nodes.map(n =>
        n.id === 'a' ? { ...n, config: { prompt: 'Summarise the inbox' } } : n
      ),
    };
    getFlow.mockResolvedValue(makeFlow({ graph: saved, require_approval: true }));
    const { container } = render(
      <MemoryRouter initialEntries={['/flows/test-id']}>
        <SidebarSlotProvider>
          <SidebarSlotOutlet />
          <Routes>
            <Route path="/flows/:id" element={<FlowCanvasPage />} />
          </Routes>
        </SidebarSlotProvider>
      </MemoryRouter>
    );
    await waitFor(() => expect(screen.getByTestId('flow-canvas')).toBeInTheDocument());
    await waitFor(() => expect(copilotPanelProps.current).not.toBeNull());
    expect(container.querySelector('.flow-node-changed')).toBeNull();

    act(() => {
      (copilotPanelProps.current?.onProposal as (p: WorkflowProposal) => void)(proposal);
    });

    await waitFor(() =>
      expect(container.querySelector('.react-flow__node.flow-node-changed')).not.toBeNull()
    );
    expect(container.querySelectorAll('.flow-node-changed')).toHaveLength(1);
    expect(container.querySelector('.flow-node-added')).toBeNull();
  });
});

describe('asCopilotBuildSeed', () => {
  it('accepts a copilotBuild state with a non-empty description', () => {
    expect(asCopilotBuildSeed({ copilotBuild: { description: 'digest my Slack' } })).toEqual({
      description: 'digest my Slack',
    });
  });

  it('carries chatFirst only when explicitly true (Start building path)', () => {
    expect(
      asCopilotBuildSeed({ copilotBuild: { description: 'digest my Slack', chatFirst: true } })
    ).toEqual({ description: 'digest my Slack', chatFirst: true });
    // A falsey/absent chatFirst yields a bare seed — no drift on the Build path.
    expect(
      asCopilotBuildSeed({ copilotBuild: { description: 'digest my Slack', chatFirst: false } })
    ).toEqual({ description: 'digest my Slack' });
  });

  it('rejects missing, malformed, or blank seeds', () => {
    expect(asCopilotBuildSeed(null)).toBeNull();
    expect(asCopilotBuildSeed({})).toBeNull();
    expect(asCopilotBuildSeed({ copilotBuild: 'digest' })).toBeNull();
    expect(asCopilotBuildSeed({ copilotBuild: { description: 42 } })).toBeNull();
    expect(asCopilotBuildSeed({ copilotBuild: { description: '   ' } })).toBeNull();
  });
});

describe('FlowCanvasPage copilot build seed (prompt-bar instant create)', () => {
  beforeEach(() => {
    copilotPanelProps.current = null;
    getFlow.mockReset();
    getFlow.mockResolvedValue(makeFlow());
  });

  it('opens the copilot preloaded with the build seed from location.state', async () => {
    render(
      <MemoryRouter
        initialEntries={[
          { pathname: '/flows/test-id', state: { copilotBuild: { description: 'digest it' } } },
        ]}>
        <Routes>
          <Route path="/flows/:id" element={<FlowCanvasPage />} />
        </Routes>
      </MemoryRouter>
    );

    await waitFor(() => expect(screen.getByTestId('stub-copilot-panel')).toBeInTheDocument());
    expect(copilotPanelProps.current?.buildSeed).toEqual({ description: 'digest it' });
    expect(copilotPanelProps.current?.flowId).toBe('test-id');
  });

  it('clears only the build seed on consume, preserving sibling route state (#4597)', async () => {
    render(
      <MemoryRouter
        initialEntries={[
          {
            pathname: '/flows/test-id',
            state: {
              copilotBuild: { description: 'digest it' },
              // A sibling seed (a repair context) must survive the strip: the
              // host clones state and deletes ONLY `copilotBuild` — a regression
              // that nuked the whole state object would drop this too.
              copilotRepair: { runId: 'run-1' },
            },
          },
        ]}>
        <Routes>
          <Route path="/flows/:id" element={<FlowCanvasPage />} />
        </Routes>
      </MemoryRouter>
    );

    await waitFor(() =>
      expect(copilotPanelProps.current?.buildSeed).toEqual({ description: 'digest it' })
    );
    // The sibling repair seed is present before consumption.
    expect(copilotPanelProps.current?.repairSeed).toMatchObject({ runId: 'run-1' });

    // The panel dispatched the build turn and reports it consumed; the host must
    // strip `copilotBuild` from `location.state` so a later remount (close +
    // reopen) has no seed left to re-fire.
    act(() => {
      (copilotPanelProps.current?.onBuildSeedConsumed as () => void)();
    });

    await waitFor(() => expect(copilotPanelProps.current?.buildSeed).toBeNull());
    // ...but the sibling repair seed must NOT be nuked along with it.
    expect(copilotPanelProps.current?.repairSeed).toMatchObject({ runId: 'run-1' });
  });

  it('opens the copilot by default even without a seed', async () => {
    render(
      <MemoryRouter initialEntries={['/flows/test-id']}>
        <Routes>
          <Route path="/flows/:id" element={<FlowCanvasPage />} />
        </Routes>
      </MemoryRouter>
    );

    // The side panel now defaults to the Copilot (the header toggle switches it
    // to the Manual node palette or collapses it).
    await waitFor(() => expect(screen.getByTestId('flow-canvas')).toBeInTheDocument());
    expect(screen.getByTestId('stub-copilot-panel')).toBeInTheDocument();
  });
});

describe('asCopilotPrefillSeed', () => {
  it('accepts a copilotPrefill state with non-empty text, defaulting mode to build', () => {
    expect(asCopilotPrefillSeed({ copilotPrefill: { text: 'digest my Slack' } })).toEqual({
      text: 'digest my Slack',
      mode: 'build',
    });
  });

  it('carries an explicit mode through unchanged', () => {
    expect(
      asCopilotPrefillSeed({ copilotPrefill: { text: 'digest my Slack', mode: 'create' } })
    ).toEqual({ text: 'digest my Slack', mode: 'create' });
  });

  it('falls back to build for an unrecognized mode value', () => {
    expect(
      asCopilotPrefillSeed({ copilotPrefill: { text: 'digest my Slack', mode: 'revise' } })
    ).toEqual({ text: 'digest my Slack', mode: 'build' });
  });

  it('rejects missing, malformed, or blank seeds', () => {
    expect(asCopilotPrefillSeed(null)).toBeNull();
    expect(asCopilotPrefillSeed({})).toBeNull();
    expect(asCopilotPrefillSeed({ copilotPrefill: 'digest' })).toBeNull();
    expect(asCopilotPrefillSeed({ copilotPrefill: { text: 42 } })).toBeNull();
    expect(asCopilotPrefillSeed({ copilotPrefill: { text: '   ' } })).toBeNull();
  });
});

describe('FlowCanvasPage copilot prefill seed (Suggested Workflows "Build this")', () => {
  beforeEach(() => {
    copilotPanelProps.current = null;
    getFlow.mockReset();
    getFlow.mockResolvedValue(makeFlow());
  });

  it('opens the copilot preloaded with the prefill seed from location.state', async () => {
    render(
      <MemoryRouter
        initialEntries={[
          { pathname: '/flows/test-id', state: { copilotPrefill: { text: 'digest it' } } },
        ]}>
        <Routes>
          <Route path="/flows/:id" element={<FlowCanvasPage />} />
        </Routes>
      </MemoryRouter>
    );

    await waitFor(() => expect(screen.getByTestId('stub-copilot-panel')).toBeInTheDocument());
    // `mode` defaults to `build` when the route state omits it.
    expect(copilotPanelProps.current?.prefillSeed).toEqual({ text: 'digest it', mode: 'build' });
    expect(copilotPanelProps.current?.flowId).toBe('test-id');
  });

  it('clears only the prefill seed on consume, preserving sibling route state', async () => {
    render(
      <MemoryRouter
        initialEntries={[
          {
            pathname: '/flows/test-id',
            state: {
              copilotPrefill: { text: 'digest it' },
              // A sibling seed must survive the strip — the host clones state
              // and deletes ONLY `copilotPrefill`.
              copilotRepair: { runId: 'run-1' },
            },
          },
        ]}>
        <Routes>
          <Route path="/flows/:id" element={<FlowCanvasPage />} />
        </Routes>
      </MemoryRouter>
    );

    await waitFor(() =>
      expect(copilotPanelProps.current?.prefillSeed).toEqual({ text: 'digest it', mode: 'build' })
    );
    expect(copilotPanelProps.current?.repairSeed).toMatchObject({ runId: 'run-1' });

    // The panel consumed the prefill seed; the host must strip `copilotPrefill`
    // from `location.state` so a later remount (close + reopen) has no seed
    // left to re-apply.
    act(() => {
      (copilotPanelProps.current?.onPrefillSeedConsumed as () => void)();
    });

    await waitFor(() => expect(copilotPanelProps.current?.prefillSeed).toBeNull());
    expect(copilotPanelProps.current?.repairSeed).toMatchObject({ runId: 'run-1' });
  });
});
