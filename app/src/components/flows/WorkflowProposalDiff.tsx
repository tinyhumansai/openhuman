import { useMemo } from 'react';

import { diffGraphs } from '../../lib/flows/graphDiff';
import { formatJson } from '../../lib/flows/runItems';
import type { WorkflowEdge, WorkflowGraph } from '../../lib/flows/types';
import { useT } from '../../lib/i18n/I18nContext';
import { Badge } from '../ui';

interface Meta {
  name?: string;
  requireApproval?: boolean;
}

interface Props {
  current: WorkflowGraph | null | undefined;
  proposed: WorkflowGraph | null | undefined;
  currentMeta?: Meta;
  proposedMeta?: Meta;
}

function Value({ label, value, plain }: { label: string; value: unknown; plain?: boolean }) {
  const text = plain || typeof value !== 'string' ? formatJson(value) : JSON.stringify(value);
  return (
    <div className="min-w-0">
      <p className="text-[10px] font-medium text-content-faint">{label}</p>
      <pre className="mt-0.5 max-h-40 overflow-auto rounded-md bg-surface-muted p-1.5 font-mono text-[11px] wrap-break-word whitespace-pre-wrap text-content-secondary">
        {text === '' ? '—' : text}
      </pre>
    </div>
  );
}

export default function WorkflowProposalDiff({
  current,
  proposed,
  currentMeta,
  proposedMeta,
}: Props) {
  const { t } = useT();
  const diff = useMemo(() => diffGraphs(current, proposed), [current, proposed]);

  const fieldLabel = (field: string) => {
    if (field.startsWith('config.')) {
      return `${t('flows.copilot.field.config')}: ${field.slice('config.'.length)}`;
    }
    return t(`flows.copilot.field.${field === 'type_version' ? 'typeVersion' : field}`, field);
  };

  const metaChanges = (
    [
      ['name', currentMeta?.name, proposedMeta?.name],
      ['requireApproval', currentMeta?.requireApproval, proposedMeta?.requireApproval],
    ] as const
  ).filter(([, before, after]) => before !== undefined && after !== undefined && before !== after);
  const hasChanges = diff.hasChanges || metaChanges.length > 0;

  const kindLabel = (kind: string) => t(`flows.nodeKind.${kind}`, kind);

  const namesOf = (graph: WorkflowGraph | null | undefined) =>
    new Map((graph?.nodes ?? []).map(node => [node.id, node.name || node.id]));
  const currentNames = namesOf(current);
  const proposedNames = namesOf(proposed);
  const describeEdges = (edges: WorkflowEdge[], nodeNames: Map<string, string>) =>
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

  const stepHeader = (node: { name: string; id: string; kind: string }) => (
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
        {!hasChanges && <span className="text-content-faint">{t('flows.copilot.noChanges')}</span>}
      </div>

      {metaChanges.map(([field, before, after]) => (
        <div
          key={field}
          data-testid="workflow-proposal-diff-meta"
          className="space-y-1 border-l-2 border-amber-500 pl-2">
          <p className="font-medium text-content-muted">{fieldLabel(field)}</p>
          <div className="grid grid-cols-1 gap-1.5">
            <Value label={t('flows.copilot.diff.before')} value={before} />
            <Value label={t('flows.copilot.diff.after')} value={after} />
          </div>
        </div>
      ))}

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
          <Value
            plain
            label={t('flows.copilot.diff.before')}
            value={describeEdges(diff.removedEdges, currentNames)}
          />
          <Value
            plain
            label={t('flows.copilot.diff.after')}
            value={describeEdges(diff.addedEdges, proposedNames)}
          />
        </div>
      )}
    </div>
  );
}
