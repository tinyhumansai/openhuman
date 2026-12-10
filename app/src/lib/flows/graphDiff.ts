import { deepEqual } from './runItems';
import type { WorkflowEdge, WorkflowGraph, WorkflowNode } from './types';

interface ChangedField {
  field: string;
  before: unknown;
  after: unknown;
}

interface ChangedNode {
  id: string;
  name: string;
  kind: string;
  fields: ChangedField[];
}

interface GraphDiff {
  addedNodeIds: Set<string>;
  removedNodeIds: Set<string>;
  changedNodes: ChangedNode[];
  changedNodeIds: Set<string>;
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
  compare('type_version', before.type_version ?? 1, after.type_version ?? 1);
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
  for (const e of graph?.edges ?? []) {
    if (!e || !keptIds.has(e.from_node) || !keptIds.has(e.to_node)) continue;
    const from_port = e.from_port ?? 'main';
    const to_port = e.to_port ?? 'main';
    edges.set(`${e.from_node}|${from_port}|${e.to_node}|${to_port}`, {
      from_node: e.from_node,
      from_port,
      to_node: e.to_node,
      to_port,
    });
  }
  return edges;
}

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
      addedNodeIds.size +
        removedNodeIds.size +
        changedNodes.length +
        addedEdges.length +
        removedEdges.length >
      0,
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

/**
 * Whether two stored/proposed graphs describe the same flow. The graph-level
 * `name` is display metadata the builder stamps onto a proposal, so it is
 * ignored; everything else must match exactly.
 */
export function sameWorkflowGraph(a: unknown, b: unknown): boolean {
  const withoutName = (graph: unknown): unknown => {
    if (!graph || typeof graph !== 'object' || Array.isArray(graph)) return graph;
    const { name: _name, ...rest } = graph as Record<string, unknown>;
    return rest;
  };
  return a !== null && typeof a === 'object' && deepEqual(withoutName(a), withoutName(b));
}
