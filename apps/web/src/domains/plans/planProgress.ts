import type { PlanNodeSnapshot, PlanRunSnapshot } from '../../api/planTypes'
import { phases, type Flow, type State, type Task } from './flow'

export function planPercent(done: number, total: number): number {
  if (total <= 0) return 0
  return Math.round((100 * done) / total)
}

export function snapshotPercent(snapshot: PlanRunSnapshot): number {
  const total = snapshot.nodes.length
  const done = snapshot.nodes.filter((n) => n.state === 'succeeded').length
  return planPercent(done, total)
}

export function snapshotAgentCount(snapshot: PlanRunSnapshot): number {
  return new Set(snapshot.nodes.map((n) => n.agent_id)).size
}

export function viewerStateFromNode(node: PlanNodeSnapshot): State {
  if (node.state === 'succeeded') return 'Done'
  if (node.state === 'running') return 'Running'
  if (node.state === 'failed' || node.state === 'cancelled') return 'Failed'
  if (node.state === 'awaiting_input' || node.state === 'needs_input') return 'Needs input'
  return 'Waiting'
}

export function latestRunForPath(
  runs: PlanRunSnapshot[],
  sourcePath: string,
): PlanRunSnapshot | undefined {
  return runs.find((run) => run.source_path === sourcePath)
}

export function latestRunsForThread(
  runs: PlanRunSnapshot[],
  threadId: string,
): PlanRunSnapshot[] {
  const seen = new Set<string>()
  const out: PlanRunSnapshot[] = []
  for (const run of runs) {
    if (run.parent_thread_id !== threadId || !run.source_path) continue
    if (seen.has(run.source_path)) continue
    seen.add(run.source_path)
    out.push(run)
  }
  return out
}

export function applySnapshotToFlow(
  flow: Flow,
  snapshot: PlanRunSnapshot,
  sourcePath: string,
  _sourceRevision?: string,
): Flow {
  if (snapshot.source_path !== sourcePath) return flow
  return flowFromSnapshot(snapshot, flow.title)
}

export function flowFromSnapshot(snapshot: PlanRunSnapshot, title = snapshot.title ?? 'Plan'): Flow {
  return {
    title,
    runId: snapshot.plan_run_id,
    graphRevision: snapshot.graph_revision,
    status: snapshot.status,
    revisions: (snapshot.revisions ?? []).map((revision) => ({
      graphRevision: revision.graph_revision,
      reason: revision.reason,
    })),
    tasks: rankSnapshotTasks(snapshot.nodes.map(taskFromNode)),
  }
}

function taskFromNode(node: PlanNodeSnapshot): Task {
  const phase = phases.includes(node.phase as Task['phase'])
    ? (node.phase as Task['phase'])
    : 'build'
  return {
    id: node.node_id,
    title: node.title,
    phase,
    agent: node.agent_id,
    depends_on: node.depends_on,
    detail: node.detail,
    artifact: node.artifact,
    rank: 0,
    state: viewerStateFromNode(node),
    thread: node.child_thread_id,
  }
}

function rankSnapshotTasks(tasks: Task[]): Task[] {
  const pending = new Map(tasks.map((task) => [task.id, task]))
  const ranked = new Map<string, Task>()
  while (pending.size) {
    const before = pending.size
    for (const [id, task] of pending) {
      const parents = task.depends_on.map((dep) => ranked.get(dep))
      if (!parents.every((parent): parent is Task => !!parent)) continue
      const rank = 1 + Math.max(-1, ...parents.map((parent) => parent.rank))
      ranked.set(id, { ...task, rank })
      pending.delete(id)
    }
    if (before === pending.size) {
      for (const task of pending.values()) ranked.set(task.id, task)
      break
    }
  }
  return [...ranked.values()]
}

export function flowPercent(flow: Flow): number {
  return planPercent(flow.tasks.filter((t) => t.state === 'Done').length, flow.tasks.length)
}
