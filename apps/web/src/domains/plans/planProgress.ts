import type { PlanNodeSnapshot, PlanRunSnapshot } from '../../api/planTypes'
import type { Flow, State, Task } from './flow'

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
  sourceRevision?: string,
): Flow {
  if (snapshot.source_path !== sourcePath) return flow
  if (sourceRevision && snapshot.source_revision !== sourceRevision) return flow
  const byId = new Map(snapshot.nodes.map((node) => [node.node_id, node]))
  return {
    ...flow,
    runId: snapshot.plan_run_id,
    graphRevision: snapshot.graph_revision,
    status: snapshot.status,
    tasks: flow.tasks.map((task) => overlayTask(task, byId.get(task.id))),
  }
}

function overlayTask(task: Task, node: PlanNodeSnapshot | undefined): Task {
  if (!node) return { ...task, state: 'Waiting' }
  return {
    ...task,
    state: viewerStateFromNode(node),
    thread: node.child_thread_id,
  }
}

export function flowPercent(flow: Flow): number {
  return planPercent(flow.tasks.filter((t) => t.state === 'Done').length, flow.tasks.length)
}
