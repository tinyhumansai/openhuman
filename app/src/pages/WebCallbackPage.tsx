import { useEffect, useRef } from 'react';
import { useLocation, useParams } from 'react-router-dom';

import { useT } from '../lib/i18n/I18nContext';
import {
  handleDeepLinkUrls,
  restoreStashedAuthDeepLinkState,
} from '../utils/desktopDeepLinkListener';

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

export default function WebCallbackPage({
  callbackKind,
  callbackStatus,
}: WebCallbackPageProps = {}) {
  const { t } = useT();
  const { kind: routeKind, status: routeStatus } = useParams();
  const location = useLocation();
  const kind = callbackKind ?? routeKind;
  const status = callbackStatus ?? routeStatus;

  const handledCallback = useRef<string | null>(null);

  useEffect(() => {
    const synthetic = buildSyntheticDeepLink(kind, status, location.search);
    if (!synthetic || handledCallback.current === synthetic) return;
    handledCallback.current = synthetic;

    if (kind === 'auth') restoreStashedAuthDeepLinkState();
    void handleDeepLinkUrls([synthetic]);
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
