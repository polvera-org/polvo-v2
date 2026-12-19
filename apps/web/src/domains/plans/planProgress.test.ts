import { describe, expect, it } from 'vitest'
import type { PlanRunSnapshot } from '../../api/planTypes'
import type { Flow } from './flow'
import {
  applySnapshotToFlow,
  flowPercent,
  snapshotPercent,
  viewerStateFromNode,
} from './planProgress'

const flow: Flow = {
  title: 'Launch',
  tasks: [
    {
      id: 'scope',
      title: 'Scope',
      phase: 'plan',
      agent: 'polvo',
      depends_on: [],
      rank: 0,
      state: 'Waiting',
    },
    {
      id: 'build',
      title: 'Build',
      phase: 'build',
      agent: 'ada',
      depends_on: ['scope'],
      rank: 1,
      state: 'Waiting',
    },
  ],
}

function snapshot(partial?: Partial<PlanRunSnapshot>): PlanRunSnapshot {
  return {
    v: 1,
    plan_run_id: 'plan_1',
    space_id: 's1',
    operation_id: 'op',
    dispatcher_agent_id: 'polvo',
    root_agent_id: 'polvo',
    ancestry: [],
    depth: 0,
    source_path: 'projects/Atlas/plans/launch.plan',
    source_revision: 'rev-a',
    graph_revision: 1,
    status: 'running',
    created_at: 't0',
    updated_at: 't1',
    nodes: [
      {
        node_id: 'scope',
        phase: 'plan',
        agent_id: 'polvo',
        title: 'Different title',
        depends_on: [],
        state: 'succeeded',
        child_thread_id: 'thread_scope',
        depth: 1,
        ancestry: [],
      },
      {
        node_id: 'build',
        phase: 'build',
        agent_id: 'ada',
        title: 'Build',
        depends_on: ['scope'],
        state: 'running',
        child_thread_id: 'thread_build',
        depth: 1,
        ancestry: [],
      },
    ],
    ...partial,
  }
}

describe('plan snapshot mapping', () => {
  it('maps runtime node states onto viewer labels', () => {
    expect(viewerStateFromNode({ ...snapshot().nodes[0], state: 'succeeded' })).toBe('Done')
    expect(viewerStateFromNode({ ...snapshot().nodes[0], state: 'running' })).toBe('Running')
    expect(viewerStateFromNode({ ...snapshot().nodes[0], state: 'blocked' })).toBe('Waiting')
    expect(viewerStateFromNode({ ...snapshot().nodes[0], state: 'ready' })).toBe('Waiting')
    expect(viewerStateFromNode({ ...snapshot().nodes[0], state: 'failed' })).toBe('Failed')
    expect(viewerStateFromNode({ ...snapshot().nodes[0], state: 'awaiting_input' })).toBe(
      'Needs input',
    )
  })

  it('joins progress by source path, revision and step id rather than titles', () => {
    const mapped = applySnapshotToFlow(
      flow,
      snapshot(),
      'projects/Atlas/plans/launch.plan',
      'rev-a',
    )
    expect(mapped.tasks.map((t) => t.state)).toEqual(['Done', 'Running'])
    expect(mapped.tasks.map((t) => t.thread)).toEqual(['thread_scope', 'thread_build'])
    expect(mapped.runId).toBe('plan_1')
    expect(mapped.status).toBe('running')
    expect(flowPercent(mapped)).toBe(50)
    expect(snapshotPercent(snapshot())).toBe(50)
  })

  it('does not overlay a snapshot from another revision or path', () => {
    expect(
      applySnapshotToFlow(flow, snapshot(), 'projects/Atlas/plans/launch.plan', 'rev-b').tasks.map(
        (t) => t.state,
      ),
    ).toEqual(['Waiting', 'Waiting'])
    expect(
      applySnapshotToFlow(flow, snapshot(), 'projects/Other/plans/launch.plan', 'rev-a').tasks.map(
        (t) => t.state,
      ),
    ).toEqual(['Waiting', 'Waiting'])
  })

  it('overlays by path when the file revision is not loaded yet', () => {
    expect(
      applySnapshotToFlow(flow, snapshot(), 'projects/Atlas/plans/launch.plan').tasks.map(
        (t) => t.state,
      ),
    ).toEqual(['Done', 'Running'])
  })
})
