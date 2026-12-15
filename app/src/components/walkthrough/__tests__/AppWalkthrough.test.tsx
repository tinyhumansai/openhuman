/**
 * Tests for the Joyride walkthrough components introduced in #1123,
 * extended in #1212 for multi-page guided tour.
 *
 * Verifies:
 *  - isWalkthroughPending / setWalkthroughPending / markWalkthroughComplete helpers
 *  - resetWalkthrough: localStorage changes + event dispatch
 *  - AppWalkthrough renders only when pending
 *  - AppWalkthrough does not render when already completed
 *  - AppWalkthrough restarts when walkthrough:restart event fires
 *  - Completing/skipping the tour calls markWalkthroughComplete (localStorage set)
 *  - createWalkthroughSteps: current targets, cross-page steps have before functions
 *  - waitForTarget: resolves when element added, rejects on timeout
 *  - WalkthroughTooltip renders step title, content, and navigation buttons
 */
import { act, render, screen } from '@testing-library/react';
import { MemoryRouter } from 'react-router-dom';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';

import {
  isWalkthroughPending,
  markWalkthroughComplete,
  resetWalkthrough,
  setWalkthroughPending,
} from '../AppWalkthrough';
import { createWalkthroughSteps, waitForTarget } from '../walkthroughSteps';
// ── WalkthroughTooltip rendering tests ───────────────────────────────────

import WalkthroughTooltip from '../WalkthroughTooltip';

vi.mock('../../../store', () => ({
  store: {
    dispatch: vi.fn(() => ({ unwrap: vi.fn().mockResolvedValue({ id: 'thread-welcome-123' }) })),
  },
}));

vi.mock('../../../store/threadSlice', () => ({
  createNewThread: vi.fn(() => ({ type: 'thread/createNewThread' })),
  setSelectedThread: vi.fn((id: string) => ({ type: 'thread/setSelectedThread', payload: id })),
  addMessageLocal: vi.fn(() => ({ type: 'thread/addMessageLocal' })),
}));

// ── Mock react-joyride so tests don't need a real DOM with
//    positioned elements for each step target. ─────────────────────────────
//    The mock captures the `onEvent` callback so individual tests can
//    simulate tour events (TOUR_END with FINISHED / SKIPPED status).

type JoyrideMockProps = {
  run: boolean;
  onEvent?: (data: { type: string; status: string; index: number }) => void;
};

let capturedOnEvent: JoyrideMockProps['onEvent'] | undefined;

vi.mock('react-joyride', () => ({
  Joyride: ({ run, onEvent }: JoyrideMockProps) => {
    capturedOnEvent = onEvent;
    return <div data-testid="joyride-mock" data-run={String(run)} />;
  },
  EVENTS: { TOUR_END: 'tour:end' },
  STATUS: { FINISHED: 'finished', SKIPPED: 'skipped' },
}));

// ── localStorage helpers ───────────────────────────────────────────────────

const WALKTHROUGH_KEY = 'openhuman:walkthrough_completed';
const WALKTHROUGH_PENDING_KEY = 'openhuman:walkthrough_pending';

beforeEach(() => {
  localStorage.clear();
  capturedOnEvent = undefined;
});

afterEach(() => {
  localStorage.clear();
  vi.resetModules();
});

// ── Helper state tests ────────────────────────────────────────────────────

describe('isWalkthroughPending', () => {
  it('returns false when nothing is set', () => {
    expect(isWalkthroughPending()).toBe(false);
  });

  it('returns true when pending flag is set and completed flag is not', () => {
    localStorage.setItem(WALKTHROUGH_PENDING_KEY, 'true');
    expect(isWalkthroughPending()).toBe(true);
  });

  it('returns false when both pending and completed are set', () => {
    localStorage.setItem(WALKTHROUGH_PENDING_KEY, 'true');
    localStorage.setItem(WALKTHROUGH_KEY, 'true');
    expect(isWalkthroughPending()).toBe(false);
  });

  it('returns false when only completed flag is set', () => {
    localStorage.setItem(WALKTHROUGH_KEY, 'true');
    expect(isWalkthroughPending()).toBe(false);
  });
});

describe('setWalkthroughPending', () => {
  it('sets the pending flag in localStorage', () => {
    setWalkthroughPending();
    expect(localStorage.getItem(WALKTHROUGH_PENDING_KEY)).toBe('true');
  });

  it('swallows error when localStorage.setItem throws (SecurityError / quota)', () => {
    // Temporarily replace localStorage with a broken implementation to trigger
    // the catch block at line 44 in setWalkthroughPending.
    const realStorage = globalThis.localStorage;
    Object.defineProperty(globalThis, 'localStorage', {
      value: {
        ...realStorage,
        setItem() {
          throw new DOMException('QuotaExceededError', 'QuotaExceededError');
        },
      },
      configurable: true,
      writable: true,
    });

    try {
      // Should not throw — the error is swallowed inside setWalkthroughPending
      expect(() => setWalkthroughPending()).not.toThrow();
    } finally {
      Object.defineProperty(globalThis, 'localStorage', {
        value: realStorage,
        configurable: true,
        writable: true,
      });
    }
  });
});

describe('markWalkthroughComplete', () => {
  it('sets the completed flag and removes the pending flag', () => {
    localStorage.setItem(WALKTHROUGH_PENDING_KEY, 'true');
    markWalkthroughComplete();
    expect(localStorage.getItem(WALKTHROUGH_KEY)).toBe('true');
    expect(localStorage.getItem(WALKTHROUGH_PENDING_KEY)).toBeNull();
  });

  it('swallows error when localStorage.setItem throws (SecurityError / quota)', () => {
    // Temporarily replace localStorage with a broken implementation to trigger
    // the catch block at line 61 in markWalkthroughComplete.
    const realStorage = globalThis.localStorage;
    Object.defineProperty(globalThis, 'localStorage', {
      value: {
        ...realStorage,
        setItem() {
          throw new DOMException('QuotaExceededError', 'QuotaExceededError');
        },
      },
      configurable: true,
      writable: true,
    });

    try {
      // Should not throw — the error is swallowed inside markWalkthroughComplete
      expect(() => markWalkthroughComplete()).not.toThrow();
    } finally {
      Object.defineProperty(globalThis, 'localStorage', {
        value: realStorage,
        configurable: true,
        writable: true,
      });
    }
  });
});

describe('isWalkthroughPending — localStorage unavailable', () => {
  it('returns false and swallows error when localStorage.getItem throws', () => {
    // Temporarily replace localStorage with a broken implementation to trigger
    // the catch block at lines 26-27 in isWalkthroughPending.
    const realStorage = globalThis.localStorage;
    Object.defineProperty(globalThis, 'localStorage', {
      value: {
        ...realStorage,
        getItem() {
          throw new DOMException('SecurityError', 'SecurityError');
        },
      },
      configurable: true,
      writable: true,
    });

    try {
      // Should return false (the catch branch) and not throw
      expect(isWalkthroughPending()).toBe(false);
    } finally {
      Object.defineProperty(globalThis, 'localStorage', {
        value: realStorage,
        configurable: true,
        writable: true,
      });
    }
  });
});

// ── resetWalkthrough tests ────────────────────────────────────────────────

describe('resetWalkthrough', () => {
  it('removes completed flag and sets pending flag in localStorage', () => {
    localStorage.setItem(WALKTHROUGH_KEY, 'true');
    localStorage.setItem(WALKTHROUGH_PENDING_KEY, 'false');

    resetWalkthrough();

    expect(localStorage.getItem(WALKTHROUGH_KEY)).toBeNull();
    expect(localStorage.getItem(WALKTHROUGH_PENDING_KEY)).toBe('true');
  });

  it('dispatches walkthrough:restart CustomEvent on window', () => {
    const handler = vi.fn();
    window.addEventListener('walkthrough:restart', handler);

    try {
      resetWalkthrough();
      expect(handler).toHaveBeenCalledTimes(1);
    } finally {
      window.removeEventListener('walkthrough:restart', handler);
    }
  });

  it('swallows localStorage errors but still dispatches the event', () => {
    const realStorage = globalThis.localStorage;
    const handler = vi.fn();
    window.addEventListener('walkthrough:restart', handler);

    Object.defineProperty(globalThis, 'localStorage', {
      value: {
        ...realStorage,
        removeItem() {
          throw new DOMException('QuotaExceededError', 'QuotaExceededError');
        },
        setItem() {
          throw new DOMException('QuotaExceededError', 'QuotaExceededError');
        },
      },
      configurable: true,
      writable: true,
    });

    try {
      expect(() => resetWalkthrough()).not.toThrow();
      // Even if localStorage fails, the event must still be dispatched.
      expect(handler).toHaveBeenCalledTimes(1);
    } finally {
      window.removeEventListener('walkthrough:restart', handler);
      Object.defineProperty(globalThis, 'localStorage', {
        value: realStorage,
        configurable: true,
        writable: true,
      });
    }
  });
});

// ── AppWalkthrough component tests ────────────────────────────────────────

describe('AppWalkthrough component', () => {
  it('renders Joyride when walkthrough is pending', async () => {
    setWalkthroughPending();

    const { default: AppWalkthrough } = await import('../AppWalkthrough');
    render(
      <MemoryRouter>
        <AppWalkthrough />
      </MemoryRouter>
    );

    expect(screen.getByTestId('joyride-mock')).toBeInTheDocument();
    expect(screen.getByTestId('joyride-mock').getAttribute('data-run')).toBe('true');
  });

  it('renders nothing when walkthrough is not pending', async () => {
    // No pending flag set

    const { default: AppWalkthrough } = await import('../AppWalkthrough');
    const { container } = render(
      <MemoryRouter>
        <AppWalkthrough />
      </MemoryRouter>
    );

    expect(container.firstChild).toBeNull();
  });

  it('renders nothing when walkthrough is already completed', async () => {
    // Set pending but also completed — should not render
    localStorage.setItem(WALKTHROUGH_PENDING_KEY, 'true');
    localStorage.setItem(WALKTHROUGH_KEY, 'true');

    const { default: AppWalkthrough } = await import('../AppWalkthrough');
    const { container } = render(
      <MemoryRouter>
        <AppWalkthrough />
      </MemoryRouter>
    );

    expect(container.firstChild).toBeNull();
  });

  it('calls markWalkthroughComplete and stops running when tour finishes (FINISHED)', async () => {
    setWalkthroughPending();

    const { default: AppWalkthrough } = await import('../AppWalkthrough');
    render(
      <MemoryRouter>
        <AppWalkthrough />
      </MemoryRouter>
    );

    // Joyride should be running initially
    expect(screen.getByTestId('joyride-mock').getAttribute('data-run')).toBe('true');

    // Simulate TOUR_END with FINISHED status
    await act(async () => {
      capturedOnEvent?.({ type: 'tour:end', status: 'finished', index: 8 });
    });

    // Walkthrough should be marked complete in localStorage
    expect(localStorage.getItem(WALKTHROUGH_KEY)).toBe('true');
    expect(localStorage.getItem(WALKTHROUGH_PENDING_KEY)).toBeNull();
  });

  it('calls markWalkthroughComplete and stops running when tour is skipped (SKIPPED)', async () => {
    setWalkthroughPending();

    const { default: AppWalkthrough } = await import('../AppWalkthrough');
    render(
      <MemoryRouter>
        <AppWalkthrough />
      </MemoryRouter>
    );

    expect(screen.getByTestId('joyride-mock').getAttribute('data-run')).toBe('true');

    // Simulate TOUR_END with SKIPPED status
    await act(async () => {
      capturedOnEvent?.({ type: 'tour:end', status: 'skipped', index: 1 });
    });

    expect(localStorage.getItem(WALKTHROUGH_KEY)).toBe('true');
    expect(localStorage.getItem(WALKTHROUGH_PENDING_KEY)).toBeNull();
  });

  it('does not call markWalkthroughComplete for non-TOUR_END events', async () => {
    setWalkthroughPending();

    const { default: AppWalkthrough } = await import('../AppWalkthrough');
    render(
      <MemoryRouter>
        <AppWalkthrough />
      </MemoryRouter>
    );

    // Simulate a step:after event (not tour:end)
    await act(async () => {
      capturedOnEvent?.({ type: 'step:after', status: 'running', index: 0 });
    });

    // Should NOT have marked complete
    expect(localStorage.getItem(WALKTHROUGH_KEY)).toBeNull();
    // Still running
    expect(screen.getByTestId('joyride-mock')).toBeInTheDocument();
  });

  it('restarts the tour when walkthrough:restart event is dispatched', async () => {
    // Start with walkthrough completed — component renders nothing initially.
    localStorage.setItem(WALKTHROUGH_KEY, 'true');

    const { default: AppWalkthrough } = await import('../AppWalkthrough');
    const { container } = render(
      <MemoryRouter>
        <AppWalkthrough />
      </MemoryRouter>
    );

    // Should not be rendering joyride since completed.
    expect(container.firstChild).toBeNull();

    // Simulate resetWalkthrough() — clears completed, sets pending, fires event.
    await act(async () => {
      localStorage.removeItem(WALKTHROUGH_KEY);
      localStorage.setItem(WALKTHROUGH_PENDING_KEY, 'true');
      window.dispatchEvent(new CustomEvent('walkthrough:restart'));
    });

    // Component should now render the Joyride instance.
    expect(screen.getByTestId('joyride-mock')).toBeInTheDocument();
  });
});

/** Build the minimal props required by WalkthroughTooltip without fighting the full TooltipRenderProps type. */
function makeTooltipProps(
  overrides: {
    index?: number;
    size?: number;
    isLastStep?: boolean;
    continuous?: boolean;
    title?: string;
    content?: string;
  } = {}
) {
  const {
    index = 0,
    size = 3,
    isLastStep = false,
    continuous = true,
    title = 'Step title',
    content = 'Step content',
  } = overrides;
  // Cast to unknown then to the component's expected props to avoid fighting
  // the exhaustive TooltipRenderProps type in test code.
  return {
    continuous,
    index,
    size,
    isLastStep,
    step: { title, content, target: 'body' },
    backProps: {
      'aria-label': 'Back',
      onClick: vi.fn(),
      role: 'button',
      title: 'Back',
      'data-action': 'back',
    },
    primaryProps: {
      'aria-label': 'Next',
      onClick: vi.fn(),
      role: 'button',
      title: 'Next',
      'data-action': 'primary',
    },
    skipProps: {
      'aria-label': 'Skip',
      onClick: vi.fn(),
      role: 'button',
      title: 'Skip',
      'data-action': 'skip',
    },
    tooltipProps: { role: 'tooltip' },
    closeProps: {
      'aria-label': 'Close',
      onClick: vi.fn(),
      role: 'button',
      title: 'Close',
      'data-action': 'close',
    },
  } as unknown as Parameters<typeof WalkthroughTooltip>[0];
}

describe('WalkthroughTooltip', () => {
  it('renders step title and content', () => {
    render(<WalkthroughTooltip {...makeTooltipProps()} />);

    expect(screen.getByText('Step title')).toBeInTheDocument();
    expect(screen.getByText('Step content')).toBeInTheDocument();
  });

  it('renders step counter showing current step of total', () => {
    render(<WalkthroughTooltip {...makeTooltipProps({ index: 1, size: 7 })} />);

    expect(screen.getByText('2 of 7')).toBeInTheDocument();
  });

  it('shows Skip button when not on last step', () => {
    render(<WalkthroughTooltip {...makeTooltipProps({ isLastStep: false })} />);

    expect(screen.getByText('Skip tour')).toBeInTheDocument();
  });

  it('hides Skip button on the last step', () => {
    render(<WalkthroughTooltip {...makeTooltipProps({ isLastStep: true })} />);

    expect(screen.queryByText('Skip tour')).toBeNull();
  });

  it('shows Finish on the last step', () => {
    render(<WalkthroughTooltip {...makeTooltipProps({ isLastStep: true })} />);

    expect(screen.getByText("Let's go!")).toBeInTheDocument();
  });

  it('shows Next on non-last steps', () => {
    render(<WalkthroughTooltip {...makeTooltipProps({ isLastStep: false })} />);

    expect(screen.getByText('Next →')).toBeInTheDocument();
  });

  it('hides Back button on the first step (index 0)', () => {
    render(<WalkthroughTooltip {...makeTooltipProps({ index: 0 })} />);

    expect(screen.queryByText('Back')).toBeNull();
  });

  it('shows Back button after the first step', () => {
    render(<WalkthroughTooltip {...makeTooltipProps({ index: 1 })} />);

    expect(screen.getByText('Back')).toBeInTheDocument();
  });

  it('renders progress bar', () => {
    render(<WalkthroughTooltip {...makeTooltipProps({ index: 2, size: 7 })} />);

    // Query the progress bar by its stable test id rather than a presentational
    // Tailwind class (plan.md §3). The real signal is the computed fill width:
    // step 3 of 7 ≈ 42.86%.
    const bar = screen.getByTestId('walkthrough-progress-bar');
    expect(bar.getAttribute('style')).toMatch(/width:\s*42\.8/);
  });
});

// ── createWalkthroughSteps tests ──────────────────────────────────────────

describe('createWalkthroughSteps', () => {
  // These target/order assertions protect the tour from advertising stale
  // anchors when the routes they belonged to are removed.

  it('starts at the current chat entry without steps for removed home anchors', () => {
    const steps = createWalkthroughSteps(vi.fn());
    const targets = steps.map(step => step.target);

    expect(steps).toHaveLength(7);
    expect(steps[0].target).toBe('[data-walkthrough="chat-agent-panel"]');
    expect(targets).not.toContain('[data-walkthrough="home-card"]');
    expect(targets).not.toContain('[data-walkthrough="home-cta"]');
  });

  it('last step targets chat-agent-panel', () => {
    const navigate = vi.fn();
    const steps = createWalkthroughSteps(navigate);
    const last = steps[steps.length - 1];
    expect(last.target).toBe('[data-walkthrough="chat-agent-panel"]');
  });

  it('all steps have a title and content', () => {
    const navigate = vi.fn();
    const steps = createWalkthroughSteps(navigate);
    for (const step of steps) {
      expect(step.title).toBeTruthy();
      expect(step.content).toBeTruthy();
    }
  });

  it('cross-page steps have before functions', () => {
    const navigate = vi.fn();
    const steps = createWalkthroughSteps(navigate);

    // Steps: 0=chat, 1=integrations, 2=channels, 3=settings, 4=chat-tab,
    // 6=chat-welcome. The same-shell Connections nav step is index 5.
    const crossPageIndices = [0, 1, 2, 3, 4, 6];
    for (const idx of crossPageIndices) {
      expect(typeof steps[idx].before, `step[${idx}] should have a before fn`).toBe('function');
    }
  });

  it('same-shell steps do not have before functions', () => {
    const navigate = vi.fn();
    const steps = createWalkthroughSteps(navigate);

    expect(steps[5].before, 'step[5] should not have a before fn').toBeUndefined();
  });

  it('places the full-height settings rail tooltip to the right so it does not clip under window chrome (#8760)', () => {
    const steps = createWalkthroughSteps(vi.fn());
    const settingsStep = steps.find(step => step.target === '[data-walkthrough="settings-menu"]');

    expect(settingsStep?.placement).toBe('right-start');
    // Neighbouring sidebar nav steps (Chat & Connections) keep their placement.
    expect(steps[4].placement).toBe('top');
    expect(steps[5].placement).toBe('top');
  });

  it.each([
    { idx: 0, route: '/chat', target: 'chat-agent-panel' },
    { idx: 1, route: '/connections?tab=composio', target: 'skills-grid' },
    { idx: 2, route: '/connections?tab=channels', target: 'skills-channels' },
    { idx: 3, route: '/settings', target: 'settings-menu' },
    { idx: 4, route: '/chat', target: 'tab-chat' },
    { idx: 6, route: '/chat', target: 'chat-agent-panel' },
  ])('before hook for step $idx calls navigate("$route")', async ({ idx, route, target }) => {
    const navigate = vi.fn();

    const el = document.createElement('div');
    el.setAttribute('data-walkthrough', target);
    document.body.appendChild(el);

    try {
      const steps = createWalkthroughSteps(navigate);
      await (steps[idx].before as unknown as (() => Promise<void>) | undefined)?.();
      if (route) {
        expect(navigate).toHaveBeenCalledWith(route);
      }
    } finally {
      document.body.removeChild(el);
    }
  });

  it('targets only current walkthrough anchors', () => {
    const navigate = vi.fn();
    const steps = createWalkthroughSteps(navigate);
    const targets = steps.map(step => step.target);

    expect(targets).toEqual([
      '[data-walkthrough="chat-agent-panel"]',
      '[data-walkthrough="skills-grid"]',
      '[data-walkthrough="skills-channels"]',
      '[data-walkthrough="settings-menu"]',
      '[data-walkthrough="tab-chat"]',
      '[data-walkthrough="tab-connections"]',
      '[data-walkthrough="chat-agent-panel"]',
    ]);
    expect(steps).toHaveLength(7);
    expect(targets).not.toContain('[data-walkthrough="home-card"]');
    expect(targets).not.toContain('[data-walkthrough="home-cta"]');
    expect(targets).not.toContain('[data-walkthrough="tab-activity"]');
    // The sidebar header's Feedback icon became the command-palette trigger and
    // the board moved to `/settings/feedback`, so this anchor is gone from the
    // DOM; a step still pointing at it would stall the tour.
    expect(targets).not.toContain('[data-walkthrough="tab-feedback"]');
    // Human has no nav row — the chat composer's idle button opens it — so a
    // tour step pointing at one would stall on a target that never mounts.
    expect(targets).not.toContain('[data-walkthrough="tab-human"]');
    expect(targets).not.toContain('[data-walkthrough="intelligence-header"]');
  });

  it('final step before hook creates thread and seeds welcome message', async () => {
    const { store } = await import('../../../store');
    const { createNewThread, addMessageLocal, setSelectedThread } =
      await import('../../../store/threadSlice');

    const navigate = vi.fn();
    const el = document.createElement('div');
    el.setAttribute('data-walkthrough', 'chat-agent-panel');
    document.body.appendChild(el);

    try {
      const steps = createWalkthroughSteps(navigate);
      const lastStep = steps[steps.length - 1];
      await (lastStep.before as unknown as () => Promise<void>)();

      expect(store.dispatch).toHaveBeenCalled();
      expect(createNewThread).toHaveBeenCalled();
      expect(addMessageLocal).toHaveBeenCalled();
      expect(setSelectedThread).toHaveBeenCalledWith('thread-welcome-123');
      expect(navigate).toHaveBeenCalledWith('/chat');
    } finally {
      document.body.removeChild(el);
    }
  });

  it('final step before hook still navigates to /chat when thread creation fails', async () => {
    const { store } = await import('../../../store');
    vi.mocked(store.dispatch).mockReturnValueOnce({
      unwrap: vi.fn().mockRejectedValue(new Error('Network error')),
    } as any);

    const navigate = vi.fn();
    const el = document.createElement('div');
    el.setAttribute('data-walkthrough', 'chat-agent-panel');
    document.body.appendChild(el);

    try {
      const steps = createWalkthroughSteps(navigate);
      const lastStep = steps[steps.length - 1];
      await (lastStep.before as unknown as () => Promise<void>)();
      expect(navigate).toHaveBeenCalledWith('/chat');
    } finally {
      document.body.removeChild(el);
    }
  });
});

// ── waitForTarget tests ───────────────────────────────────────────────────

describe('waitForTarget', () => {
  it('resolves immediately when element already exists in the DOM', async () => {
    const el = document.createElement('div');
    el.setAttribute('data-walkthrough', 'test-target');
    document.body.appendChild(el);

    try {
      await expect(waitForTarget('test-target')).resolves.toBeUndefined();
    } finally {
      document.body.removeChild(el);
    }
  });

  it('resolves when element is added to DOM after a delay', async () => {
    vi.useFakeTimers();
    const el = document.createElement('div');
    el.setAttribute('data-walkthrough', 'async-target');

    const promise = waitForTarget('async-target', 500);

    // Add element after 100ms (two poll intervals).
    setTimeout(() => document.body.appendChild(el), 100);
    await vi.advanceTimersByTimeAsync(150);

    try {
      await expect(promise).resolves.toBeUndefined();
    } finally {
      vi.useRealTimers();
      if (el.parentNode) document.body.removeChild(el);
    }
  });

  it('rejects when element is not found before timeout', async () => {
    vi.useFakeTimers();
    const promise = waitForTarget('nonexistent-target', 100).catch((e: Error) => e);
    await vi.advanceTimersByTimeAsync(150);
    const result = await promise;
    expect(result).toBeInstanceOf(Error);
    expect((result as Error).message).toContain('[walkthrough] waitForTarget timed out');
    vi.useRealTimers();
  });
});
