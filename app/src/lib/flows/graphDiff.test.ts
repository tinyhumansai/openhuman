import { describe, expect, it } from 'vitest';

import { buildPreviewGraph, diffGraphs, sameWorkflowGraph } from './graphDiff';
import type { WorkflowGraph, WorkflowNode } from './types';

function node(id: string): WorkflowNode {
  return { id, kind: 'agent', name: id, config: {}, ports: [] };
}

function graphOf(nodes: WorkflowNode[], edges: WorkflowGraph['edges'] = []): WorkflowGraph {
  return { schema_version: 1, name: 'g', nodes, edges };
}

function graph(ids: string[], edges: WorkflowGraph['edges'] = []): WorkflowGraph {
  return { schema_version: 1, name: 'g', nodes: ids.map(node), edges };
}

describe('diffGraphs', () => {
  it('reports added and removed node ids by id', () => {
    const current = graph(['a', 'b']);
    const proposed = graph(['b', 'c']);
    const d = diffGraphs(current, proposed);
    expect([...d.addedNodeIds]).toEqual(['c']);
    expect([...d.removedNodeIds]).toEqual(['a']);
    expect(d.hasChanges).toBe(true);
  });

  it('reports no changes for identical graphs', () => {
    const d = diffGraphs(graph(['a', 'b']), graph(['b', 'a']));
    expect(d.addedNodeIds.size).toBe(0);
    expect(d.removedNodeIds.size).toBe(0);
    expect(d.changedNodes).toEqual([]);
    expect(d.hasChanges).toBe(false);
  });

  it('reports a step whose config changed under the same id, with both values', () => {
    const current = graphOf([
      { ...node('a'), kind: 'http_request', config: { url: 'https://one.test', method: 'GET' } },
    ]);
    const proposed = graphOf([
      { ...node('a'), kind: 'http_request', config: { url: 'https://two.test', method: 'GET' } },
    ]);
    const d = diffGraphs(current, proposed);
    expect(d.addedNodeIds.size).toBe(0);
    expect(d.removedNodeIds.size).toBe(0);
    expect(d.changedNodes).toEqual([
      {
        id: 'a',
        name: 'a',
        kind: 'http_request',
        fields: [{ field: 'config.url', before: 'https://one.test', after: 'https://two.test' }],
      },
    ]);
    expect([...d.changedNodeIds]).toEqual(['a']);
    expect(d.hasChanges).toBe(true);
  });

  it('reports a kind change under the same id', () => {
    const d = diffGraphs(graphOf([node('a')]), graphOf([{ ...node('a'), kind: 'code' }]));
    expect(d.changedNodes).toEqual([
      {
        id: 'a',
        name: 'a',
        kind: 'code',
        fields: [{ field: 'kind', before: 'agent', after: 'code' }],
      },
    ]);
    expect(d.hasChanges).toBe(true);
  });

  it('reports a rename', () => {
    const d = diffGraphs(graphOf([node('a')]), graphOf([{ ...node('a'), name: 'Renamed' }]));
    expect(d.changedNodes[0].fields).toEqual([{ field: 'name', before: 'a', after: 'Renamed' }]);
    expect(d.hasChanges).toBe(true);
  });

  it('reports a rewire between unchanged steps', () => {
    const current = graph(
      ['a', 'b', 'c'],
      [{ from_node: 'a', from_port: 'main', to_node: 'b', to_port: 'main' }]
    );
    const proposed = graph(
      ['a', 'b', 'c'],
      [{ from_node: 'a', from_port: 'main', to_node: 'c', to_port: 'main' }]
    );
    const d = diffGraphs(current, proposed);
    expect(d.changedNodes).toEqual([]);
    expect(d.addedEdges).toEqual([
      { from_node: 'a', from_port: 'main', to_node: 'c', to_port: 'main' },
    ]);
    expect(d.removedEdges).toEqual([
      { from_node: 'a', from_port: 'main', to_node: 'b', to_port: 'main' },
    ]);
    expect(d.hasChanges).toBe(true);
  });

  it('does not report serialisation defaults as changes', () => {
    const canvas = graphOf(
      [
        { ...node('a'), type_version: 1, position: { x: 0, y: 0 } },
        { ...node('b'), type_version: 1, position: { x: 200, y: 0 } },
      ],
      [{ from_node: 'a', from_port: 'main', to_node: 'b', to_port: 'main' }]
    );
    const bare = {
      schema_version: 1,
      name: 'g',
      nodes: [
        { id: 'a', kind: 'agent', name: 'a', config: null },
        { id: 'b', kind: 'agent', name: 'b' },
      ],
      edges: [{ from_node: 'a', to_node: 'b' }],
    } as unknown as WorkflowGraph;
    const d = diffGraphs(canvas, bare);
    expect(d.changedNodes).toEqual([]);
    expect(d.addedEdges).toEqual([]);
    expect(d.removedEdges).toEqual([]);
    expect(d.hasChanges).toBe(false);
  });

  it('reports an explicit type_version change but not missing versus 1', () => {
    const base = { ...node('a') };
    const bumped = diffGraphs(
      graphOf([{ ...base, type_version: 1 }]),
      graphOf([{ ...base, type_version: 2 }])
    );
    expect(bumped.changedNodes[0]?.fields).toEqual([
      { field: 'type_version', before: 1, after: 2 },
    ]);
    const missing = diffGraphs(graphOf([base]), graphOf([{ ...base, type_version: 1 }]));
    expect(missing.hasChanges).toBe(false);
  });

  it('is safe against null/undefined graphs', () => {
    expect(diffGraphs(null, graph(['a'])).addedNodeIds).toEqual(new Set(['a']));
    expect(diffGraphs(graph(['a']), null).removedNodeIds).toEqual(new Set(['a']));
    expect(diffGraphs(null, null).hasChanges).toBe(false);
  });
});

describe('buildPreviewGraph', () => {
  it('returns the proposed graph unchanged when nothing is removed', () => {
    const proposed = graph(['a', 'c']);
    expect(buildPreviewGraph(graph(['a']), proposed, new Set())).toBe(proposed);
  });

  it('carries removed nodes (and their edges) over as ghosts', () => {
    const current = graph(
      ['a', 'b'],
      [{ from_node: 'a', from_port: 'main', to_node: 'b', to_port: 'main' }]
    );
    const proposed = graph(['a', 'c']);
    const preview = buildPreviewGraph(current, proposed, new Set(['b']));
    expect(preview.nodes.map(n => n.id).sort()).toEqual(['a', 'b', 'c']);
    // The a→b edge is preserved so the ghosted node still shows its wiring.
    expect(preview.edges).toContainEqual({
      from_node: 'a',
      from_port: 'main',
      to_node: 'b',
      to_port: 'main',
    });
  });
});

describe('sameWorkflowGraph', () => {
  const proposed = { name: 'Digest', nodes: [{ id: 'a', kind: 'trigger' }], edges: [] };

  it('matches a stored graph that differs only in its display name', () => {
    expect(sameWorkflowGraph({ nodes: [{ id: 'a', kind: 'trigger' }], edges: [] }, proposed)).toBe(
      true
    );
  });

  it('rejects a stored graph with a different node', () => {
    expect(
      sameWorkflowGraph({ nodes: [{ id: 'a', kind: 'http_request' }], edges: [] }, proposed)
    ).toBe(false);
  });

  it('rejects missing graphs', () => {
    expect(sameWorkflowGraph(null, null)).toBe(false);
    expect(sameWorkflowGraph(undefined, proposed)).toBe(false);
  });
});
