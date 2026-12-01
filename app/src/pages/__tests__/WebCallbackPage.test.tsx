import { render, screen, waitFor } from '@testing-library/react';
import { MemoryRouter, Route, Routes } from 'react-router-dom';
import { afterEach, describe, expect, it, vi } from 'vitest';

import { handleDeepLinkUrls, registerAuthDeepLinkState } from '../../utils/desktopDeepLinkListener';
import WebCallbackPage from '../WebCallbackPage';

vi.mock('../../utils/desktopDeepLinkListener', () => ({
  handleDeepLinkUrls: vi.fn(),
  registerAuthDeepLinkState: vi.fn((state?: string) => state ?? 'mock-state'),
}));

describe('WebCallbackPage', () => {
  afterEach(() => {
    vi.clearAllMocks();
    window.sessionStorage.clear();
  });

  function renderRoute(initialEntry: string) {
    return render(
      <MemoryRouter initialEntries={[initialEntry]}>
        <Routes>
          <Route path="/auth" element={<WebCallbackPage callbackKind="auth" />} />
          <Route path="/callback/:kind" element={<WebCallbackPage />} />
          <Route path="/callback/:kind/:status" element={<WebCallbackPage />} />
        </Routes>
      </MemoryRouter>
    );
  }

  it('routes auth callbacks through the state-checked auth deep link handler', async () => {
    renderRoute('/callback/auth?token=jwt-token&key=auth');

    expect(screen.getByText('Completing sign-in')).toBeInTheDocument();
    await waitFor(() => {
      expect(handleDeepLinkUrls).toHaveBeenCalledWith([
        'openhuman://auth?token=jwt-token&key=auth',
      ]);
    });
    expect(registerAuthDeepLinkState).not.toHaveBeenCalled();
  });

  it('routes legacy /auth callbacks through the state-checked auth deep link handler', async () => {
    renderRoute('/auth?token=jwt-token&key=auth');

    expect(screen.getByText('Completing sign-in')).toBeInTheDocument();
    await waitFor(() => {
      expect(handleDeepLinkUrls).toHaveBeenCalledWith([
        'openhuman://auth?token=jwt-token&key=auth',
      ]);
    });
    expect(registerAuthDeepLinkState).not.toHaveBeenCalled();
  });

  it('re-registers the stashed sign-in nonce once before checking the auth callback', async () => {
    window.sessionStorage.setItem('openhuman:auth-deep-link-state', 'stashed-nonce');
    renderRoute('/auth?state=stashed-nonce&token=jwt-token&key=auth');

    await waitFor(() => {
      expect(handleDeepLinkUrls).toHaveBeenCalledWith([
        'openhuman://auth?state=stashed-nonce&token=jwt-token&key=auth',
      ]);
    });
    expect(registerAuthDeepLinkState).toHaveBeenCalledTimes(1);
    expect(registerAuthDeepLinkState).toHaveBeenCalledWith('stashed-nonce');
    expect(window.sessionStorage.getItem('openhuman:auth-deep-link-state')).toBeNull();
  });

  it('routes oauth callbacks through the synthetic oauth deep link handler', async () => {
    renderRoute('/callback/oauth/success?provider=google&integrationId=int-1');

    await waitFor(() => {
      expect(handleDeepLinkUrls).toHaveBeenCalledWith(
        ['openhuman://oauth/success?provider=google&integrationId=int-1'],
        { requireStateNonce: false }
      );
    });
  });

  it('does not emit a synthetic deep link for unsupported callback shapes', async () => {
    renderRoute('/callback/oauth');

    expect(screen.getByText(/processing your callback/i)).toBeInTheDocument();
    await waitFor(() => {
      expect(handleDeepLinkUrls).not.toHaveBeenCalled();
    });
  });
});
