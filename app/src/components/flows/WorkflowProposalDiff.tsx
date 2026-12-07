import { useMemo } from 'react';

import { diffGraphs } from '../../lib/flows/graphDiff';
import { formatJson } from '../../lib/flows/runItems';
import type { WorkflowEdge, WorkflowGraph, WorkflowNode } from '../../lib/flows/types';
import { useT } from '../../lib/i18n/I18nContext';
import { Badge } from '../ui';

interface Props {
  current: WorkflowGraph | null | undefined;
  proposed: WorkflowGraph | null | undefined;
  /** The flow's "ask before acting" setting now and after accepting. */
  policyChange?: { before: boolean; after: boolean };
}

const FIELD_LABEL_KEYS: Record<string, string> = {
  kind: 'flows.copilot.diff.field.kind',
  name: 'flows.copilot.diff.field.name',
  ports: 'flows.copilot.diff.field.ports',
  version: 'flows.copilot.diff.field.version',
};

function Value({ label, value }: { label: string; value: unknown }) {
  const text = formatJson(value);
  return (
    <div className="min-w-0">
      <p className="text-[10px] font-medium text-content-faint">{label}</p>
      <pre className="mt-0.5 max-h-40 overflow-auto rounded-md bg-surface-muted p-1.5 font-mono text-[11px] wrap-break-word whitespace-pre-wrap text-content-secondary">
        {text === '' ? '—' : text}
      </pre>
    </div>
  );
}

/**
 * What a proposed workflow graph changes against the current one: steps added,
 * removed and changed in place (with the full old and new value of every
 * changed setting), rewired connections, and an approval-setting switch.
 */
export default function WorkflowProposalDiff({ current, proposed, policyChange }: Props) {
  const { t } = useT();
  const diff = useMemo(() => diffGraphs(current, proposed), [current, proposed]);

  const kindLabel = (kind: string) => t(`flows.nodeKind.${kind}`, kind);
  const fieldLabel = (field: string) =>
    field.startsWith('config.') ? field.slice('config.'.length) : t(FIELD_LABEL_KEYS[field]);

  const nodeNames = new Map<string, string>();
  for (const node of [...(current?.nodes ?? []), ...(proposed?.nodes ?? [])]) {
    nodeNames.set(node.id, node.name || node.id);
  }
  const describeEdges = (edges: WorkflowEdge[]) =>
    edges
      .map(e => {
        const from = nodeNames.get(e.from_node) ?? e.from_node;
        const to = nodeNames.get(e.to_node) ?? e.to_node;
        return `${from}${e.from_port === 'main' ? '' : ` (${e.from_port})`} → ${to}${e.to_port === 'main' ? '' : ` (${e.to_port})`}`;
      })
      .join('\n');

  const addedNodes = (proposed?.nodes ?? []).filter(n => diff.addedNodeIds.has(n.id));
  const removedNodes = (current?.nodes ?? []).filter(n => diff.removedNodeIds.has(n.id));
  const connectionCount = diff.addedEdges.length + diff.removedEdges.length;
  const policyChanged = policyChange !== undefined && policyChange.before !== policyChange.after;
  const policyLabel = (on: boolean) => t(on ? 'common.enabled' : 'common.disabled');

  const stepHeader = (node: Pick<WorkflowNode, 'name' | 'id'> & { kind: string }) => (
    <p className="text-[11px] font-medium wrap-break-word text-content">
      {node.name || node.id}{' '}
      <span className="font-normal text-content-faint">· {kindLabel(node.kind)}</span>
    </p>
  );

  return (
    <div data-testid="workflow-proposal-diff" className="space-y-2 text-[11px]">
      <div className="flex flex-wrap gap-1.5">
        {diff.addedNodeIds.size > 0 && (
          <Badge variant="success" data-testid="workflow-copilot-added">
            {t('flows.copilot.added').replace('{count}', String(diff.addedNodeIds.size))}
          </Badge>
        )}
        {diff.removedNodeIds.size > 0 && (
          <Badge variant="danger" data-testid="workflow-copilot-removed">
            {t('flows.copilot.removed').replace('{count}', String(diff.removedNodeIds.size))}
          </Badge>
        )}
        {diff.changedNodes.length > 0 && (
          <Badge variant="warning" data-testid="workflow-copilot-changed">
            {t('flows.copilot.changed').replace('{count}', String(diff.changedNodes.length))}
          </Badge>
        )}
        {connectionCount > 0 && (
          <Badge variant="warning" data-testid="workflow-copilot-connections">
            {t('flows.copilot.connectionsChanged').replace('{count}', String(connectionCount))}
          </Badge>
        )}
        {!diff.hasChanges && !policyChanged && (
          <span className="text-content-faint">{t('flows.copilot.noChanges')}</span>
        )}
      </div>

      {diff.changedNodes.map(node => (
        <div
          key={node.id}
          data-testid="workflow-proposal-diff-changed"
          className="space-y-1.5 border-l-2 border-amber-500 pl-2">
          {stepHeader(node)}
          {node.fields.map(f => (
            <div key={f.field} className="space-y-1">
              <p className="font-medium text-content-muted">{fieldLabel(f.field)}</p>
              <div className="grid grid-cols-1 gap-1.5">
                <Value label={t('flows.copilot.diff.before')} value={f.before} />
                <Value label={t('flows.copilot.diff.after')} value={f.after} />
              </div>
            </div>
          ))}
        </div>
      ))}

      {addedNodes.map(node => (
        <div
          key={node.id}
          data-testid="workflow-proposal-diff-added"
          className="space-y-1 border-l-2 border-sage-500 pl-2">
          {stepHeader(node)}
          {Object.keys(node.config ?? {}).length > 0 && (
            <Value label={t('flows.copilot.diff.after')} value={node.config} />
          )}
        </div>
      ))}

      {removedNodes.map(node => (
        <div
          key={node.id}
          data-testid="workflow-proposal-diff-removed"
          className="border-l-2 border-coral-500 pl-2">
          {stepHeader(node)}
        </div>
      ))}

      {connectionCount > 0 && (
        <div
          data-testid="workflow-proposal-diff-connections"
          className="grid grid-cols-1 gap-1.5 border-l-2 border-amber-500 pl-2">
          <Value label={t('flows.copilot.diff.before')} value={describeEdges(diff.removedEdges)} />
          <Value label={t('flows.copilot.diff.after')} value={describeEdges(diff.addedEdges)} />
        </div>
      )}

      {policyChanged && (
        <p
          data-testid="workflow-proposal-diff-policy"
          className="border-l-2 border-amber-500 pl-2 wrap-break-word text-content-secondary">
          <span className="font-medium text-content-muted">
            {t('flows.copilot.diff.approvalPolicy')}:
          </span>{' '}
          {policyLabel(policyChange.before)} → {policyLabel(policyChange.after)}
        </p>
      )}
    </div>
  );
}
