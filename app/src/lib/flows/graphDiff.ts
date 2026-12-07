/**
 * graphDiff (Phase 5c) — a diff between the current canvas draft and an
 * agent-proposed `WorkflowGraph`, used to paint the copilot's diff overlay and
 * to list what a proposal changes: added nodes are highlighted, removed nodes
 * are ghosted, and nodes kept under the same id are compared field by field.
 *
 * Nodes are matched by `id`. The `workflow_builder` returns a full revised
 * graph (`revise_workflow` echoes the whole `WorkflowGraph`), so a kept node
 * retains its id across a revision while its kind, name, config, ports or
 * wiring may all differ. `position` is layout only and is not compared.
 */
import { deepEqual } from './runItems';
import type { WorkflowEdge, WorkflowGraph, WorkflowNode } from './types';

export interface ChangedField {
  /** `kind`, `name`, `version`, `ports`, or `config.<key>`. */
  field: string;
  before: unknown;
  after: unknown;
}

export interface ChangedNode {
  id: string;
  /** The proposed name and kind. */
  name: string;
  kind: string;
  fields: ChangedField[];
}

export interface GraphDiff {
  /** Node ids present in the proposed graph but not the current one. */
  addedNodeIds: Set<string>;
  /** Node ids present in the current graph but dropped from the proposed one. */
  removedNodeIds: Set<string>;
  /** Nodes present on both sides whose kind, name, version, ports or config differ. */
  changedNodes: ChangedNode[];
  changedNodeIds: Set<string>;
  /** Edges gained / lost between nodes present on both sides. */
  addedEdges: WorkflowEdge[];
  removedEdges: WorkflowEdge[];
  hasChanges: boolean;
}

function nodesById(graph: WorkflowGraph | null | undefined): Map<string, WorkflowNode> {
  const byId = new Map<string, WorkflowNode>();
  for (const node of graph?.nodes ?? []) {
    if (node && typeof node.id === 'string') byId.set(node.id, node);
  }
  return byId;
}

function changedFields(before: WorkflowNode, after: WorkflowNode): ChangedField[] {
  const fields: ChangedField[] = [];
  const compare = (field: string, a: unknown, b: unknown) => {
    if (!deepEqual(a, b)) fields.push({ field, before: a, after: b });
  };
  compare('kind', before.kind, after.kind);
  compare('name', before.name, after.name);
  compare('version', before.type_version ?? 1, after.type_version ?? 1);
  compare('ports', before.ports ?? [], after.ports ?? []);
  const beforeConfig = before.config ?? {};
  const afterConfig = after.config ?? {};
  for (const key of new Set([...Object.keys(beforeConfig), ...Object.keys(afterConfig)])) {
    compare(`config.${key}`, beforeConfig[key], afterConfig[key]);
  }
  return fields;
}

function normalizedEdges(
  graph: WorkflowGraph | null | undefined,
  keptIds: Set<string>
): Map<string, WorkflowEdge> {
  const edges = new Map<string, WorkflowEdge>();
  for (const edge of graph?.edges ?? []) {
    if (!edge || !keptIds.has(edge.from_node) || !keptIds.has(edge.to_node)) continue;
    const normalized: WorkflowEdge = {
      from_node: edge.from_node,
      from_port: edge.from_port ?? 'main',
      to_node: edge.to_node,
      to_port: edge.to_port ?? 'main',
    };
    edges.set(
      [normalized.from_node, normalized.from_port, normalized.to_node, normalized.to_port].join(
        '|'
      ),
      normalized
    );
  }
  return edges;
}

/**
 * Compute the diff from `current` to `proposed`. Safe against missing/partial
 * graphs — an absent side contributes no nodes or edges.
 */
export function diffGraphs(
  current: WorkflowGraph | null | undefined,
  proposed: WorkflowGraph | null | undefined
): GraphDiff {
  const currentNodes = nodesById(current);
  const proposedNodes = nodesById(proposed);

  const addedNodeIds = new Set<string>();
  const removedNodeIds = new Set<string>();
  const keptIds = new Set<string>();
  const changedNodes: ChangedNode[] = [];
  for (const [id, after] of proposedNodes) {
    const before = currentNodes.get(id);
    if (!before) {
      addedNodeIds.add(id);
      continue;
    }
    keptIds.add(id);
    const fields = changedFields(before, after);
    if (fields.length > 0) changedNodes.push({ id, name: after.name, kind: after.kind, fields });
  }
  for (const id of currentNodes.keys()) {
    if (!proposedNodes.has(id)) removedNodeIds.add(id);
  }

  const currentEdges = normalizedEdges(current, keptIds);
  const proposedEdges = normalizedEdges(proposed, keptIds);
  const addedEdges = [...proposedEdges].filter(([k]) => !currentEdges.has(k)).map(([, e]) => e);
  const removedEdges = [...currentEdges].filter(([k]) => !proposedEdges.has(k)).map(([, e]) => e);

  return {
    addedNodeIds,
    removedNodeIds,
    changedNodes,
    changedNodeIds: new Set(changedNodes.map(n => n.id)),
    addedEdges,
    removedEdges,
    hasChanges:
      addedNodeIds.size > 0 ||
      removedNodeIds.size > 0 ||
      changedNodes.length > 0 ||
      addedEdges.length > 0 ||
      removedEdges.length > 0,
  };
}

/**
 * Build the graph shown DURING preview: the proposed graph, plus any removed
 * nodes (and the edges touching them) carried over from `current` so they can
 * be rendered ghosted instead of vanishing. Accepting the proposal drops these;
 * rejecting reverts to `current`.
 */
export function buildPreviewGraph(
  current: WorkflowGraph,
  proposed: WorkflowGraph,
  removedNodeIds: Set<string>
): WorkflowGraph {
  if (removedNodeIds.size === 0) return proposed;
  const ghostNodes = current.nodes.filter(n => removedNodeIds.has(n.id));
  const proposedNodeIds = new Set(proposed.nodes.map(n => n.id));
  const combinedNodeIds = new Set([...proposedNodeIds, ...removedNodeIds]);
  // Keep current edges that touch a ghosted node and whose other end still
  // exists in the combined view, so a removed node still shows its wiring.
  const ghostEdges = current.edges.filter(
    e =>
      (removedNodeIds.has(e.from_node) || removedNodeIds.has(e.to_node)) &&
      combinedNodeIds.has(e.from_node) &&
      combinedNodeIds.has(e.to_node)
  );
  return {
    ...proposed,
    nodes: [...proposed.nodes, ...ghostNodes],
    edges: [...proposed.edges, ...ghostEdges],
  };
}
