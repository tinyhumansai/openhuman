import { useEffect } from 'react';
import { useLocation, useParams } from 'react-router-dom';

import { useT } from '../lib/i18n/I18nContext';
import { handleDeepLinkUrls, registerAuthDeepLinkState } from '../utils/desktopDeepLinkListener';

const AUTH_STATE_STASH_KEY = 'openhuman:auth-deep-link-state';

interface WebCallbackPageProps {
  callbackKind?: string;
  callbackStatus?: string;
}

function buildSyntheticDeepLink(
  kind: string | undefined,
  status: string | undefined,
  search: string
): string | null {
  if (kind === 'auth') {
    return `openhuman://auth${search}`;
  }

  if (kind === 'oauth' && status) {
    return `openhuman://oauth/${status}${search}`;
  }

  return null;
}

function reregisterStashedAuthState(): void {
  try {
    const stashed = window.sessionStorage.getItem(AUTH_STATE_STASH_KEY);
    if (stashed) {
      window.sessionStorage.removeItem(AUTH_STATE_STASH_KEY);
      registerAuthDeepLinkState(stashed);
    }
  } catch {
    console.warn('[WebCallback][auth] sessionStorage unavailable; no stashed sign-in nonce');
  }
}

export default function WebCallbackPage({
  callbackKind,
  callbackStatus,
}: WebCallbackPageProps = {}) {
  const { t } = useT();
  const { kind: routeKind, status: routeStatus } = useParams();
  const location = useLocation();
  const kind = callbackKind ?? routeKind;
  const status = callbackStatus ?? routeStatus;

  useEffect(() => {
    const synthetic = buildSyntheticDeepLink(kind, status, location.search);
    if (!synthetic) return;

    if (kind === 'auth') {
      reregisterStashedAuthState();
      void handleDeepLinkUrls([synthetic]);
      return;
    }
    void handleDeepLinkUrls([synthetic], { requireStateNonce: false });
  }, [kind, status, location.search]);

  return (
    <div className="flex min-h-[60vh] items-center justify-center px-6 text-center">
      <div className="max-w-md space-y-3">
        <h1 className="text-2xl font-semibold text-content">
          {t('webCallback.title', 'Completing sign-in')}
        </h1>
        <p className="text-sm text-content-secondary">
          {t(
            'webCallback.description',
            'OpenHuman is processing your callback and will continue automatically.'
          )}
        </p>
      </div>
    </div>
  );
}
